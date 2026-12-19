//! Blender-style mesh tools: inset, bevel, loop cut, bridge, dissolve, spin, select
//! linked / loop / more / less, duplicate, separate, merge by distance, triangulate,
//! tris to quads, recalculate normals, poke, smooth and randomize.
//!
//! Every tool takes a vertex selection (edges and faces count as selected when all
//! their vertices are) and returns the new selection.

use crate::mesh::MeshData;
use macroquad::prelude::*;
use std::collections::{HashMap, HashSet};

fn ekey(a: u32, b: u32) -> (u32, u32) {
    if a < b { (a, b) } else { (b, a) }
}

fn is(sel: &[bool], i: u32) -> bool {
    sel.get(i as usize).copied().unwrap_or(false)
}

/// Faces with every vertex selected.
pub fn sel_faces(m: &MeshData, sel: &[bool]) -> Vec<usize> {
    (0..m.faces.len()).filter(|&f| m.faces[f].iter().all(|&i| is(sel, i))).collect()
}

/// Edges with both ends selected.
pub fn sel_edges(m: &MeshData, sel: &[bool]) -> Vec<[u32; 2]> {
    m.all_edges().into_iter().filter(|e| is(sel, e[0]) && is(sel, e[1])).collect()
}

fn sel_of(n: usize, ids: impl IntoIterator<Item = u32>) -> Vec<bool> {
    let mut s = vec![false; n];
    for i in ids {
        if let Some(x) = s.get_mut(i as usize) {
            *x = true;
        }
    }
    s
}

/// Groups faces into connected regions (sharing an edge).
fn regions(m: &MeshData, faces: &[usize]) -> Vec<Vec<usize>> {
    let set: HashSet<usize> = faces.iter().copied().collect();
    let ef = m.edge_faces();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for &f in faces {
        if !seen.insert(f) {
            continue;
        }
        let mut reg = vec![f];
        let mut stack = vec![f];
        while let Some(g) = stack.pop() {
            let fv = &m.faces[g];
            for i in 0..fv.len() {
                if let Some(nb) = ef.get(&ekey(fv[i], fv[(i + 1) % fv.len()])) {
                    for &h in nb {
                        if set.contains(&h) && seen.insert(h) {
                            reg.push(h);
                            stack.push(h);
                        }
                    }
                }
            }
        }
        out.push(reg);
    }
    out
}

// ------------------------------------------------------------------ inset

/// Insets the selected faces by `d`. `individual`: each face on its own, otherwise
/// each connected region together (like Blender's I / I I).
pub fn inset(m: &mut MeshData, sel: &[bool], d: f32, individual: bool) -> Vec<bool> {
    let faces = sel_faces(m, sel);
    if faces.is_empty() {
        return sel.to_vec();
    }
    let groups: Vec<Vec<usize>> = if individual { faces.iter().map(|&f| vec![f]).collect() } else { regions(m, &faces) };
    let mut new_sel = Vec::new();
    for reg in groups {
        new_sel.extend(inset_region(m, &reg, d));
    }
    sel_of(m.verts.len(), new_sel)
}

fn inset_region(m: &mut MeshData, reg: &[usize], d: f32) -> Vec<u32> {
    // Boundary edges of the region, in face winding order.
    let mut count: HashMap<(u32, u32), u32> = HashMap::new();
    for &f in reg {
        let fv = &m.faces[f];
        for i in 0..fv.len() {
            *count.entry(ekey(fv[i], fv[(i + 1) % fv.len()])).or_default() += 1;
        }
    }
    let mut inward: HashMap<u32, Vec<Vec3>> = HashMap::new();
    let mut sides = Vec::new();
    let mut min_len = f32::MAX;
    for &f in reg {
        let fv = m.faces[f].clone();
        let n = m.face_normal(&fv);
        for i in 0..fv.len() {
            let (a, b) = (fv[i], fv[(i + 1) % fv.len()]);
            if count[&ekey(a, b)] == 1 {
                let e = m.verts[b as usize] - m.verts[a as usize];
                min_len = min_len.min(e.length());
                let u = n.cross(e).normalize_or_zero();
                inward.entry(a).or_default().push(u);
                inward.entry(b).or_default().push(u);
                sides.push((a, b));
            }
        }
    }
    let d = d.min(min_len * 0.49).max(0.0);
    let mut dup: HashMap<u32, u32> = HashMap::new();
    let verts: Vec<u32> = reg.iter().flat_map(|&f| m.faces[f].clone()).collect();
    for v in verts {
        if dup.contains_key(&v) {
            continue;
        }
        let mut p = m.verts[v as usize];
        if let Some(us) = inward.get(&v) {
            // Mitre: a point `d` away from each boundary edge.
            let (u1, u2) = (us[0], *us.get(1).unwrap_or(&us[0]));
            let denom = (1.0 + u1.dot(u2)).max(0.15);
            p += (u1 + u2) / denom * d;
        }
        m.verts.push(p);
        dup.insert(v, m.verts.len() as u32 - 1);
    }
    for &f in reg {
        m.faces[f] = m.faces[f].iter().map(|v| dup[v]).collect();
    }
    for (a, b) in sides {
        m.faces.push(vec![a, b, dup[&b], dup[&a]]);
    }
    dup.values().copied().collect()
}

// ------------------------------------------------------------------ bevel

/// Bevels (chamfers) edges: `mask(a, b)` says which edges. Only edges between two
/// faces are bevelled. Returns the vertices of the new bevel faces.
pub fn bevel(m: &mut MeshData, w: f32, mask: impl Fn(u32, u32) -> bool) -> Vec<u32> {
    let ef = m.edge_faces();
    let bev: HashSet<(u32, u32)> = ef.iter().filter(|(k, fs)| fs.len() == 2 && mask(k.0, k.1)).map(|(k, _)| *k).collect();
    if bev.is_empty() || w <= 0.0 {
        return Vec::new();
    }
    let touched: HashSet<u32> = bev.iter().flat_map(|k| [k.0, k.1]).collect();
    let normals = m.vertex_normals();
    let old = m.clone();
    // New vertices per face corner around touched vertices. A corner whose two edges
    // are both plain splits in two where a neighbour slid along the shared edge.
    let other_edge_bev = |g: usize, v: u32, not: u32| -> bool {
        let gv = &old.faces[g];
        let n = gv.len();
        let k = gv.iter().position(|&x| x == v).unwrap();
        let (p, q) = (gv[(k + n - 1) % n], gv[(k + 1) % n]);
        let o = if p == not { q } else { p };
        bev.contains(&ekey(o, v))
    };
    let mut corner: Vec<Vec<Vec<u32>>> = Vec::with_capacity(old.faces.len());
    for (fi, f) in old.faces.iter().enumerate() {
        let n = f.len();
        let mut ids = Vec::with_capacity(n);
        for k in 0..n {
            let v = f[k];
            if !touched.contains(&v) {
                ids.push(vec![v]);
                continue;
            }
            let (prev, next) = (f[(k + n - 1) % n], f[(k + 1) % n]);
            let pv = old.verts[v as usize];
            let to_next = old.verts[next as usize] - pv;
            let to_prev = old.verts[prev as usize] - pv;
            let slide_n = to_next.normalize_or_zero() * w.min(to_next.length() * 0.45);
            let slide_p = to_prev.normalize_or_zero() * w.min(to_prev.length() * 0.45);
            let (bp, bn) = (bev.contains(&ekey(prev, v)), bev.contains(&ekey(v, next)));
            let mut pts = Vec::new();
            if bp || bn {
                let mut p = pv;
                if bp {
                    p += slide_n;
                }
                if bn {
                    p += slide_p;
                }
                pts.push(p);
            } else {
                let across = |a: u32| ef.get(&ekey(a, v)).and_then(|fs| fs.iter().copied().find(|&g| g != fi));
                if across(prev).map_or(false, |g| other_edge_bev(g, v, prev)) {
                    pts.push(pv + slide_p);
                }
                if across(next).map_or(false, |g| other_edge_bev(g, v, next)) {
                    pts.push(pv + slide_n);
                }
                if pts.is_empty() {
                    pts.push(pv);
                }
            }
            let mut c = Vec::new();
            for p in pts {
                m.verts.push(p);
                c.push(m.verts.len() as u32 - 1);
            }
            ids.push(c);
        }
        corner.push(ids);
    }
    let cid = |fi: usize, v: u32| -> u32 {
        let k = old.faces[fi].iter().position(|&x| x == v).unwrap();
        corner[fi][k][0]
    };
    let call = |fi: usize, v: u32| -> Vec<u32> {
        let k = old.faces[fi].iter().position(|&x| x == v).unwrap();
        corner[fi][k].clone()
    };
    let mut new_faces: Vec<Vec<u32>> = corner.iter().map(|f| f.concat()).collect();
    let mut made = Vec::new();
    let orient = |m: &MeshData, mut f: Vec<u32>, want: Vec3| -> Vec<u32> {
        if m.face_normal(&f).dot(want) < 0.0 {
            f.reverse();
        }
        f
    };
    // A strip across each bevelled edge.
    for k in &bev {
        let fs = &ef[k];
        let (f, g) = (fs[0], fs[1]);
        let want = old.face_normal(&old.faces[f]) + old.face_normal(&old.faces[g]);
        let q = vec![cid(f, k.0), cid(f, k.1), cid(g, k.1), cid(g, k.0)];
        made.extend(q.iter().copied());
        new_faces.push(orient(m, q, want));
    }
    // A cap at each vertex: the corners around it in ring order.
    let mut corners_at: HashMap<u32, Vec<usize>> = HashMap::new();
    for (fi, f) in old.faces.iter().enumerate() {
        for &v in f {
            if touched.contains(&v) {
                corners_at.entry(v).or_default().push(fi);
            }
        }
    }
    for (&v, fs) in &corners_at {
        // Walk faces around v: across the edge (v, next) of each face.
        let mut ring = vec![fs[0]];
        let mut cur = fs[0];
        let mut ok = true;
        for _ in 0..fs.len() {
            let f = &old.faces[cur];
            let k = f.iter().position(|&x| x == v).unwrap();
            let next = f[(k + 1) % f.len()];
            let Some(nb) = ef.get(&ekey(v, next)) else { ok = false; break };
            let Some(&other) = nb.iter().find(|&&g| g != cur) else { ok = false; break };
            if other == fs[0] {
                break;
            }
            ring.push(other);
            cur = other;
        }
        if !ok || ring.len() != fs.len() {
            continue;
        }
        let mut poly: Vec<u32> = Vec::new();
        for &f in &ring {
            for c in call(f, v) {
                if poly.iter().all(|&p| m.verts[p as usize].distance(m.verts[c as usize]) > 1e-6) {
                    poly.push(c);
                }
            }
        }
        if poly.len() >= 3 {
            made.extend(poly.iter().copied());
            new_faces.push(orient(m, poly, normals[v as usize]));
        }
    }
    m.faces = new_faces;
    let remap = weld_map(m, 1e-6);
    let remap2 = m.cleanup_remap();
    made.iter().map(|&x| remap2[remap[x as usize] as usize]).filter(|&i| i != u32::MAX).collect()
}

/// Merges vertices closer than `dist` (all of them). Returns old index -> new index
/// and leaves faces using the new indices (unused vertices are kept until cleanup).
fn weld_map(m: &mut MeshData, dist: f32) -> Vec<u32> {
    let cell = dist.max(1e-7) * 2.0;
    let mut grid: HashMap<[i64; 3], Vec<u32>> = HashMap::new();
    let mut remap: Vec<u32> = (0..m.verts.len() as u32).collect();
    for i in 0..m.verts.len() {
        let p = m.verts[i];
        let k = [(p.x / cell).floor() as i64, (p.y / cell).floor() as i64, (p.z / cell).floor() as i64];
        let mut found = None;
        'look: for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(list) = grid.get(&[k[0] + dx, k[1] + dy, k[2] + dz]) {
                        for &j in list {
                            if m.verts[j as usize].distance(p) <= dist {
                                found = Some(j);
                                break 'look;
                            }
                        }
                    }
                }
            }
        }
        match found {
            Some(j) => remap[i] = j,
            None => grid.entry(k).or_default().push(i as u32),
        }
    }
    for f in &mut m.faces {
        for i in f.iter_mut() {
            *i = remap[*i as usize];
        }
    }
    for e in &mut m.edges {
        for i in e.iter_mut() {
            *i = remap[*i as usize];
        }
    }
    remap
}

/// Bevels the selected edges (Ctrl B). Edges between two faces that are almost flat
/// are skipped when `only_sharp`.
pub fn bevel_selected(m: &mut MeshData, sel: &[bool], w: f32) -> Vec<bool> {
    let s = sel.to_vec();
    let made = bevel(m, w, |a, b| is(&s, a) && is(&s, b));
    sel_of(m.verts.len(), made)
}

/// Bevels every edge sharper than `angle` degrees (the Bevel modifier).
pub fn bevel_sharp(m: &MeshData, w: f32, angle: f32) -> MeshData {
    let mut out = m.clone();
    let ef = m.edge_faces();
    let lim = angle.to_radians().cos();
    let fn_: Vec<Vec3> = m.faces.iter().map(|f| m.face_normal(f)).collect();
    let sharp: HashSet<(u32, u32)> = ef.iter().filter(|(_, fs)| fs.len() == 2 && fn_[fs[0]].dot(fn_[fs[1]]) < lim).map(|(k, _)| *k).collect();
    bevel(&mut out, w, |a, b| sharp.contains(&ekey(a, b)));
    out
}

// ------------------------------------------------------------------ loop cut

/// The ring of quads across edge (a, b): the edges crossed, in order.
fn edge_ring(m: &MeshData, a: u32, b: u32) -> (Vec<(u32, u32)>, Vec<usize>, bool) {
    let ef = m.edge_faces();
    let mut edges = vec![(a, b)];
    let mut faces = Vec::new();
    let mut closed = false;
    let mut seen_f = HashSet::new();
    for dir in 0..2 {
        let mut cur = (a, b);
        let mut from: Option<usize> = None;
        loop {
            let Some(fs) = ef.get(&ekey(cur.0, cur.1)) else { break };
            let Some(&f) = fs.iter().find(|&&g| Some(g) != from && if dir == 0 { true } else { !faces.contains(&g) }) else { break };
            if dir == 1 && from.is_none() && fs.len() > 1 {
                // The second direction starts on the other face.
            }
            let fv = &m.faces[f];
            if fv.len() != 4 || !seen_f.insert(f) {
                if seen_f.contains(&f) && f == faces.first().copied().unwrap_or(usize::MAX) {
                    closed = true;
                }
                break;
            }
            let i = fv.iter().position(|&x| x == cur.0).unwrap();
            let j = fv.iter().position(|&x| x == cur.1).unwrap();
            // The opposite edge, kept parallel: cur.0 -> its neighbour that isn't cur.1.
            let o0 = if fv[(i + 1) % 4] == cur.1 { fv[(i + 3) % 4] } else { fv[(i + 1) % 4] };
            let o1 = if fv[(j + 1) % 4] == cur.0 { fv[(j + 3) % 4] } else { fv[(j + 1) % 4] };
            if dir == 0 {
                faces.push(f);
                edges.push((o0, o1));
            } else {
                faces.insert(0, f);
                edges.insert(0, (o0, o1));
            }
            from = Some(f);
            cur = (o0, o1);
            if ekey(cur.0, cur.1) == ekey(a, b) {
                closed = true;
                edges.pop();
                break;
            }
        }
        if closed {
            break;
        }
    }
    (edges, faces, closed)
}

/// Loop cut (Ctrl R): `cuts` new edge loops across the quad ring through edge (a, b).
pub fn loop_cut(m: &mut MeshData, a: u32, b: u32, cuts: u32) -> Vec<bool> {
    let cuts = cuts.clamp(1, 32) as usize;
    let (ring, faces, _) = edge_ring(m, a, b);
    if faces.is_empty() {
        return vec![false; m.verts.len()];
    }
    // Cut points on each ring edge, stored from the lower to the higher index.
    let mut pts: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
    let mut new = Vec::new();
    for &(u, v) in &ring {
        let k = ekey(u, v);
        if pts.contains_key(&k) {
            continue;
        }
        let (pa, pb) = (m.verts[k.0 as usize], m.verts[k.1 as usize]);
        let mut ids = Vec::new();
        for c in 1..=cuts {
            m.verts.push(pa.lerp(pb, c as f32 / (cuts + 1) as f32));
            ids.push(m.verts.len() as u32 - 1);
            new.push(m.verts.len() as u32 - 1);
        }
        pts.insert(k, ids);
    }
    let along = |u: u32, v: u32| -> Vec<u32> {
        let k = ekey(u, v);
        let mut p = pts[&k].clone();
        if k.0 != u {
            p.reverse();
        }
        p
    };
    let face_set: HashSet<usize> = faces.iter().copied().collect();
    let old = std::mem::take(&mut m.faces);
    for (fi, f) in old.into_iter().enumerate() {
        if face_set.contains(&fi) {
            // Find the two ring edges of this quad: (f0,f1) and (f3,f2).
            let r = (0..4).find(|&i| pts.contains_key(&ekey(f[i], f[(i + 1) % 4])) && pts.contains_key(&ekey(f[(i + 2) % 4], f[(i + 3) % 4]))).unwrap_or(0);
            let q = [f[r], f[(r + 1) % 4], f[(r + 2) % 4], f[(r + 3) % 4]];
            let side_a = along(q[0], q[1]);
            let side_b = along(q[3], q[2]);
            let mut prev = (q[0], q[3]);
            for c in 0..cuts {
                m.faces.push(vec![prev.0, side_a[c], side_b[c], prev.1]);
                prev = (side_a[c], side_b[c]);
            }
            m.faces.push(vec![prev.0, q[1], q[2], prev.1]);
        } else {
            // Neighbours at the ends of an open ring get the points too (no holes).
            let n = f.len();
            let mut nf = Vec::with_capacity(n);
            for k in 0..n {
                nf.push(f[k]);
                if pts.contains_key(&ekey(f[k], f[(k + 1) % n])) {
                    nf.extend(along(f[k], f[(k + 1) % n]));
                }
            }
            m.faces.push(nf);
        }
    }
    sel_of(m.verts.len(), new)
}

/// The first selected edge (for loop cut and loop select).
pub fn first_sel_edge(m: &MeshData, sel: &[bool]) -> Option<(u32, u32)> {
    sel_edges(m, sel).first().map(|e| (e[0], e[1]))
}

// ------------------------------------------------------------------ selection

/// Everything connected to the selection (Ctrl L).
pub fn select_linked(m: &MeshData, sel: &[bool]) -> Vec<bool> {
    let mut adj: Vec<Vec<u32>> = vec![Vec::new(); m.verts.len()];
    for e in m.all_edges() {
        adj[e[0] as usize].push(e[1]);
        adj[e[1] as usize].push(e[0]);
    }
    let mut out = sel.to_vec();
    out.resize(m.verts.len(), false);
    let mut stack: Vec<u32> = (0..m.verts.len() as u32).filter(|&i| out[i as usize]).collect();
    while let Some(v) = stack.pop() {
        for &n in &adj[v as usize] {
            if !out[n as usize] {
                out[n as usize] = true;
                stack.push(n);
            }
        }
    }
    out
}

/// Grows (Ctrl +) or shrinks (Ctrl -) the selection by one step.
pub fn select_more(m: &MeshData, sel: &[bool], grow: bool) -> Vec<bool> {
    let mut out = sel.to_vec();
    out.resize(m.verts.len(), false);
    for e in m.all_edges() {
        let (a, b) = (is(sel, e[0]), is(sel, e[1]));
        if grow && a != b {
            out[e[0] as usize] = true;
            out[e[1] as usize] = true;
        }
        if !grow && a != b {
            out[e[0] as usize] = false;
            out[e[1] as usize] = false;
        }
    }
    out
}

/// The edge loop through edge (a, b) (Alt click): continues straight through
/// vertices with four edges.
pub fn edge_loop(m: &MeshData, a: u32, b: u32) -> Vec<u32> {
    let mut adj: HashMap<u32, Vec<u32>> = HashMap::new();
    for e in m.all_edges() {
        adj.entry(e[0]).or_default().push(e[1]);
        adj.entry(e[1]).or_default().push(e[0]);
    }
    let ef = m.edge_faces();
    let shares_face = |x: (u32, u32), y: (u32, u32)| -> bool {
        let (Some(f1), Some(f2)) = (ef.get(&ekey(x.0, x.1)), ef.get(&ekey(y.0, y.1))) else { return false };
        f1.iter().any(|f| f2.contains(f))
    };
    let mut out: Vec<u32> = vec![a, b];
    for (start, prev0) in [(b, a), (a, b)] {
        let (mut cur, mut prev) = (start, prev0);
        for _ in 0..m.verts.len() {
            let nbs = &adj[&cur];
            if nbs.len() != 4 {
                break;
            }
            let Some(&nx) = nbs.iter().find(|&&n| n != prev && !shares_face((prev, cur), (cur, n))) else { break };
            if out.contains(&nx) {
                break;
            }
            out.push(nx);
            prev = cur;
            cur = nx;
        }
    }
    out
}

// ------------------------------------------------------------------ duplicate / separate / merge

/// Copies the selected faces (Shift D). Returns the selection of the copy.
pub fn duplicate(m: &mut MeshData, sel: &[bool]) -> Vec<bool> {
    let faces = sel_faces(m, sel);
    let mut map: HashMap<u32, u32> = HashMap::new();
    let mut get = |i: u32, m: &mut MeshData| -> u32 {
        *map.entry(i).or_insert_with(|| {
            m.verts.push(m.verts[i as usize]);
            m.verts.len() as u32 - 1
        })
    };
    for f in faces {
        let fv = m.faces[f].clone();
        let nf: Vec<u32> = fv.iter().map(|&i| get(i, m)).collect();
        m.faces.push(nf);
    }
    let edges: Vec<[u32; 2]> = m.edges.iter().copied().filter(|e| is(sel, e[0]) && is(sel, e[1])).collect();
    for e in edges {
        let (a, b) = (get(e[0], m), get(e[1], m));
        m.edges.push([a, b]);
    }
    sel_of(m.verts.len(), map.values().copied())
}

/// Splits the selected faces out of `m` (P): returns them as their own mesh.
pub fn separate(m: &mut MeshData, sel: &[bool]) -> Option<MeshData> {
    let faces = sel_faces(m, sel);
    if faces.is_empty() {
        return None;
    }
    let mut out = MeshData::default();
    let mut map: HashMap<u32, u32> = HashMap::new();
    for &f in &faces {
        let nf = m.faces[f]
            .iter()
            .map(|&i| {
                *map.entry(i).or_insert_with(|| {
                    out.verts.push(m.verts[i as usize]);
                    out.verts.len() as u32 - 1
                })
            })
            .collect();
        out.faces.push(nf);
    }
    let set: HashSet<usize> = faces.into_iter().collect();
    let mut i = 0;
    m.faces.retain(|_| {
        i += 1;
        !set.contains(&(i - 1))
    });
    m.cleanup();
    Some(out)
}

/// Merges selected vertices closer than `dist` (M > By Distance). Returns how many went.
pub fn merge_by_distance(m: &mut MeshData, sel: &[bool], dist: f32) -> usize {
    let before = m.verts.len();
    let all = !sel.iter().any(|s| *s);
    // Only selected vertices take part: park the others far away while welding.
    let keep: Vec<Vec3> = m.verts.clone();
    for (i, v) in m.verts.iter_mut().enumerate() {
        if !all && !is(sel, i as u32) {
            *v = vec3(1e9 + i as f32 * 1e3, 1e9, 1e9);
        }
    }
    weld_map(m, dist.max(1e-6));
    m.verts = keep;
    m.cleanup();
    before - m.verts.len()
}

// ------------------------------------------------------------------ dissolve

/// Dissolves the selected faces into one n-gon per connected region (X > Dissolve Faces).
pub fn dissolve_faces(m: &mut MeshData, sel: &[bool]) -> usize {
    let faces = sel_faces(m, sel);
    let mut gone = HashSet::new();
    let mut added = Vec::new();
    for reg in regions(m, &faces) {
        if reg.len() < 2 {
            continue;
        }
        if let Some(poly) = region_outline(m, &reg) {
            gone.extend(reg.iter().copied());
            added.push(poly);
        }
    }
    let n = added.len();
    let mut i = 0;
    m.faces.retain(|_| {
        i += 1;
        !gone.contains(&(i - 1))
    });
    m.faces.extend(added);
    m.cleanup();
    n
}

/// The single boundary loop of a face region, in its winding (None if it has holes).
fn region_outline(m: &MeshData, reg: &[usize]) -> Option<Vec<u32>> {
    let mut count: HashMap<(u32, u32), u32> = HashMap::new();
    for &f in reg {
        let fv = &m.faces[f];
        for i in 0..fv.len() {
            *count.entry(ekey(fv[i], fv[(i + 1) % fv.len()])).or_default() += 1;
        }
    }
    let mut next: HashMap<u32, u32> = HashMap::new();
    for &f in reg {
        let fv = &m.faces[f];
        for i in 0..fv.len() {
            let (a, b) = (fv[i], fv[(i + 1) % fv.len()]);
            if count[&ekey(a, b)] == 1 && next.insert(a, b).is_some() {
                return None;
            }
        }
    }
    let start = *next.keys().next()?;
    let mut poly = vec![start];
    let mut cur = next[&start];
    while cur != start {
        poly.push(cur);
        cur = *next.get(&cur)?;
        if poly.len() > next.len() {
            return None;
        }
    }
    if poly.len() != next.len() || poly.len() < 3 {
        return None;
    }
    Some(poly)
}

/// Dissolves the selected vertices: the faces around each become one (X > Dissolve Vertices).
pub fn dissolve_verts(m: &mut MeshData, sel: &[bool]) -> usize {
    let mut n = 0;
    let ids: Vec<u32> = (0..m.verts.len() as u32).filter(|&i| is(sel, i)).collect();
    for v in ids {
        if v as usize >= m.verts.len() {
            continue;
        }
        let around: Vec<usize> = (0..m.faces.len()).filter(|&f| m.faces[f].contains(&v)).collect();
        if around.is_empty() {
            continue;
        }
        if let Some(poly) = region_outline(m, &around) {
            let poly: Vec<u32> = poly.into_iter().filter(|&x| x != v).collect();
            if poly.len() >= 3 {
                let set: HashSet<usize> = around.into_iter().collect();
                let mut i = 0;
                m.faces.retain(|_| {
                    i += 1;
                    !set.contains(&(i - 1))
                });
                m.faces.push(poly);
                n += 1;
            }
        }
    }
    m.cleanup();
    n
}

// ------------------------------------------------------------------ bridge

/// Connects two selected boundary loops (or open chains of the same length) with quads.
pub fn bridge(m: &mut MeshData, sel: &[bool]) -> Result<Vec<bool>, String> {
    let ef = m.edge_faces();
    let edges: Vec<[u32; 2]> = sel_edges(m, sel).into_iter().filter(|e| ef.get(&ekey(e[0], e[1])).map_or(true, |f| f.len() <= 1)).collect();
    let mut adj: HashMap<u32, Vec<u32>> = HashMap::new();
    for e in &edges {
        adj.entry(e[0]).or_default().push(e[1]);
        adj.entry(e[1]).or_default().push(e[0]);
    }
    let mut seen = HashSet::new();
    let mut chains: Vec<(Vec<u32>, bool)> = Vec::new();
    let mut keys: Vec<u32> = adj.keys().copied().collect();
    keys.sort();
    // Open chains start at their ends.
    keys.sort_by_key(|k| adj[k].len());
    for s in keys {
        if seen.contains(&s) {
            continue;
        }
        let mut chain = vec![s];
        seen.insert(s);
        let mut cur = s;
        loop {
            let Some(&n) = adj[&cur].iter().find(|n| !seen.contains(n)) else { break };
            seen.insert(n);
            chain.push(n);
            cur = n;
        }
        let closed = chain.len() > 2 && adj[&cur].contains(&s);
        chains.push((chain, closed));
    }
    if chains.len() != 2 {
        return Err(format!("select two edge loops to bridge (found {})", chains.len()));
    }
    let (a, ca) = chains[0].clone();
    let (mut b, cb) = chains[1].clone();
    if a.len() != b.len() || ca != cb {
        return Err(format!("the loops need the same number of vertices ({} and {})", a.len(), b.len()));
    }
    let n = a.len();
    let pos = |i: u32| m.verts[i as usize];
    if ca {
        // Line the loops up: same direction, nearest start.
        let ctr = |l: &[u32]| l.iter().map(|&i| pos(i)).sum::<Vec3>() / l.len() as f32;
        let (cA, cB) = (ctr(&a), ctr(&b));
        let nrm = |l: &[u32], c: Vec3| {
            let mut s = Vec3::ZERO;
            for i in 0..l.len() {
                s += (pos(l[i]) - c).cross(pos(l[(i + 1) % l.len()]) - c);
            }
            s
        };
        if nrm(&a, cA).dot(nrm(&b, cB)) < 0.0 {
            b.reverse();
        }
        let off = (0..n)
            .min_by(|&x, &y| {
                let dx: f32 = (0..n).map(|i| (pos(a[i]) - cA).distance(pos(b[(i + x) % n]) - cB)).sum();
                let dy: f32 = (0..n).map(|i| (pos(a[i]) - cA).distance(pos(b[(i + y) % n]) - cB)).sum();
                dx.partial_cmp(&dy).unwrap()
            })
            .unwrap_or(0);
        b.rotate_left(off);
    } else if pos(a[0]).distance(pos(b[0])) > pos(a[0]).distance(pos(b[n - 1])) {
        b.reverse();
    }
    let segs = if ca { n } else { n - 1 };
    let all_c = (a.iter().chain(b.iter()).map(|&i| pos(i)).sum::<Vec3>()) / (2 * n) as f32;
    let mut out = Vec::new();
    for i in 0..segs {
        let j = (i + 1) % n;
        let mut q = vec![a[i], a[j], b[j], b[i]];
        // Point the new faces outward from the middle of the bridge.
        let c = q.iter().map(|&k| pos(k)).sum::<Vec3>() / 4.0;
        let fnrm = (pos(q[1]) - pos(q[0])).cross(pos(q[3]) - pos(q[0]));
        if fnrm.dot(c - all_c) < 0.0 {
            q.reverse();
        }
        out.extend(q.iter().copied());
        m.faces.push(q);
    }
    Ok(sel_of(m.verts.len(), out))
}

// ------------------------------------------------------------------ triangulate / quads / normals

pub fn triangulate(m: &mut MeshData, sel: &[bool]) -> usize {
    let all = !sel.iter().any(|s| *s);
    let mut n = 0;
    let old = std::mem::take(&mut m.faces);
    for f in old {
        if f.len() > 3 && (all || f.iter().all(|&i| is(sel, i))) {
            for k in 1..f.len() - 1 {
                m.faces.push(vec![f[0], f[k], f[k + 1]]);
            }
            n += 1;
        } else {
            m.faces.push(f);
        }
    }
    n
}

/// Joins pairs of selected triangles into good-looking quads (Alt J).
pub fn tris_to_quads(m: &mut MeshData, sel: &[bool]) -> usize {
    let all = !sel.iter().any(|s| *s);
    let tris: Vec<usize> = (0..m.faces.len()).filter(|&f| m.faces[f].len() == 3 && (all || m.faces[f].iter().all(|&i| is(sel, i)))).collect();
    let tri_set: HashSet<usize> = tris.iter().copied().collect();
    let ef = m.edge_faces();
    // Candidate pairs, best (flattest, squarest) first.
    let mut cands: Vec<(f32, usize, usize, (u32, u32))> = Vec::new();
    for (k, fs) in &ef {
        if fs.len() == 2 && tri_set.contains(&fs[0]) && tri_set.contains(&fs[1]) {
            let (f, g) = (fs[0], fs[1]);
            let flat = m.face_normal(&m.faces[f]).dot(m.face_normal(&m.faces[g]));
            if flat < 0.94 {
                continue;
            }
            let quad = quad_of(&m.faces[f], &m.faces[g], *k);
            let Some(q) = quad else { continue };
            let mut sq = 0.0;
            for i in 0..4 {
                let p = m.verts[q[i] as usize];
                let a = (m.verts[q[(i + 1) % 4] as usize] - p).normalize_or_zero();
                let b = (m.verts[q[(i + 3) % 4] as usize] - p).normalize_or_zero();
                sq += a.dot(b).abs();
            }
            cands.push((sq - flat, f, g, *k));
        }
    }
    cands.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    let mut used = HashSet::new();
    let mut quads = Vec::new();
    for (_, f, g, k) in cands {
        if used.contains(&f) || used.contains(&g) {
            continue;
        }
        if let Some(q) = quad_of(&m.faces[f], &m.faces[g], k) {
            used.insert(f);
            used.insert(g);
            quads.push(q.to_vec());
        }
    }
    let n = quads.len();
    let mut i = 0;
    m.faces.retain(|_| {
        i += 1;
        !used.contains(&(i - 1))
    });
    m.faces.extend(quads);
    n
}

fn quad_of(f: &[u32], g: &[u32], k: (u32, u32)) -> Option<[u32; 4]> {
    let other_f = *f.iter().find(|&&x| x != k.0 && x != k.1)?;
    let other_g = *g.iter().find(|&&x| x != k.0 && x != k.1)?;
    let i = f.iter().position(|&x| x == other_f)?;
    // f = [other_f, p, q] in winding order; g's extra vertex goes between p and q.
    Some([other_f, f[(i + 1) % 3], other_g, f[(i + 2) % 3]])
}

/// Makes all faces point the same way, and outward (Shift N).
pub fn recalc_normals(m: &mut MeshData) {
    let ef = m.edge_faces();
    let mut done = vec![false; m.faces.len()];
    for start in 0..m.faces.len() {
        if done[start] {
            continue;
        }
        let mut comp = vec![start];
        done[start] = true;
        let mut stack = vec![start];
        while let Some(f) = stack.pop() {
            let fv = m.faces[f].clone();
            for i in 0..fv.len() {
                let (a, b) = (fv[i], fv[(i + 1) % fv.len()]);
                for &g in ef.get(&ekey(a, b)).map(|v| v.as_slice()).unwrap_or(&[]) {
                    if done[g] {
                        continue;
                    }
                    // A neighbour with the same winding uses the edge as b -> a.
                    let gv = &m.faces[g];
                    let j = gv.iter().position(|&x| x == a).unwrap();
                    if gv[(j + 1) % gv.len()] == b {
                        m.faces[g].reverse();
                    }
                    done[g] = true;
                    comp.push(g);
                    stack.push(g);
                }
            }
        }
        // Outward: positive signed volume.
        let c = comp.iter().flat_map(|&f| m.faces[f].iter().map(|&i| m.verts[i as usize])).sum::<Vec3>() / comp.iter().map(|&f| m.faces[f].len()).sum::<usize>().max(1) as f32;
        let mut vol = 0.0;
        for &f in &comp {
            let fv = &m.faces[f];
            for k in 1..fv.len() - 1 {
                let (a, b, d) = (m.verts[fv[0] as usize] - c, m.verts[fv[k] as usize] - c, m.verts[fv[k + 1] as usize] - c);
                vol += a.dot(b.cross(d));
            }
        }
        if vol < 0.0 {
            for &f in &comp {
                m.faces[f].reverse();
            }
        }
    }
}

// ------------------------------------------------------------------ spin / poke / smooth / randomize

/// Spins the selected vertices and edges around `axis` through `center` (lathe).
/// `angle` in degrees; 360 closes the shape.
pub fn spin(m: &mut MeshData, sel: &[bool], center: Vec3, axis: Vec3, angle: f32, steps: u32) -> Vec<bool> {
    let ids: Vec<u32> = (0..m.verts.len() as u32).filter(|&i| is(sel, i)).collect();
    let edges = sel_edges(m, sel);
    if ids.is_empty() {
        return sel.to_vec();
    }
    let steps = steps.clamp(1, 256) as usize;
    let full = angle.abs() >= 359.9;
    let axis = axis.normalize_or_zero();
    let count = if full { steps } else { steps + 1 };
    let mut rings: Vec<HashMap<u32, u32>> = vec![ids.iter().map(|&i| (i, i)).collect()];
    for s in 1..count {
        let q = Quat::from_axis_angle(axis, (angle * s as f32 / steps as f32).to_radians());
        let mut map = HashMap::new();
        for &i in &ids {
            let p = center + q * (m.verts[i as usize] - center);
            m.verts.push(p);
            map.insert(i, m.verts.len() as u32 - 1);
        }
        rings.push(map);
    }
    let mut last = Vec::new();
    for s in 0..steps {
        let (r0, r1) = (&rings[s], &rings[(s + 1) % count]);
        if !full && s + 1 >= count {
            break;
        }
        for e in &edges {
            m.faces.push(vec![r0[&e[0]], r0[&e[1]], r1[&e[1]], r1[&e[0]]]);
        }
        last = r1.values().copied().collect();
    }
    recalc_normals(m);
    let mut out = sel_of(m.verts.len(), last);
    if full {
        out = sel_of(m.verts.len(), ids);
    }
    out
}

/// Adds a centre vertex to each selected face and fans it (Poke Faces).
pub fn poke(m: &mut MeshData, sel: &[bool]) -> Vec<bool> {
    let faces = sel_faces(m, sel);
    let mut out = Vec::new();
    let set: HashSet<usize> = faces.iter().copied().collect();
    let old = std::mem::take(&mut m.faces);
    for (fi, f) in old.into_iter().enumerate() {
        if set.contains(&fi) {
            let c = f.iter().map(|&i| m.verts[i as usize]).sum::<Vec3>() / f.len() as f32;
            m.verts.push(c);
            let ci = m.verts.len() as u32 - 1;
            out.push(ci);
            for k in 0..f.len() {
                m.faces.push(vec![f[k], f[(k + 1) % f.len()], ci]);
            }
        } else {
            m.faces.push(f);
        }
    }
    sel_of(m.verts.len(), out)
}

/// Smooths the selected vertices toward their neighbours.
pub fn smooth_verts(m: &mut MeshData, sel: &[bool], factor: f32, repeat: u32) {
    let edges = m.all_edges();
    for _ in 0..repeat.clamp(1, 50) {
        let mut acc = vec![Vec3::ZERO; m.verts.len()];
        let mut cnt = vec![0f32; m.verts.len()];
        for e in &edges {
            let (a, b) = (e[0] as usize, e[1] as usize);
            acc[a] += m.verts[b];
            acc[b] += m.verts[a];
            cnt[a] += 1.0;
            cnt[b] += 1.0;
        }
        for i in 0..m.verts.len() {
            if is(sel, i as u32) && cnt[i] > 0.0 {
                m.verts[i] = m.verts[i].lerp(acc[i] / cnt[i], factor.clamp(0.0, 1.0));
            }
        }
    }
}

/// Moves the selected vertices by a random amount up to `amount`.
pub fn randomize(m: &mut MeshData, sel: &[bool], amount: f32, seed: u32) {
    for i in 0..m.verts.len() {
        if is(sel, i as u32) {
            let h = |k: u32| crate::mesh::noise3(i as f32 * 1.37 + k as f32 * 11.1, seed as f32 * 3.3, k as f32);
            m.verts[i] += vec3(h(1), h(2), h(3)) * amount;
        }
    }
}

// ------------------------------------------------------------------ wireframe / weld modifiers

/// Each edge as a thin square beam (the Wireframe modifier).
pub fn wireframe(m: &MeshData, t: f32) -> MeshData {
    let mut out = MeshData::default();
    let t = t.max(0.001) * 0.5;
    for e in m.all_edges() {
        let (a, b) = (m.verts[e[0] as usize], m.verts[e[1] as usize]);
        let d = (b - a).normalize_or_zero();
        if d == Vec3::ZERO {
            continue;
        }
        let u = if d.z.abs() < 0.9 { d.cross(Vec3::Z) } else { d.cross(Vec3::X) }.normalize() * t;
        let v = d.cross(u).normalize() * t;
        let base = out.verts.len() as u32;
        for p in [a, b] {
            for (su, sv) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
                out.verts.push(p + u * su + v * sv);
            }
        }
        for k in 0..4u32 {
            let k2 = (k + 1) % 4;
            out.faces.push(vec![base + k, base + k2, base + 4 + k2, base + 4 + k]);
        }
        out.faces.push(vec![base + 3, base + 2, base + 1, base]);
        out.faces.push(vec![base + 4, base + 5, base + 6, base + 7]);
    }
    recalc_normals(&mut out);
    out
}

pub fn weld(m: &MeshData, dist: f32) -> MeshData {
    let mut out = m.clone();
    weld_map(&mut out, dist.max(1e-6));
    out.cleanup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::cube;

    fn closed(m: &MeshData) -> bool {
        m.edge_faces().values().all(|f| f.len() == 2)
    }

    #[test]
    fn inset_cube_top() {
        let mut m = cube();
        let top: Vec<bool> = m.verts.iter().map(|v| v.z > 0.5).collect();
        let s = inset(&mut m, &top, 0.2, false);
        assert_eq!(m.faces.len(), 6 + 4);
        assert_eq!(s.iter().filter(|x| **x).count(), 4);
        assert!(closed(&m));
    }

    #[test]
    fn bevel_whole_cube_is_closed() {
        let mut m = cube();
        let all = vec![true; 8];
        bevel_selected(&mut m, &all, 0.2);
        // 6 faces + 12 edge strips + 8 corner triangles.
        assert_eq!(m.faces.len(), 26);
        assert!(closed(&m), "bevelled cube has holes");
    }

    #[test]
    fn bevel_one_edge_is_closed() {
        let mut m = cube();
        let e = m.all_edges()[0];
        let s = sel_of(8, [e[0], e[1]]);
        bevel_selected(&mut m, &s, 0.2);
        assert!(closed(&m), "single-edge bevel has holes");
        assert_eq!(m.faces.len(), 7);
    }

    #[test]
    fn loop_cut_cube() {
        let mut m = cube();
        let e = m.all_edges()[0];
        let s = loop_cut(&mut m, e[0], e[1], 2);
        assert_eq!(m.faces.len(), 6 + 4 * 2);
        assert_eq!(s.iter().filter(|x| **x).count(), 8);
        assert!(closed(&m));
    }

    #[test]
    fn dissolve_and_bridge() {
        let mut m = crate::mesh::grid(3);
        let all = vec![true; m.verts.len()];
        assert_eq!(dissolve_faces(&mut m, &all), 1);
        assert_eq!(m.faces.len(), 1);
        assert_eq!(m.verts.len(), 12);
        let mut r = MeshData::default();
        for z in [0.0, 1.0] {
            let b = r.verts.len() as u32;
            for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                r.verts.push(vec3(x, y, z));
            }
            for k in 0..4 {
                r.edges.push([b + k, b + (k + 1) % 4]);
            }
        }
        let s = bridge(&mut r, &vec![true; 8]).unwrap();
        assert_eq!(r.faces.len(), 4);
        assert_eq!(s.iter().filter(|x| **x).count(), 8);
        for f in &r.faces {
            assert!(r.face_normal(f).dot(r.face_center(f) - vec3(0.0, 0.0, 0.5)) > 0.0);
        }
    }

    #[test]
    fn select_tools() {
        let m = crate::mesh::grid(4);
        let mut s = vec![false; m.verts.len()];
        s[12] = true;
        let g = select_more(&m, &s, true);
        assert_eq!(g.iter().filter(|x| **x).count(), 5);
        assert_eq!(select_linked(&m, &s).iter().filter(|x| **x).count(), 25);
        assert_eq!(edge_loop(&m, 12, 13).len(), 5);
        let mut c = cube();
        let top: Vec<bool> = c.verts.iter().map(|v| v.z > 0.5).collect();
        let d = duplicate(&mut c, &top);
        assert_eq!(c.faces.len(), 7);
        let part = separate(&mut c, &d).unwrap();
        assert_eq!(part.faces.len(), 1);
        assert_eq!(c.faces.len(), 6);
    }

    #[test]
    fn tris_quads_roundtrip() {
        let mut m = cube();
        triangulate(&mut m, &[]);
        assert_eq!(m.faces.len(), 12);
        tris_to_quads(&mut m, &[]);
        assert_eq!(m.faces.len(), 6);
        assert!(closed(&m));
    }

    #[test]
    fn spin_makes_a_closed_tube() {
        let mut m = MeshData { verts: vec![vec3(1.0, 0.0, 0.0), vec3(1.0, 0.0, 1.0)], faces: vec![], edges: vec![[0, 1]] };
        spin(&mut m, &[true, true], Vec3::ZERO, Vec3::Z, 360.0, 8);
        assert_eq!(m.faces.len(), 8);
        assert_eq!(m.verts.len(), 16);
    }

    #[test]
    fn recalc_fixes_flipped_face() {
        let mut m = cube();
        m.faces[2].reverse();
        recalc_normals(&mut m);
        for f in &m.faces {
            let c = m.face_center(f);
            assert!(m.face_normal(f).dot(c) > 0.0);
        }
    }
}
