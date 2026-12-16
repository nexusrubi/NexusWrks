//! Extra ready-made shapes for building (by hand or by an AI): pyramids, wedges,
//! stairs, tubes, rounded boxes, arches, domes, prisms and tuned cylinders.
//! Like the primitives, most fill the box -1..1 (2 m) so `dimensions` / `scale`
//! work the same way; faces wind counter-clockwise seen from outside.

use crate::mesh::MeshData;
use macroquad::prelude::*;
use serde_json::Value;
use std::f32::consts::{PI, TAU};

fn num(c: &Value, keys: &[&str]) -> Option<f32> {
    keys.iter().find_map(|k| c.get(*k).and_then(|v| v.as_f64())).map(|v| v as f32)
}

/// Names `create` understands besides the built-in primitives.
pub const NAMES: &str = "pyramid, wedge (ramp), stairs, tube (pipe), rounded_cube, arch, dome (hemisphere), prism, plus cylinder/cone/sphere with sides/segments/radius_top";

/// Builds a shape by name; `c` holds optional parameters.
pub fn make(name: &str, c: &Value) -> Option<(MeshData, bool)> {
    let n = name.to_ascii_lowercase().replace(['_', '-'], " ");
    let sides = num(c, &["sides", "segments", "vertices"]).map(|v| (v.round() as usize).clamp(3, 128));
    Some(match n.as_str() {
        "pyramid" => (pyramid(sides.unwrap_or(4)), false),
        "wedge" | "ramp" | "slope" => (wedge(), false),
        "stairs" | "staircase" | "steps" => (stairs(num(c, &["steps"]).map_or(6, |v| (v.round() as usize).clamp(1, 64))), false),
        "tube" | "pipe" | "ring" | "hollow cylinder" => (tube(sides.unwrap_or(32), num(c, &["inner", "inner_radius", "hole"]).unwrap_or(0.7).clamp(0.05, 0.98)), true),
        "rounded cube" | "rounded box" | "round cube" | "rounded" => (rounded_cube(num(c, &["roundness", "bevel"]).unwrap_or(0.3).clamp(0.02, 1.0)), true),
        "arch" | "archway" => (arch(sides.unwrap_or(24), num(c, &["inner", "opening"]).unwrap_or(0.6).clamp(0.1, 0.95)), false),
        "dome" | "hemisphere" | "half sphere" => (dome(sides.unwrap_or(32)), true),
        "prism" => (crate::mesh::cylinder(sides.unwrap_or(6), 1.0), false),
        "cylinder" if sides.is_some() || c.get("radius_top").is_some() => {
            (crate::mesh::cylinder(sides.unwrap_or(32), num(c, &["radius_top"]).unwrap_or(1.0).max(0.0)), sides.map_or(true, |s| s > 12))
        }
        "cone" if sides.is_some() || c.get("radius_top").is_some() => {
            (crate::mesh::cylinder(sides.unwrap_or(32), num(c, &["radius_top"]).unwrap_or(0.0).max(0.0)), sides.map_or(true, |s| s > 12))
        }
        "sphere" | "uv sphere" if sides.is_some() => {
            let s = sides.unwrap();
            (crate::mesh::uv_sphere(s, (s / 2).max(3)), true)
        }
        _ => return None,
    })
}

fn add_box(m: &mut MeshData, lo: Vec3, hi: Vec3) {
    let b = m.verts.len() as u32;
    for z in [lo.z, hi.z] {
        m.verts.extend([vec3(lo.x, lo.y, z), vec3(hi.x, lo.y, z), vec3(hi.x, hi.y, z), vec3(lo.x, hi.y, z)]);
    }
    for f in [[0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]] {
        m.faces.push(f.iter().map(|i| b + i).collect());
    }
}

pub fn pyramid(sides: usize) -> MeshData {
    let mut m = MeshData::default();
    if sides == 4 {
        m.verts.extend([vec3(-1., -1., -1.), vec3(1., -1., -1.), vec3(1., 1., -1.), vec3(-1., 1., -1.)]);
    } else {
        for i in 0..sides {
            let a = TAU * i as f32 / sides as f32 + PI / 2.0;
            m.verts.push(vec3(a.cos(), a.sin(), -1.0));
        }
    }
    let n = sides as u32;
    m.verts.push(vec3(0., 0., 1.));
    for i in 0..n {
        m.faces.push(vec![i, (i + 1) % n, n]);
    }
    m.faces.push((0..n).rev().collect());
    m
}

/// A ramp rising toward -X: tall side at x = -1, sloped top, flat bottom.
pub fn wedge() -> MeshData {
    MeshData {
        verts: vec![vec3(-1., -1., -1.), vec3(1., -1., -1.), vec3(1., 1., -1.), vec3(-1., 1., -1.), vec3(-1., -1., 1.), vec3(-1., 1., 1.)],
        faces: vec![vec![0, 3, 2, 1], vec![0, 4, 5, 3], vec![1, 2, 5, 4], vec![0, 1, 4], vec![2, 3, 5]],
        edges: vec![],
    }
}

/// Steps climbing toward +X, filling the 2 m box.
pub fn stairs(steps: usize) -> MeshData {
    let mut m = MeshData::default();
    let d = 2.0 / steps as f32;
    for i in 0..steps {
        let x0 = -1.0 + d * i as f32;
        add_box(&mut m, vec3(x0, -1.0, -1.0), vec3(x0 + d, 1.0, -1.0 + d * (i + 1) as f32));
    }
    m
}

/// A pipe: outer radius 1, inner radius `inner`, height 2.
pub fn tube(n: usize, inner: f32) -> MeshData {
    let mut m = MeshData::default();
    let n32 = n as u32;
    for (r, z) in [(1.0, -1.0), (1.0, 1.0), (inner, -1.0), (inner, 1.0)] {
        for i in 0..n {
            let a = TAU * i as f32 / n as f32;
            m.verts.push(vec3(a.cos() * r, a.sin() * r, z));
        }
    }
    let (ob, ot, ib, it) = (0, n32, 2 * n32, 3 * n32);
    for i in 0..n32 {
        let j = (i + 1) % n32;
        m.faces.push(vec![ob + i, ob + j, ot + j, ot + i]); // outside
        m.faces.push(vec![ib + j, ib + i, it + i, it + j]); // inside
        m.faces.push(vec![ot + i, ot + j, it + j, it + i]); // top
        m.faces.push(vec![ob + j, ob + i, ib + i, ib + j]); // bottom
    }
    m
}

/// A box with rounded edges (a superellipsoid); `roundness` 0..1.
pub fn rounded_cube(roundness: f32) -> MeshData {
    let e = 0.08 + roundness * 0.9;
    let f = |v: f32| v.signum() * v.abs().powf(e);
    let (seg, rings) = (32usize, 16usize);
    let mut m = MeshData::default();
    m.verts.push(vec3(0., 0., -1.));
    for r in 1..rings {
        let th = -PI / 2.0 + PI * r as f32 / rings as f32;
        for s in 0..seg {
            let ph = TAU * s as f32 / seg as f32;
            m.verts.push(vec3(f(th.cos()) * f(ph.cos()), f(th.cos()) * f(ph.sin()), f(th.sin())));
        }
    }
    m.verts.push(vec3(0., 0., 1.));
    let top = m.verts.len() as u32 - 1;
    let seg32 = seg as u32;
    let at = |r: u32, s: u32| 1 + (r - 1) * seg32 + s % seg32;
    for s in 0..seg32 {
        m.faces.push(vec![0, at(1, s + 1), at(1, s)]);
        m.faces.push(vec![top, at(rings as u32 - 1, s), at(rings as u32 - 1, s + 1)]);
    }
    for r in 1..rings as u32 - 1 {
        for s in 0..seg32 {
            m.faces.push(vec![at(r, s), at(r, s + 1), at(r + 1, s + 1), at(r + 1, s)]);
        }
    }
    m
}

/// A doorway arch in the XZ plane, 0.6 m deep: half-ring on top of two legs.
pub fn arch(n: usize, inner: f32) -> MeshData {
    let mut m = MeshData::default();
    let t = 0.3;
    let b = 0u32;
    // Arc points at z >= 0: outer then inner, front (y = -t) then back (y = +t).
    for y in [-t, t] {
        for r in [1.0, inner] {
            for k in 0..=n {
                let a = PI * k as f32 / n as f32;
                m.verts.push(vec3(a.cos() * r, y, a.sin() * r));
            }
        }
    }
    let row = (n + 1) as u32;
    let (fo, fi, bo, bi) = (b, b + row, b + 2 * row, b + 3 * row);
    for k in 0..n as u32 {
        m.faces.push(vec![fo + k, fi + k, fi + k + 1, fo + k + 1]); // front
        m.faces.push(vec![bo + k + 1, bi + k + 1, bi + k, bo + k]); // back
        m.faces.push(vec![fo + k, fo + k + 1, bo + k + 1, bo + k]); // outer curve
        m.faces.push(vec![fi + k + 1, fi + k, bi + k, bi + k + 1]); // underside of the arch
    }
    // Legs down to the ground.
    add_box(&mut m, vec3(inner, -t, -1.0), vec3(1.0, t, 0.0));
    add_box(&mut m, vec3(-1.0, -t, -1.0), vec3(-inner, t, 0.0));
    m
}

/// Half a sphere: flat base at z = 0, top at z = 1.
pub fn dome(n: usize) -> MeshData {
    let rings = (n / 4).max(3);
    let mut m = MeshData::default();
    for r in 0..rings {
        let th = PI / 2.0 * r as f32 / rings as f32;
        for s in 0..n {
            let ph = TAU * s as f32 / n as f32;
            m.verts.push(vec3(th.cos() * ph.cos(), th.cos() * ph.sin(), th.sin()));
        }
    }
    m.verts.push(vec3(0., 0., 1.));
    let top = m.verts.len() as u32 - 1;
    let n32 = n as u32;
    for r in 0..rings as u32 - 1 {
        for s in 0..n32 {
            let j = (s + 1) % n32;
            m.faces.push(vec![r * n32 + s, r * n32 + j, (r + 1) * n32 + j, (r + 1) * n32 + s]);
        }
    }
    let last = (rings as u32 - 1) * n32;
    for s in 0..n32 {
        m.faces.push(vec![last + s, last + (s + 1) % n32, top]);
    }
    m.faces.push((0..n32).rev().collect());
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every face's normal points away from the shape's centre of mass.
    fn outward(m: &MeshData) -> bool {
        let c = m.verts.iter().copied().sum::<Vec3>() / m.verts.len() as f32;
        m.faces.iter().filter(|f| f.len() >= 3).all(|f| {
            let p: Vec<Vec3> = f.iter().map(|&i| m.verts[i as usize]).collect();
            let mut n = Vec3::ZERO;
            for i in 0..p.len() {
                n += p[i].cross(p[(i + 1) % p.len()]);
            }
            let mid = p.iter().copied().sum::<Vec3>() / p.len() as f32;
            n.dot(mid - c) >= -1e-4
        })
    }

    #[test]
    fn shapes_are_valid() {
        for name in ["pyramid", "wedge", "stairs", "tube", "rounded_cube", "arch", "dome", "prism"] {
            let (m, _) = make(name, &Value::Null).unwrap();
            assert!(!m.faces.is_empty(), "{name}");
            assert!(m.faces.iter().flatten().all(|&i| (i as usize) < m.verts.len()), "{name}");
            let (lo, hi) = m.bounds();
            assert!(lo.min_element() >= -1.001 && hi.max_element() <= 1.001, "{name}");
        }
        for name in ["pyramid", "wedge", "rounded_cube", "dome", "prism"] {
            assert!(outward(&make(name, &Value::Null).unwrap().0), "{name} faces point inward");
        }
        assert!(make("teapot", &Value::Null).is_none());
    }
}
