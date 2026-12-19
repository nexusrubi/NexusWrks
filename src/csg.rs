//! Boolean modelling (union / difference / intersect) with a BSP tree, the classic
//! constructive solid geometry method. Works on closed meshes in one shared space.

use crate::mesh::MeshData;
use macroquad::prelude::*;

const EPS: f32 = 1e-5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoolOp {
    Union,
    Difference,
    Intersect,
}

impl BoolOp {
    pub fn parse(s: &str) -> BoolOp {
        match s.to_ascii_lowercase().as_str() {
            "union" | "add" | "join" | "combine" => BoolOp::Union,
            "intersect" | "intersection" | "and" | "common" => BoolOp::Intersect,
            _ => BoolOp::Difference,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            BoolOp::Union => "Union",
            BoolOp::Difference => "Difference",
            BoolOp::Intersect => "Intersect",
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Plane {
    n: Vec3,
    w: f32,
}

impl Plane {
    fn from_pts(a: Vec3, b: Vec3, c: Vec3) -> Option<Plane> {
        let n = (b - a).cross(c - a);
        if n.length_squared() < 1e-14 {
            return None;
        }
        let n = n.normalize();
        Some(Plane { n, w: n.dot(a) })
    }
    fn flip(&mut self) {
        self.n = -self.n;
        self.w = -self.w;
    }
}

#[derive(Clone, Debug)]
struct Poly {
    v: Vec<Vec3>,
    plane: Plane,
}

impl Poly {
    fn new(v: Vec<Vec3>) -> Option<Poly> {
        // Newell normal, robust for slightly bent n-gons.
        let mut n = Vec3::ZERO;
        for i in 0..v.len() {
            let (a, b) = (v[i], v[(i + 1) % v.len()]);
            n += vec3((a.y - b.y) * (a.z + b.z), (a.z - b.z) * (a.x + b.x), (a.x - b.x) * (a.y + b.y));
        }
        if n.length_squared() < 1e-14 {
            return Plane::from_pts(v[0], v[1], v[2]).map(|plane| Poly { v, plane });
        }
        let n = n.normalize();
        Some(Poly { plane: Plane { n, w: n.dot(v[0]) }, v })
    }
    fn flip(&mut self) {
        self.v.reverse();
        self.plane.flip();
    }
}

const COPLANAR: u8 = 0;
const FRONT: u8 = 1;
const BACK: u8 = 2;
const SPANNING: u8 = 3;

/// Sorts `p` against `pl` into the four lists.
fn split(pl: &Plane, p: &Poly, cf: &mut Vec<Poly>, cb: &mut Vec<Poly>, f: &mut Vec<Poly>, b: &mut Vec<Poly>) {
    let mut kind = 0u8;
    let types: Vec<u8> = p
        .v
        .iter()
        .map(|v| {
            let t = pl.n.dot(*v) - pl.w;
            let ty = if t < -EPS { BACK } else if t > EPS { FRONT } else { COPLANAR };
            kind |= ty;
            ty
        })
        .collect();
    match kind {
        COPLANAR => {
            if pl.n.dot(p.plane.n) > 0.0 {
                cf.push(p.clone())
            } else {
                cb.push(p.clone())
            }
        }
        FRONT => f.push(p.clone()),
        BACK => b.push(p.clone()),
        _ => {
            let (mut fv, mut bv) = (Vec::new(), Vec::new());
            let n = p.v.len();
            for i in 0..n {
                let j = (i + 1) % n;
                let (ti, tj) = (types[i], types[j]);
                let (vi, vj) = (p.v[i], p.v[j]);
                if ti != BACK {
                    fv.push(vi);
                }
                if ti != FRONT {
                    bv.push(vi);
                }
                if (ti | tj) == SPANNING {
                    let t = (pl.w - pl.n.dot(vi)) / pl.n.dot(vj - vi);
                    let v = vi.lerp(vj, t);
                    fv.push(v);
                    bv.push(v);
                }
            }
            if fv.len() >= 3 {
                f.push(Poly { v: fv, plane: p.plane });
            }
            if bv.len() >= 3 {
                b.push(Poly { v: bv, plane: p.plane });
            }
        }
    }
}

#[derive(Default)]
struct Node {
    plane: Option<Plane>,
    front: Option<Box<Node>>,
    back: Option<Box<Node>>,
    polys: Vec<Poly>,
}

impl Node {
    fn new(polys: Vec<Poly>) -> Node {
        let mut n = Node::default();
        n.build(polys);
        n
    }

    fn invert(&mut self) {
        for p in &mut self.polys {
            p.flip();
        }
        if let Some(pl) = &mut self.plane {
            pl.flip();
        }
        if let Some(f) = &mut self.front {
            f.invert();
        }
        if let Some(b) = &mut self.back {
            b.invert();
        }
        std::mem::swap(&mut self.front, &mut self.back);
    }

    /// Removes the parts of `polys` inside this tree.
    fn clip_polys(&self, polys: Vec<Poly>) -> Vec<Poly> {
        let Some(pl) = &self.plane else { return polys };
        let (mut f, mut b) = (Vec::new(), Vec::new());
        for p in &polys {
            let (mut cf, mut cb) = (Vec::new(), Vec::new());
            split(pl, p, &mut cf, &mut cb, &mut f, &mut b);
            f.extend(cf);
            b.extend(cb);
        }
        let f = match &self.front {
            Some(n) => n.clip_polys(f),
            None => f,
        };
        let b = match &self.back {
            Some(n) => n.clip_polys(b),
            None => Vec::new(),
        };
        let mut out = f;
        out.extend(b);
        out
    }

    fn clip_to(&mut self, other: &Node) {
        self.polys = other.clip_polys(std::mem::take(&mut self.polys));
        if let Some(f) = &mut self.front {
            f.clip_to(other);
        }
        if let Some(b) = &mut self.back {
            b.clip_to(other);
        }
    }

    fn all(&self, out: &mut Vec<Poly>) {
        out.extend(self.polys.iter().cloned());
        if let Some(f) = &self.front {
            f.all(out);
        }
        if let Some(b) = &self.back {
            b.all(out);
        }
    }

    fn build(&mut self, polys: Vec<Poly>) {
        if polys.is_empty() {
            return;
        }
        let pl = *self.plane.get_or_insert(polys[0].plane);
        let (mut f, mut b) = (Vec::new(), Vec::new());
        for p in &polys {
            let (mut cf, mut cb) = (Vec::new(), Vec::new());
            split(&pl, p, &mut cf, &mut cb, &mut f, &mut b);
            self.polys.extend(cf);
            self.polys.extend(cb);
        }
        if !f.is_empty() {
            self.front.get_or_insert_with(Default::default).build(f);
        }
        if !b.is_empty() {
            self.back.get_or_insert_with(Default::default).build(b);
        }
    }
}

fn to_polys(m: &MeshData) -> Vec<Poly> {
    m.faces
        .iter()
        .filter(|f| f.len() >= 3)
        .filter_map(|f| Poly::new(f.iter().map(|&i| m.verts[i as usize]).collect()))
        .collect()
}

fn from_polys(polys: Vec<Poly>) -> MeshData {
    let mut m = MeshData::default();
    for p in polys {
        let b = m.verts.len() as u32;
        m.verts.extend(p.v.iter().copied());
        m.faces.push((0..p.v.len() as u32).map(|i| b + i).collect());
    }
    // Weld the shared corners back together.
    let mut grid: std::collections::HashMap<[i64; 3], u32> = std::collections::HashMap::new();
    let q = 1e4;
    let mut remap = vec![0u32; m.verts.len()];
    for (i, v) in m.verts.iter().enumerate() {
        let k = [(v.x * q).round() as i64, (v.y * q).round() as i64, (v.z * q).round() as i64];
        remap[i] = *grid.entry(k).or_insert(i as u32);
    }
    for f in &mut m.faces {
        for i in f.iter_mut() {
            *i = remap[*i as usize];
        }
    }
    m.cleanup();
    m
}

fn run(a: &MeshData, b: &MeshData, op: BoolOp) -> MeshData {
    let mut na = Node::new(to_polys(a));
    let mut nb = Node::new(to_polys(b));
    match op {
        BoolOp::Union => {
            na.clip_to(&nb);
            nb.clip_to(&na);
            nb.invert();
            nb.clip_to(&na);
            nb.invert();
            let mut p = Vec::new();
            nb.all(&mut p);
            na.build(p);
        }
        BoolOp::Difference => {
            na.invert();
            na.clip_to(&nb);
            nb.clip_to(&na);
            nb.invert();
            nb.clip_to(&na);
            nb.invert();
            let mut p = Vec::new();
            nb.all(&mut p);
            na.build(p);
            na.invert();
        }
        BoolOp::Intersect => {
            na.invert();
            nb.clip_to(&na);
            nb.invert();
            na.clip_to(&nb);
            nb.clip_to(&na);
            let mut p = Vec::new();
            nb.all(&mut p);
            na.build(p);
            na.invert();
        }
    }
    let mut out = Vec::new();
    na.all(&mut out);
    from_polys(out)
}

/// Max faces per side: BSP time grows fast, keep phones responsive.
pub const MAX_FACES: usize = 6000;

/// Runs the boolean on a big-stack thread (deep trees recurse a lot).
pub fn boolean(a: &MeshData, b: &MeshData, op: BoolOp) -> Result<MeshData, String> {
    if a.faces.len() > MAX_FACES || b.faces.len() > MAX_FACES {
        return Err(format!("too many faces for a boolean (limit {MAX_FACES} each); add a Decimate modifier first"));
    }
    let (a, b) = (a.clone(), b.clone());
    let h = std::thread::Builder::new().stack_size(64 << 20).spawn(move || run(&a, &b, op)).map_err(|e| e.to_string())?;
    h.join().map_err(|_| "the boolean failed on this shape".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::cube;

    fn moved(m: &MeshData, d: Vec3) -> MeshData {
        let mut m = m.clone();
        for v in &mut m.verts {
            *v += d;
        }
        m
    }

    fn volume(m: &MeshData) -> f32 {
        let mut v = 0.0;
        for f in &m.faces {
            for k in 1..f.len() - 1 {
                let (a, b, c) = (m.verts[f[0] as usize], m.verts[f[k] as usize], m.verts[f[k + 1] as usize]);
                v += a.dot(b.cross(c)) / 6.0;
            }
        }
        v
    }

    #[test]
    fn boolean_volumes() {
        let a = cube();
        let b = moved(&cube(), vec3(1.0, 0.0, 0.0));
        assert!((volume(&a) - 8.0).abs() < 1e-3);
        let u = boolean(&a, &b, BoolOp::Union).unwrap();
        assert!((volume(&u) - 12.0).abs() < 1e-2, "union {}", volume(&u));
        let d = boolean(&a, &b, BoolOp::Difference).unwrap();
        assert!((volume(&d) - 4.0).abs() < 1e-2, "difference {}", volume(&d));
        let i = boolean(&a, &b, BoolOp::Intersect).unwrap();
        assert!((volume(&i) - 4.0).abs() < 1e-2, "intersect {}", volume(&i));
    }
}
