//! Editable polygon meshes: primitives, edit-mode operations, modifiers and
//! the triangulated "evaluated" mesh used for drawing, picking and rendering.

use macroquad::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

/// A polygon mesh in object space (shared vertices, n-gon faces, optional loose edges).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct MeshData {
    pub verts: Vec<Vec3>,
    pub faces: Vec<Vec<u32>>,
    #[serde(default)]
    pub edges: Vec<[u32; 2]>,
}

fn ekey(a: u32, b: u32) -> (u32, u32) {
    if a < b {
        (a, b)
    } else {
        (b, a)
    }
}

impl MeshData {
    pub fn face_normal(&self, f: &[u32]) -> Vec3 {
        // Newell's method: robust for n-gons.
        let mut n = Vec3::ZERO;
        for i in 0..f.len() {
            let a = self.verts[f[i] as usize];
            let b = self.verts[f[(i + 1) % f.len()] as usize];
            n += vec3((a.y - b.y) * (a.z + b.z), (a.z - b.z) * (a.x + b.x), (a.x - b.x) * (a.y + b.y));
        }
        n.normalize_or_zero()
    }

    pub fn face_center(&self, f: &[u32]) -> Vec3 {
        f.iter().map(|&i| self.verts[i as usize]).sum::<Vec3>() / f.len().max(1) as f32
    }

    /// All unique edges (from faces and loose edges).
    pub fn all_edges(&self) -> Vec<[u32; 2]> {
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        for f in &self.faces {
            for i in 0..f.len() {
                let k = ekey(f[i], f[(i + 1) % f.len()]);
                if seen.insert(k) {
                    out.push([k.0, k.1]);
                }
            }
        }
        for e in &self.edges {
            let k = ekey(e[0], e[1]);
            if seen.insert(k) {
                out.push([k.0, k.1]);
            }
        }
        out
    }

    /// Edge -> faces using it.
    pub fn edge_faces(&self) -> HashMap<(u32, u32), Vec<usize>> {
        let mut m: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
        for (fi, f) in self.faces.iter().enumerate() {
            for i in 0..f.len() {
                m.entry(ekey(f[i], f[(i + 1) % f.len()])).or_default().push(fi);
            }
        }
        m
    }

    /// Area-weighted vertex normals.
    pub fn vertex_normals(&self) -> Vec<Vec3> {
        let mut n = vec![Vec3::ZERO; self.verts.len()];
        for f in &self.faces {
            let mut fnrm = Vec3::ZERO;
            for i in 0..f.len() {
                let a = self.verts[f[i] as usize];
                let b = self.verts[f[(i + 1) % f.len()] as usize];
                fnrm += vec3((a.y - b.y) * (a.z + b.z), (a.z - b.z) * (a.x + b.x), (a.x - b.x) * (a.y + b.y));
            }
            for &i in f {
                n[i as usize] += fnrm;
            }
        }
        n.into_iter().map(|v| v.normalize_or_zero()).collect()
    }

    pub fn bounds(&self) -> (Vec3, Vec3) {
        let mut lo = Vec3::splat(f32::MAX);
        let mut hi = Vec3::splat(f32::MIN);
        for v in &self.verts {
            lo = lo.min(*v);
            hi = hi.max(*v);
        }
        if self.verts.is_empty() {
            (Vec3::ZERO, Vec3::ZERO)
        } else {
            (lo, hi)
        }
    }

    /// Removes vertices not used by any face/edge and degenerate faces; remaps indices.
    pub fn cleanup(&mut self) {
        self.cleanup_remap();
    }

    /// `cleanup`, returning old vertex index -> new index (u32::MAX if removed).
    pub fn cleanup_remap(&mut self) -> Vec<u32> {
        for f in &mut self.faces {
            f.dedup();
            while f.len() > 1 && f.first() == f.last() {
                f.pop();
            }
        }
        self.faces.retain(|f| {
            let mut u = f.clone();
            u.sort();
            u.dedup();
            u.len() >= 3 && u.len() == f.len()
        });
        self.edges.retain(|e| e[0] != e[1]);
        let mut used = vec![false; self.verts.len()];
        for f in &self.faces {
            for &i in f {
                used[i as usize] = true;
            }
        }
        for e in &self.edges {
            used[e[0] as usize] = true;
            used[e[1] as usize] = true;
        }
        let mut remap = vec![u32::MAX; self.verts.len()];
        let mut nv = Vec::new();
        for (i, v) in self.verts.iter().enumerate() {
            if used[i] {
                remap[i] = nv.len() as u32;
                nv.push(*v);
            }
        }
        self.verts = nv;
        for f in &mut self.faces {
            for i in f.iter_mut() {
                *i = remap[*i as usize];
            }
        }
        for e in &mut self.edges {
            e[0] = remap[e[0] as usize];
            e[1] = remap[e[1] as usize];
        }
        let mut seen = std::collections::HashSet::new();
        self.edges.retain(|e| seen.insert(ekey(e[0], e[1])));
        remap
    }

    pub fn append(&mut self, other: &MeshData) {
        let off = self.verts.len() as u32;
        self.verts.extend_from_slice(&other.verts);
        self.faces.extend(other.faces.iter().map(|f| f.iter().map(|i| i + off).collect()));
        self.edges.extend(other.edges.iter().map(|e| [e[0] + off, e[1] + off]));
    }

    pub fn tri_count(&self) -> usize {
        self.faces.iter().map(|f| f.len().saturating_sub(2)).sum()
    }
}

// ---------------------------------------------------------------- primitives

fn ring(n: usize, r: f32, z: f32) -> Vec<Vec3> {
    (0..n)
        .map(|i| {
            let a = i as f32 / n as f32 * TAU;
            vec3(r * a.cos(), r * a.sin(), z)
        })
        .collect()
}

pub fn plane() -> MeshData {
    MeshData {
        verts: vec![vec3(-1., -1., 0.), vec3(1., -1., 0.), vec3(1., 1., 0.), vec3(-1., 1., 0.)],
        faces: vec![vec![0, 1, 2, 3]],
        edges: vec![],
    }
}

pub fn grid(n: usize) -> MeshData {
    let mut m = MeshData::default();
    for j in 0..=n {
        for i in 0..=n {
            m.verts.push(vec3(-1.0 + 2.0 * i as f32 / n as f32, -1.0 + 2.0 * j as f32 / n as f32, 0.0));
        }
    }
    let w = (n + 1) as u32;
    for j in 0..n as u32 {
        for i in 0..n as u32 {
            m.faces.push(vec![j * w + i, j * w + i + 1, (j + 1) * w + i + 1, (j + 1) * w + i]);
        }
    }
    m
}

pub fn cube() -> MeshData {
    let v = |x: f32, y: f32, z: f32| vec3(x, y, z);
    MeshData {
        verts: vec![
            v(-1., -1., -1.), v(1., -1., -1.), v(1., 1., -1.), v(-1., 1., -1.),
            v(-1., -1., 1.), v(1., -1., 1.), v(1., 1., 1.), v(-1., 1., 1.),
        ],
        faces: vec![vec![0, 3, 2, 1], vec![4, 5, 6, 7], vec![0, 1, 5, 4], vec![1, 2, 6, 5], vec![2, 3, 7, 6], vec![3, 0, 4, 7]],
        edges: vec![],
    }
}

pub fn circle(n: usize) -> MeshData {
    MeshData { verts: ring(n, 1.0, 0.0), faces: vec![], edges: (0..n as u32).map(|i| [i, (i + 1) % n as u32]).collect() }
}

pub fn uv_sphere(seg: usize, rings: usize) -> MeshData {
    let mut m = MeshData::default();
    m.verts.push(vec3(0., 0., 1.));
    for r in 1..rings {
        let th = r as f32 / rings as f32 * PI;
        for s in 0..seg {
            let ph = s as f32 / seg as f32 * TAU;
            m.verts.push(vec3(th.sin() * ph.cos(), th.sin() * ph.sin(), th.cos()));
        }
    }
    m.verts.push(vec3(0., 0., -1.));
    let bottom = (m.verts.len() - 1) as u32;
    let idx = |r: usize, s: usize| (1 + (r - 1) * seg + s % seg) as u32;
    for s in 0..seg {
        m.faces.push(vec![0, idx(1, s), idx(1, s + 1)]);
    }
    for r in 1..rings - 1 {
        for s in 0..seg {
            m.faces.push(vec![idx(r, s), idx(r + 1, s), idx(r + 1, s + 1), idx(r, s + 1)]);
        }
    }
    for s in 0..seg {
        m.faces.push(vec![bottom, idx(rings - 1, s + 1), idx(rings - 1, s)]);
    }
    m
}

pub fn ico_sphere(subdiv: usize) -> MeshData {
    let t = (1.0 + 5f32.sqrt()) / 2.0;
    let mut vs: Vec<Vec3> = [
        (-1., t, 0.), (1., t, 0.), (-1., -t, 0.), (1., -t, 0.),
        (0., -1., t), (0., 1., t), (0., -1., -t), (0., 1., -t),
        (t, 0., -1.), (t, 0., 1.), (-t, 0., -1.), (-t, 0., 1.),
    ]
    .iter()
    .map(|&(x, y, z)| vec3(x, y, z).normalize())
    .collect();
    let mut faces: Vec<[u32; 3]> = vec![
        [0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11],
        [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8],
        [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9],
        [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1],
    ];
    for _ in 0..subdiv {
        let mut mid: HashMap<(u32, u32), u32> = HashMap::new();
        let mut nf = Vec::new();
        let mut m = |a: u32, b: u32, vs: &mut Vec<Vec3>| -> u32 {
            *mid.entry(ekey(a, b)).or_insert_with(|| {
                vs.push(((vs[a as usize] + vs[b as usize]) * 0.5).normalize());
                (vs.len() - 1) as u32
            })
        };
        for f in &faces {
            let ab = m(f[0], f[1], &mut vs);
            let bc = m(f[1], f[2], &mut vs);
            let ca = m(f[2], f[0], &mut vs);
            nf.extend_from_slice(&[[f[0], ab, ca], [f[1], bc, ab], [f[2], ca, bc], [ab, bc, ca]]);
        }
        faces = nf;
    }
    MeshData { verts: vs, faces: faces.iter().map(|f| f.to_vec()).collect(), edges: vec![] }
}

pub fn cylinder(n: usize, top_r: f32) -> MeshData {
    let mut m = MeshData::default();
    m.verts.extend(ring(n, 1.0, -1.0));
    let n32 = n as u32;
    if top_r > 0.0 {
        m.verts.extend(ring(n, top_r, 1.0));
        for i in 0..n32 {
            let j = (i + 1) % n32;
            m.faces.push(vec![i, j, n32 + j, n32 + i]);
        }
        m.faces.push((n32..2 * n32).collect());
    } else {
        m.verts.push(vec3(0., 0., 1.));
        for i in 0..n32 {
            m.faces.push(vec![i, (i + 1) % n32, n32]);
        }
    }
    m.faces.push((0..n32).rev().collect());
    m
}

pub fn torus(ms: usize, ns: usize, major: f32, minor: f32) -> MeshData {
    let mut m = MeshData::default();
    for i in 0..ms {
        let u = i as f32 / ms as f32 * TAU;
        for j in 0..ns {
            let v = j as f32 / ns as f32 * TAU;
            let r = major + minor * v.cos();
            m.verts.push(vec3(r * u.cos(), r * u.sin(), minor * v.sin()));
        }
    }
    let id = |i: usize, j: usize| ((i % ms) * ns + j % ns) as u32;
    for i in 0..ms {
        for j in 0..ns {
            m.faces.push(vec![id(i, j), id(i + 1, j), id(i + 1, j + 1), id(i, j + 1)]);
        }
    }
    m
}

/// Capsule: a sphere stretched along Z.
pub fn capsule() -> MeshData {
    let mut m = uv_sphere(24, 12);
    for v in &mut m.verts {
        if v.z > 0.01 {
            v.z += 1.0;
        } else if v.z < -0.01 {
            v.z -= 1.0;
        }
        *v *= 0.5;
    }
    m
}

// ---------------------------------------------------------------- edit operations

/// Extrudes the selected region (faces fully selected; otherwise selected edges/verts).
/// Returns the new selection (vertex flags).
pub fn extrude(m: &mut MeshData, sel: &[bool]) -> Vec<bool> {
    let is_sel = |i: u32| sel.get(i as usize).copied().unwrap_or(false);
    let sel_faces: Vec<usize> = (0..m.faces.len()).filter(|&f| m.faces[f].iter().all(|&i| is_sel(i))).collect();
    let mut dup: HashMap<u32, u32> = HashMap::new();
    let mut get_dup = |i: u32, m: &mut MeshData| -> u32 {
        *dup.entry(i).or_insert_with(|| {
            m.verts.push(m.verts[i as usize]);
            (m.verts.len() - 1) as u32
        })
    };
    if !sel_faces.is_empty() {
        // Region extrude: boundary edges of the selected region get side quads.
        let mut count: HashMap<(u32, u32), u32> = HashMap::new();
        for &f in &sel_faces {
            let fv = &m.faces[f];
            for i in 0..fv.len() {
                *count.entry(ekey(fv[i], fv[(i + 1) % fv.len()])).or_default() += 1;
            }
        }
        let mut sides = Vec::new();
        for &f in &sel_faces {
            let fv = m.faces[f].clone();
            for i in 0..fv.len() {
                let (a, b) = (fv[i], fv[(i + 1) % fv.len()]);
                if count[&ekey(a, b)] == 1 {
                    sides.push((a, b));
                }
            }
        }
        for &f in &sel_faces {
            let fv = m.faces[f].clone();
            m.faces[f] = fv.iter().map(|&i| get_dup(i, m)).collect();
        }
        for (a, b) in sides {
            let (a2, b2) = (get_dup(a, m), get_dup(b, m));
            m.faces.push(vec![a, b, b2, a2]);
        }
    } else {
        // Edge / vertex extrude.
        let edges: Vec<[u32; 2]> = m.all_edges().into_iter().filter(|e| is_sel(e[0]) && is_sel(e[1])).collect();
        let ef = m.edge_faces();
        let mut used = std::collections::HashSet::new();
        for e in &edges {
            // Orient the new quad opposite to the adjacent face's winding.
            let (mut a, mut b) = (e[0], e[1]);
            if let Some(fs) = ef.get(&ekey(a, b)) {
                let f = &m.faces[fs[0]];
                let pa = f.iter().position(|&x| x == a).unwrap();
                if f[(pa + 1) % f.len()] == b {
                    std::mem::swap(&mut a, &mut b);
                }
            }
            let (a2, b2) = (get_dup(a, m), get_dup(b, m));
            m.faces.push(vec![a, b, b2, a2]);
            used.insert(e[0]);
            used.insert(e[1]);
        }
        for i in 0..sel.len() as u32 {
            if is_sel(i) && !used.contains(&i) {
                let d = get_dup(i, m);
                m.edges.push([i, d]);
            }
        }
    }
    let mut out = vec![false; m.verts.len()];
    for (_, &d) in dup.iter() {
        out[d as usize] = true;
    }
    out
}

/// Deletes selected vertices (and faces using them).
pub fn delete_verts(m: &mut MeshData, sel: &[bool]) {
    let s = |i: &u32| sel.get(*i as usize).copied().unwrap_or(false);
    m.faces.retain(|f| !f.iter().any(s));
    m.edges.retain(|e| !s(&e[0]) && !s(&e[1]));
    // Unused vertices (including the deleted ones) are dropped by cleanup.
    m.cleanup();
}

/// Deletes faces whose vertices are all selected (keeps the remaining geometry).
pub fn delete_faces(m: &mut MeshData, sel: &[bool]) {
    let s = |i: &u32| sel.get(*i as usize).copied().unwrap_or(false);
    m.faces.retain(|f| !f.iter().all(s));
    m.edges.retain(|e| !(s(&e[0]) && s(&e[1])));
    m.cleanup();
}

/// Merges the selected vertices at their centre.
pub fn merge_center(m: &mut MeshData, sel: &[bool]) -> Vec<bool> {
    let ids: Vec<usize> = (0..m.verts.len()).filter(|&i| sel.get(i).copied().unwrap_or(false)).collect();
    if ids.len() < 2 {
        return sel.to_vec();
    }
    let c = ids.iter().map(|&i| m.verts[i]).sum::<Vec3>() / ids.len() as f32;
    let target = ids[0] as u32;
    m.verts[ids[0]] = c;
    let set: std::collections::HashSet<u32> = ids.iter().map(|&i| i as u32).collect();
    for f in &mut m.faces {
        for i in f.iter_mut() {
            if set.contains(i) {
                *i = target;
            }
        }
    }
    for e in &mut m.edges {
        for i in e.iter_mut() {
            if set.contains(i) {
                *i = target;
            }
        }
    }
    m.cleanup();
    let mut out = vec![false; m.verts.len()];
    if let Some(i) = m.verts.iter().position(|v| (*v - c).length() < 1e-6) {
        out[i] = true;
    }
    out
}

/// Makes a face (3+ verts) or an edge (2 verts) from the selection.
pub fn fill(m: &mut MeshData, sel: &[bool]) -> bool {
    let ids: Vec<u32> = (0..m.verts.len() as u32).filter(|&i| sel.get(i as usize).copied().unwrap_or(false)).collect();
    match ids.len() {
        0 | 1 => false,
        2 => {
            m.edges.push([ids[0], ids[1]]);
            true
        }
        _ => {
            let c = ids.iter().map(|&i| m.verts[i as usize]).sum::<Vec3>() / ids.len() as f32;
            // Best-fit normal via Newell on the centroid fan.
            let mut n = Vec3::ZERO;
            for i in 0..ids.len() {
                let a = m.verts[ids[i] as usize] - c;
                let b = m.verts[ids[(i + 1) % ids.len()] as usize] - c;
                n += a.cross(b);
            }
            let n = if n.length() < 1e-6 { Vec3::Z } else { n.normalize() };
            let u = (m.verts[ids[0] as usize] - c).normalize_or_zero();
            let v = n.cross(u);
            let mut sorted = ids.clone();
            sorted.sort_by(|&a, &b| {
                let pa = m.verts[a as usize] - c;
                let pb = m.verts[b as usize] - c;
                pa.dot(v).atan2(pa.dot(u)).partial_cmp(&pb.dot(v).atan2(pb.dot(u))).unwrap()
            });
            m.faces.push(sorted);
            true
        }
    }
}

pub fn flip_normals(m: &mut MeshData, sel: &[bool]) {
    let all = !sel.iter().any(|s| *s);
    for f in &mut m.faces {
        if all || f.iter().all(|&i| sel.get(i as usize).copied().unwrap_or(false)) {
            f.reverse();
        }
    }
}

/// Subdivides selected faces (all faces if `sel` selects nothing) into quads.
pub fn subdivide(m: &mut MeshData, sel: &[bool]) -> Vec<bool> {
    let any = sel.iter().any(|s| *s);
    let chosen: Vec<bool> = m.faces.iter().map(|f| !any || f.iter().all(|&i| sel.get(i as usize).copied().unwrap_or(false))).collect();
    let mut mid: HashMap<(u32, u32), u32> = HashMap::new();
    let old_faces = std::mem::take(&mut m.faces);
    // Edge midpoints of chosen faces.
    for (fi, f) in old_faces.iter().enumerate() {
        if !chosen[fi] {
            continue;
        }
        for i in 0..f.len() {
            let k = ekey(f[i], f[(i + 1) % f.len()]);
            if !mid.contains_key(&k) {
                m.verts.push((m.verts[k.0 as usize] + m.verts[k.1 as usize]) * 0.5);
                mid.insert(k, (m.verts.len() - 1) as u32);
            }
        }
    }
    let mut new_sel = vec![false; m.verts.len()];
    for (fi, f) in old_faces.into_iter().enumerate() {
        let n = f.len();
        if chosen[fi] {
            let c = f.iter().map(|&i| m.verts[i as usize]).sum::<Vec3>() / n as f32;
            m.verts.push(c);
            new_sel.push(true);
            let ci = (m.verts.len() - 1) as u32;
            for k in 0..n {
                let prev = mid[&ekey(f[(k + n - 1) % n], f[k])];
                let next = mid[&ekey(f[k], f[(k + 1) % n])];
                m.faces.push(vec![f[k], next, ci, prev]);
                for i in [f[k], next, prev] {
                    new_sel[i as usize] = true;
                }
            }
        } else {
            // Insert midpoints into neighbours to avoid holes (they become n-gons).
            let mut nf = Vec::with_capacity(n * 2);
            for k in 0..n {
                nf.push(f[k]);
                if let Some(&mi) = mid.get(&ekey(f[k], f[(k + 1) % n])) {
                    nf.push(mi);
                }
            }
            m.faces.push(nf);
        }
    }
    new_sel.resize(m.verts.len(), false);
    new_sel
}

// ---------------------------------------------------------------- modifiers

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Modifier {
    Subsurf { levels: u32 },
    Mirror { x: bool, y: bool, z: bool },
    Array { count: u32, offset: [f32; 3] },
    Solidify { thickness: f32 },
    Smooth { factor: f32, repeat: u32 },
    Twist { angle: f32 },
    /// Bumps along the normals from 3D noise (rock, terrain, organic shapes).
    Displace { strength: f32, scale: f32, seed: f32 },
    /// Scales the cross-section along an axis: factor 0 = a point at the top.
    Taper {
        factor: f32,
        #[serde(default = "z_axis")]
        axis: u32,
    },
    /// Pushes every vertex out along its normal.
    Inflate { amount: f32 },
    /// Fewer vertices (vertex clustering): ratio 0.1 = rough, 0.9 = close to the original.
    Decimate { ratio: f32 },
    /// Rounds off sharp edges (edges sharper than `angle` degrees).
    Bevel {
        width: f32,
        #[serde(default = "bevel_angle")]
        angle: f32,
    },
    /// Turns every edge into a thin beam (cages, frames, lattices).
    Wireframe { thickness: f32 },
    /// Merges vertices closer than `distance`.
    Weld { distance: f32 },
    /// Splits every face into triangles.
    Triangulate,
}

fn bevel_angle() -> f32 {
    30.0
}

fn z_axis() -> u32 {
    2
}

impl Modifier {
    pub const KINDS: [&'static str; 14] = ["Subdivision Surface", "Mirror", "Array", "Solidify", "Bevel", "Smooth", "Twist", "Displace", "Taper", "Inflate", "Decimate", "Wireframe", "Weld", "Triangulate"];

    pub fn default_of(name: &str) -> Option<Modifier> {
        Some(match name.to_ascii_lowercase().as_str() {
            "subdivision surface" | "subsurf" | "subdivision" => Modifier::Subsurf { levels: 1 },
            "mirror" => Modifier::Mirror { x: true, y: false, z: false },
            "array" => Modifier::Array { count: 3, offset: [1.0, 0.0, 0.0] },
            "solidify" => Modifier::Solidify { thickness: 0.1 },
            "smooth" => Modifier::Smooth { factor: 0.5, repeat: 2 },
            "twist" => Modifier::Twist { angle: 90.0 },
            "displace" | "noise" => Modifier::Displace { strength: 0.2, scale: 2.0, seed: 1.0 },
            "taper" => Modifier::Taper { factor: 0.5, axis: 2 },
            "inflate" | "cast" => Modifier::Inflate { amount: 0.1 },
            "decimate" | "simplify" | "reduce" => Modifier::Decimate { ratio: 0.5 },
            "bevel" | "round" | "chamfer" => Modifier::Bevel { width: 0.1, angle: 30.0 },
            "wireframe" | "wire" | "frame" => Modifier::Wireframe { thickness: 0.05 },
            "weld" | "merge" | "merge by distance" => Modifier::Weld { distance: 0.001 },
            "triangulate" | "tris" => Modifier::Triangulate,
            _ => return None,
        })
    }

    pub fn label(&self) -> &'static str {
        match self {
            Modifier::Subsurf { .. } => "Subdivision Surface",
            Modifier::Mirror { .. } => "Mirror",
            Modifier::Array { .. } => "Array",
            Modifier::Solidify { .. } => "Solidify",
            Modifier::Smooth { .. } => "Smooth",
            Modifier::Twist { .. } => "Twist",
            Modifier::Displace { .. } => "Displace",
            Modifier::Taper { .. } => "Taper",
            Modifier::Inflate { .. } => "Inflate",
            Modifier::Decimate { .. } => "Decimate",
            Modifier::Bevel { .. } => "Bevel",
            Modifier::Wireframe { .. } => "Wireframe",
            Modifier::Weld { .. } => "Weld",
            Modifier::Triangulate => "Triangulate",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ModSlot {
    pub modifier: Modifier,
    #[serde(default = "yes")]
    pub enabled: bool,
}

fn yes() -> bool {
    true
}

pub fn apply_modifiers(base: &MeshData, mods: &[ModSlot]) -> MeshData {
    let mut m = base.clone();
    for slot in mods.iter().filter(|s| s.enabled) {
        m = apply_modifier(&m, &slot.modifier);
    }
    m
}

pub fn apply_modifier(m: &MeshData, md: &Modifier) -> MeshData {
    match md {
        Modifier::Subsurf { levels } => {
            let mut out = m.clone();
            for _ in 0..(*levels).min(4) {
                // Each level makes about 4x the faces: stop before it gets slow.
                if out.faces.len() * 4 > SUBSURF_MAX_FACES {
                    break;
                }
                out = catmull_clark(&out);
            }
            out
        }
        Modifier::Displace { strength, scale, seed } => {
            let mut out = m.clone();
            let n = out.vertex_normals();
            for (i, v) in out.verts.iter_mut().enumerate() {
                let p = *v * *scale;
                let d = (noise3(p.x + seed * 13.1, p.y, p.z) + 0.5 * noise3(p.x * 2.0, p.y * 2.0 + seed, p.z * 2.0)) * strength;
                *v += n[i] * d;
            }
            out
        }
        Modifier::Taper { factor, axis } => {
            let mut out = m.clone();
            let a = (*axis).min(2) as usize;
            let (lo, hi) = out.bounds();
            let h = hi[a] - lo[a];
            for v in &mut out.verts {
                let t = if h > 1e-6 { (v[a] - lo[a]) / h } else { 0.0 };
                let sc = 1.0 + (factor - 1.0) * t;
                for c in 0..3 {
                    if c != a {
                        v[c] *= sc;
                    }
                }
            }
            out
        }
        Modifier::Inflate { amount } => {
            let mut out = m.clone();
            let n = out.vertex_normals();
            for (i, v) in out.verts.iter_mut().enumerate() {
                *v += n[i] * *amount;
            }
            out
        }
        Modifier::Decimate { ratio } => decimate(m, *ratio),
        Modifier::Bevel { width, angle } => {
            if m.faces.len() > 20_000 {
                return m.clone();
            }
            crate::modeling::bevel_sharp(m, *width, *angle)
        }
        Modifier::Wireframe { thickness } => {
            if m.all_edges().len() > 20_000 {
                return m.clone();
            }
            crate::modeling::wireframe(m, *thickness)
        }
        Modifier::Weld { distance } => crate::modeling::weld(m, *distance),
        Modifier::Triangulate => {
            let mut o = m.clone();
            crate::modeling::triangulate(&mut o, &[]);
            o
        }
        Modifier::Mirror { x, y, z } => {
            let mut out = m.clone();
            for (axis, on) in [(0usize, *x), (1, *y), (2, *z)] {
                if on {
                    out = mirror(&out, axis);
                }
            }
            out
        }
        Modifier::Array { count, offset } => {
            let (lo, hi) = m.bounds();
            let size = hi - lo;
            let step = Vec3::from_array(*offset) * size;
            let mut out = MeshData::default();
            for i in 0..(*count).clamp(1, 200) {
                let mut c = m.clone();
                for v in &mut c.verts {
                    *v += step * i as f32;
                }
                out.append(&c);
            }
            out
        }
        Modifier::Solidify { thickness } => solidify(m, *thickness),
        Modifier::Smooth { factor, repeat } => {
            let mut out = m.clone();
            let edges = out.all_edges();
            for _ in 0..(*repeat).min(50) {
                let mut acc = vec![Vec3::ZERO; out.verts.len()];
                let mut cnt = vec![0f32; out.verts.len()];
                for e in &edges {
                    let (a, b) = (e[0] as usize, e[1] as usize);
                    acc[a] += out.verts[b];
                    acc[b] += out.verts[a];
                    cnt[a] += 1.0;
                    cnt[b] += 1.0;
                }
                for i in 0..out.verts.len() {
                    if cnt[i] > 0.0 {
                        let avg = acc[i] / cnt[i];
                        out.verts[i] = out.verts[i].lerp(avg, *factor);
                    }
                }
            }
            out
        }
        Modifier::Twist { angle } => {
            let mut out = m.clone();
            let (lo, hi) = out.bounds();
            let h = (hi.z - lo.z).max(1e-6);
            for v in &mut out.verts {
                let t = (v.z - lo.z) / h - 0.5;
                let a = angle.to_radians() * t;
                let (s, c) = a.sin_cos();
                *v = vec3(v.x * c - v.y * s, v.x * s + v.y * c, v.z);
            }
            out
        }
    }
}

fn mirror(m: &MeshData, axis: usize) -> MeshData {
    let eps = 1e-4;
    let mut out = m.clone();
    let mut map = vec![0u32; m.verts.len()];
    for (i, v) in m.verts.iter().enumerate() {
        if v[axis].abs() < eps {
            map[i] = i as u32;
        } else {
            let mut w = *v;
            w[axis] = -w[axis];
            out.verts.push(w);
            map[i] = out.verts.len() as u32 - 1;
        }
    }
    for f in &m.faces {
        if f.iter().all(|&i| m.verts[i as usize][axis].abs() < eps) {
            continue;
        }
        out.faces.push(f.iter().rev().map(|&i| map[i as usize]).collect());
    }
    for e in &m.edges {
        let (a, b) = (map[e[0] as usize], map[e[1] as usize]);
        if a != e[0] || b != e[1] {
            out.edges.push([a, b]);
        }
    }
    out
}

fn solidify(m: &MeshData, t: f32) -> MeshData {
    let mut out = m.clone();
    let n = m.verts.len() as u32;
    let normals = m.vertex_normals();
    for (i, v) in m.verts.iter().enumerate() {
        out.verts.push(*v - normals[i] * t);
    }
    for f in &m.faces {
        out.faces.push(f.iter().rev().map(|&i| i + n).collect());
    }
    let ef = m.edge_faces();
    for f in &m.faces {
        for i in 0..f.len() {
            let (a, b) = (f[i], f[(i + 1) % f.len()]);
            if ef[&ekey(a, b)].len() == 1 {
                out.faces.push(vec![b, a, a + n, b + n]);
            }
        }
    }
    out
}

pub fn catmull_clark(m: &MeshData) -> MeshData {
    let nv = m.verts.len();
    let mut edge_idx: HashMap<(u32, u32), usize> = HashMap::new();
    let mut edges: Vec<(u32, u32)> = Vec::new();
    let mut edge_faces: Vec<Vec<usize>> = Vec::new();
    for (fi, f) in m.faces.iter().enumerate() {
        for i in 0..f.len() {
            let k = ekey(f[i], f[(i + 1) % f.len()]);
            let ei = *edge_idx.entry(k).or_insert_with(|| {
                edges.push(k);
                edge_faces.push(Vec::new());
                edges.len() - 1
            });
            edge_faces[ei].push(fi);
        }
    }
    let face_pts: Vec<Vec3> = m.faces.iter().map(|f| m.face_center(f)).collect();
    let edge_pts: Vec<Vec3> = edges
        .iter()
        .enumerate()
        .map(|(ei, &(a, b))| {
            let (va, vb) = (m.verts[a as usize], m.verts[b as usize]);
            if edge_faces[ei].len() == 2 {
                (va + vb + face_pts[edge_faces[ei][0]] + face_pts[edge_faces[ei][1]]) * 0.25
            } else {
                (va + vb) * 0.5
            }
        })
        .collect();
    let mut v_faces: Vec<Vec<usize>> = vec![Vec::new(); nv];
    for (fi, f) in m.faces.iter().enumerate() {
        for &i in f {
            v_faces[i as usize].push(fi);
        }
    }
    let mut v_edges: Vec<Vec<usize>> = vec![Vec::new(); nv];
    for (ei, &(a, b)) in edges.iter().enumerate() {
        v_edges[a as usize].push(ei);
        v_edges[b as usize].push(ei);
    }
    let mut verts = Vec::with_capacity(nv + edges.len() + m.faces.len());
    for v in 0..nv {
        let p = m.verts[v];
        let boundary: Vec<usize> = v_edges[v].iter().copied().filter(|&e| edge_faces[e].len() != 2).collect();
        let np = if v_faces[v].is_empty() {
            p
        } else if !boundary.is_empty() {
            if boundary.len() == 2 {
                let other = |e: usize| {
                    let (a, b) = edges[e];
                    m.verts[if a as usize == v { b } else { a } as usize]
                };
                p * 0.75 + (other(boundary[0]) + other(boundary[1])) * 0.125
            } else {
                p
            }
        } else {
            let n = v_edges[v].len() as f32;
            let f = v_faces[v].iter().map(|&fi| face_pts[fi]).sum::<Vec3>() / v_faces[v].len() as f32;
            let r = v_edges[v]
                .iter()
                .map(|&e| (m.verts[edges[e].0 as usize] + m.verts[edges[e].1 as usize]) * 0.5)
                .sum::<Vec3>()
                / n;
            (f + r * 2.0 + p * (n - 3.0)) / n
        };
        verts.push(np);
    }
    let e_off = nv as u32;
    verts.extend_from_slice(&edge_pts);
    let f_off = e_off + edges.len() as u32;
    verts.extend_from_slice(&face_pts);
    let mut faces = Vec::with_capacity(m.faces.len() * 4);
    for (fi, f) in m.faces.iter().enumerate() {
        let n = f.len();
        for k in 0..n {
            let next = e_off + edge_idx[&ekey(f[k], f[(k + 1) % n])] as u32;
            let prev = e_off + edge_idx[&ekey(f[(k + n - 1) % n], f[k])] as u32;
            faces.push(vec![f[k], next, f_off + fi as u32, prev]);
        }
    }
    MeshData { verts, faces, edges: m.edges.clone() }
}

// ---------------------------------------------------------------- evaluated mesh

/// Triangulated, render-ready mesh (object space).
pub struct EvalMesh {
    pub pos: Vec<Vec3>,
    pub tris: Vec<[u32; 3]>,
    pub vnormals: Vec<Vec3>,
    pub edges: Vec<[u32; 2]>,
    /// Triangle edges with their (one or two) adjacent triangles, for silhouettes.
    pub adj: Vec<(u32, u32, u32, Option<u32>)>,
    pub nverts: usize,
    pub nfaces: usize,
    /// For each triangle, the face-corner indices (faces in order) its vertices come from.
    pub tri_corners: Vec<[u32; 3]>,
    /// Topology signature (matches `PaintTexture::sig` when the texture fits this mesh).
    pub sig: u64,
    /// How many face corners the mesh has (a texture needs one UV for each).
    pub corners: usize,
}

/// Hash of the face list: textures painted on a mesh stay valid while this is unchanged.
pub fn topo_sig(m: &MeshData) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    m.verts.len().hash(&mut h);
    m.faces.hash(&mut h);
    h.finish()
}

impl EvalMesh {
    pub fn build(m: &MeshData) -> EvalMesh {
        let mut tris = Vec::with_capacity(m.tri_count());
        let mut tri_corners = Vec::with_capacity(m.tri_count());
        let mut corner = 0u32;
        for f in &m.faces {
            for i in 1..f.len().saturating_sub(1) {
                tris.push([f[0], f[i], f[i + 1]]);
                tri_corners.push([corner, corner + i as u32, corner + i as u32 + 1]);
            }
            corner += f.len() as u32;
        }
        // Silhouette adjacency uses polygon edges (so quad diagonals never show).
        let mut map: HashMap<(u32, u32), usize> = HashMap::new();
        let mut adj: Vec<(u32, u32, u32, Option<u32>)> = Vec::new();
        let mut tri_of_face = Vec::with_capacity(m.faces.len());
        let mut t = 0u32;
        for f in &m.faces {
            tri_of_face.push(t);
            t += f.len().saturating_sub(2) as u32;
        }
        for (fi, f) in m.faces.iter().enumerate() {
            if f.len() < 3 {
                continue;
            }
            let ti = tri_of_face[fi];
            for i in 0..f.len() {
                let k = ekey(f[i], f[(i + 1) % f.len()]);
                if let Some(&idx) = map.get(&k) {
                    if adj[idx].3.is_none() {
                        adj[idx].3 = Some(ti);
                    }
                } else {
                    map.insert(k, adj.len());
                    adj.push((k.0, k.1, ti, None));
                }
            }
        }
        EvalMesh {
            pos: m.verts.clone(),
            tris,
            vnormals: m.vertex_normals(),
            edges: m.all_edges(),
            adj,
            nverts: m.verts.len(),
            nfaces: m.faces.len(),
            tri_corners,
            sig: topo_sig(m),
            corners: m.faces.iter().map(|f| f.len()).sum(),
        }
    }
}

// ---------------------------------------------------------------- wire shapes

/// Edges for non-mesh objects (light, camera, empty).
pub fn wire_shape(kind: crate::scene::Kind) -> Vec<(Vec3, Vec3)> {
    use crate::scene::Kind;
    let mut e = Vec::new();
    match kind {
        Kind::Empty => {
            for a in [Vec3::X, Vec3::Y, Vec3::Z] {
                e.push((-a, a));
            }
        }
        Kind::Light => {
            let n = 16;
            let r = ring(n, 0.18, 0.0);
            for i in 0..n {
                let (a, b) = (r[i], r[(i + 1) % n]);
                e.push((a, b));
                e.push((vec3(a.x, 0.0, a.y), vec3(b.x, 0.0, b.y)));
                e.push((vec3(0.0, a.x, a.y), vec3(0.0, b.x, b.y)));
            }
        }
        Kind::Camera => {
            let (w, h, d) = (0.5, 0.28, 1.0);
            let c = [vec3(-w, -h, -d), vec3(w, -h, -d), vec3(w, h, -d), vec3(-w, h, -d)];
            for i in 0..4 {
                e.push((Vec3::ZERO, c[i]));
                e.push((c[i], c[(i + 1) % 4]));
            }
            let t = [vec3(-w * 0.6, h * 1.15, -d), vec3(w * 0.6, h * 1.15, -d), vec3(0.0, h * 1.8, -d)];
            for i in 0..3 {
                e.push((t[i], t[(i + 1) % 3]));
            }
        }
        _ => {}
    }
    e
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cube_subsurf_counts() {
        let c = catmull_clark(&cube());
        assert_eq!(c.faces.len(), 24);
        assert_eq!(c.verts.len(), 8 + 12 + 6);
    }

    #[test]
    fn extrude_top_face() {
        let mut m = cube();
        let mut sel = vec![false; 8];
        for i in 4..8 {
            sel[i] = true;
        }
        let ns = extrude(&mut m, &sel);
        assert_eq!(m.verts.len(), 12);
        assert_eq!(m.faces.len(), 10);
        assert_eq!(ns.iter().filter(|s| **s).count(), 4);
        // Side faces of an extruded top face point outward.
        let n = m.face_normal(&m.faces[6]);
        assert!(n.z.abs() < 1e-4);
    }

    #[test]
    fn delete_and_merge() {
        let mut m = cube();
        let mut sel = vec![false; 8];
        sel[0] = true;
        delete_verts(&mut m, &sel);
        assert_eq!(m.verts.len(), 7);
        assert_eq!(m.faces.len(), 3);
        let mut m = cube();
        let sel = vec![true; 8];
        let s = merge_center(&mut m, &sel);
        assert_eq!(m.faces.len(), 0);
        assert!(s.len() <= 1);
    }

    #[test]
    fn mirror_and_solidify() {
        let mut p = plane();
        for v in &mut p.verts {
            v.x += 1.0;
        }
        let m = apply_modifier(&p, &Modifier::Mirror { x: true, y: false, z: false });
        assert_eq!(m.faces.len(), 2);
        assert_eq!(m.verts.len(), 6);
        let s = solidify(&plane(), 0.1);
        assert_eq!(s.faces.len(), 6);
    }

    #[test]
    fn subdivide_plane() {
        let mut p = plane();
        let sel = subdivide(&mut p, &[]);
        assert_eq!(p.faces.len(), 4);
        assert_eq!(p.verts.len(), 9);
        assert_eq!(sel.len(), 9);
    }
}

/// Faces a subdivision may make (phones get fewer: they draw every face each frame).
#[cfg(any(target_os = "android", target_os = "ios"))]
pub const SUBSURF_MAX_FACES: usize = 16_000;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub const SUBSURF_MAX_FACES: usize = 60_000;

fn hash3(x: i32, y: i32, z: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374761393) ^ (y as u32).wrapping_mul(668265263) ^ (z as u32).wrapping_mul(2147483647);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    ((h ^ (h >> 16)) & 0xffff) as f32 / 65535.0
}

/// Smooth value noise in -1..1.
pub fn noise3(x: f32, y: f32, z: f32) -> f32 {
    let (xi, yi, zi) = (x.floor() as i32, y.floor() as i32, z.floor() as i32);
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let (u, v, w) = (s(x - x.floor()), s(y - y.floor()), s(z - z.floor()));
    let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let c = |i, j, k| hash3(xi + i, yi + j, zi + k);
    l(l(l(c(0, 0, 0), c(1, 0, 0), u), l(c(0, 1, 0), c(1, 1, 0), u), v), l(l(c(0, 0, 1), c(1, 0, 1), u), l(c(0, 1, 1), c(1, 1, 1), u), v), w) * 2.0 - 1.0
}

/// Vertex-clustering decimation: vertices in the same grid cell merge.
pub fn decimate(m: &MeshData, ratio: f32) -> MeshData {
    let ratio = ratio.clamp(0.02, 1.0);
    if ratio >= 0.999 || m.verts.len() < 8 {
        return m.clone();
    }
    let (lo, hi) = m.bounds();
    let size = (hi - lo).max_element().max(1e-6);
    // Aim for about ratio x the vertices: cells along the longest side.
    let target = (m.verts.len() as f32 * ratio).max(8.0);
    let mut cells_n = target.sqrt().max(2.0);
    let mut out;
    loop {
        let cell = size / cells_n;
        let mut map = std::collections::HashMap::new();
        let mut sums: Vec<(Vec3, f32)> = Vec::new();
        let mut remap = vec![0u32; m.verts.len()];
        for (i, v) in m.verts.iter().enumerate() {
            let k = (((v.x - lo.x) / cell).floor() as i32, ((v.y - lo.y) / cell).floor() as i32, ((v.z - lo.z) / cell).floor() as i32);
            let id = *map.entry(k).or_insert_with(|| {
                sums.push((Vec3::ZERO, 0.0));
                sums.len() as u32 - 1
            });
            sums[id as usize].0 += *v;
            sums[id as usize].1 += 1.0;
            remap[i] = id;
        }
        out = MeshData::default();
        out.verts = sums.iter().map(|(s, n)| *s / *n).collect();
        for f in &m.faces {
            let mut nf: Vec<u32> = Vec::new();
            for &i in f {
                let r = remap[i as usize];
                if nf.last() != Some(&r) && !nf.contains(&r) {
                    nf.push(r);
                }
            }
            if nf.len() >= 3 {
                out.faces.push(nf);
            }
        }
        if out.verts.len() as f32 <= target * 1.3 || cells_n <= 2.0 {
            break;
        }
        cells_n *= 0.8;
    }
    out
}
