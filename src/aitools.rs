//! Tools that make AI builds look and move better, each one command:
//! - `surface`: ready-made textures (wood, brick, metal, marble, grass...) baked into
//!   the object's texture from its real 3D surface, so patterns line up across faces
//!   and keep their real size whatever the object's scale.
//! - `custom_shape`: smooth custom models from a few numbers: a tube along a path
//!   (pipes, cables, tails, handles, horns), a lathe profile (vases, bottles, wheels,
//!   lamps) and an extruded outline (signs, logos, gears, car side panels).
//! - `animate`: whole animations from a preset (spin, bob, bounce, swing, door, orbit,
//!   path, pop in...), keyed with the right easing, turning about a pivot.

use crate::app::App;
use crate::mcp::{color_of, num, str_arg};
use crate::mesh::{self, MeshData};
use crate::scene::{euler_deg, Interp, Key, Kind, Object};
use macroquad::prelude::*;
use serde_json::{json, Value};
use std::sync::Arc;

// ------------------------------------------------------------------ textures

/// (name, what it looks like, colour 1, colour 2, metres per pattern unit, roughness, metallic)
pub const PATTERNS: &[(&str, &str, u32, u32, f32, f32, f32)] = &[
    ("wood", "wood grain", 0x9a6a3c, 0x6e4626, 0.25, 0.6, 0.0),
    ("planks", "wooden floor / wall boards", 0xa8743f, 0x5a3a1e, 0.18, 0.6, 0.0),
    ("brick", "red brick wall", 0xa4452e, 0xcfc6b6, 0.075, 0.85, 0.0),
    ("stone", "cobblestone / stone wall", 0x8b8a86, 0x4c4b48, 0.25, 0.9, 0.0),
    ("concrete", "concrete / plaster", 0xa9a8a3, 0x8a8984, 0.5, 0.9, 0.0),
    ("metal", "brushed metal", 0xb9bec4, 0x8d939a, 0.3, 0.35, 1.0),
    ("rust", "rusty metal", 0x7d8186, 0x8a4520, 0.4, 0.75, 0.6),
    ("marble", "marble with veins", 0xeeeae4, 0x8d8a86, 0.4, 0.2, 0.0),
    ("tiles", "square floor / bathroom tiles", 0xe8e8e8, 0x9a9a9a, 0.3, 0.3, 0.0),
    ("hex_tiles", "hexagon tiles", 0x5f8fbf, 0xe0e0e0, 0.2, 0.3, 0.0),
    ("grass", "grass", 0x4f8f2f, 0x2f6a1f, 0.3, 0.95, 0.0),
    ("dirt", "dirt / mud", 0x6b4a2e, 0x4a321e, 0.5, 0.95, 0.0),
    ("sand", "sand with ripples", 0xe0c88c, 0xc2a868, 0.3, 0.95, 0.0),
    ("fabric", "woven fabric / cloth", 0x3d5a99, 0x2b4170, 0.01, 0.9, 0.0),
    ("carbon", "carbon fibre", 0x2a2a2e, 0x111114, 0.012, 0.35, 0.3),
    ("camo", "camouflage", 0x55623a, 0x2f3524, 0.8, 0.85, 0.0),
    ("scales", "scales (dragon, fish, snake)", 0x3d8f5a, 0x1f4f30, 0.06, 0.45, 0.0),
    ("roof", "roof tiles / shingles", 0x9b3d2a, 0x5e2216, 0.18, 0.8, 0.0),
    ("leather", "leather", 0x6a3d22, 0x4a2915, 0.04, 0.65, 0.0),
    ("ice", "cracked ice", 0xbfe6ff, 0xffffff, 0.6, 0.1, 0.0),
    ("lava", "lava rock with glowing cracks", 0x2a1a14, 0xff6a10, 0.5, 0.8, 0.0),
    ("checker", "checker board", 0xffffff, 0x111111, 0.5, 0.5, 0.0),
    ("stripes", "stripes", 0xffffff, 0xd62828, 0.25, 0.5, 0.0),
    ("noise", "soft noise (dirty / weathered)", 0x9a9a9a, 0x6a6a6a, 0.5, 0.7, 0.0),
];

pub fn pattern_names() -> String {
    PATTERNS.iter().map(|p| p.0).collect::<Vec<_>>().join(", ")
}

fn find_pattern(s: &str) -> Option<usize> {
    let k = s.trim().to_ascii_lowercase().replace([' ', '-'], "_");
    let k = match k.as_str() {
        "wooden" | "oak" | "timber" | "log" => "wood",
        "floorboards" | "boards" | "plank" | "wood_floor" | "deck" => "planks",
        "bricks" | "brick_wall" => "brick",
        "cobblestone" | "cobble" | "rock" | "stone_wall" | "rocks" => "stone",
        "cement" | "plaster" | "asphalt" => "concrete",
        "steel" | "iron" | "aluminium" | "aluminum" | "brushed_metal" | "chrome" => "metal",
        "rusty" | "rusted" => "rust",
        "granite" => "marble",
        "tile" | "floor_tiles" | "bathroom" => "tiles",
        "hexagon" | "hex" | "hexagons" => "hex_tiles",
        "lawn" | "turf" => "grass",
        "mud" | "soil" | "ground" | "earth" => "dirt",
        "beach" | "desert" => "sand",
        "cloth" | "denim" | "carpet" | "wool" => "fabric",
        "carbon_fiber" | "carbon_fibre" => "carbon",
        "camouflage" | "military" => "camo",
        "dragon" | "snake" | "fish" | "reptile" => "scales",
        "shingles" | "roof_tiles" | "rooftop" => "roof",
        "skin" => "leather",
        "frozen" | "glacier" => "ice",
        "magma" | "volcano" => "lava",
        "checkerboard" | "chess" | "checkered" => "checker",
        "stripe" | "striped" => "stripes",
        "dirty" | "weathered" | "grunge" => "noise",
        o => o,
    };
    PATTERNS.iter().position(|p| p.0 == k)
}

fn hash2(x: i32, y: i32, s: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374761393) ^ (y as u32).wrapping_mul(668265263) ^ s.wrapping_mul(2246822519);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    h ^= h >> 16;
    (h % 100_000) as f32 / 100_000.0
}

fn fbm(x: f32, y: f32, z: f32, oct: u32) -> f32 {
    let (mut a, mut f, mut s) = (0.5, 1.0, 0.0);
    for _ in 0..oct {
        s += a * mesh::noise3(x * f, y * f, z * f);
        a *= 0.5;
        f *= 2.03;
    }
    s
}

/// Distance to the nearest and second-nearest cell point, and the nearest cell's id.
fn voronoi(u: f32, v: f32, seed: u32) -> (f32, f32, f32) {
    let (cx, cy) = (u.floor() as i32, v.floor() as i32);
    let (mut f1, mut f2, mut id) = (9.0f32, 9.0f32, 0.0);
    for dy in -1..=1 {
        for dx in -1..=1 {
            let (x, y) = (cx + dx, cy + dy);
            let px = x as f32 + 0.15 + 0.7 * hash2(x, y, seed);
            let py = y as f32 + 0.15 + 0.7 * hash2(x, y, seed + 7);
            let d = ((px - u).powi(2) + (py - v).powi(2)).sqrt();
            if d < f1 {
                f2 = f1;
                f1 = d;
                id = hash2(x, y, seed + 13);
            } else if d < f2 {
                f2 = d;
            }
        }
    }
    (f1, f2, id)
}

/// Fraction that also works below zero (0..1).
fn fr(x: f32) -> f32 {
    x - x.floor()
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Pattern at surface point: (u, v) in pattern units on the best-facing plane, `p`
/// the 3D point in pattern units. Returns (mix 0 = colour 1 .. 1 = colour 2, light).
fn pattern(k: &str, u: f32, v: f32, p: Vec3, seed: u32) -> (f32, f32) {
    let s = seed as f32 * 0.37;
    match k {
        "wood" => {
            let w = fbm(u * 0.4 + s, v * 3.0, p.z * 0.4, 3);
            let ring = ((u * 0.9 + w * 2.2).abs() * 3.0).fract();
            (smooth(0.55, 0.95, ring) * 0.85, 0.92 + 0.12 * fbm(u * 6.0, v * 0.6 + s, 0.0, 2))
        }
        "planks" => {
            let row = (v / 1.0).floor();
            let off = hash2(row as i32, 0, seed) * 6.0;
            let len = 6.0;
            let col = ((u + off) / len).floor();
            let fu = fr((u + off) / len);
            let fv = fr(v);
            let gap = fv < 0.04 || fv > 0.96 || fu < 0.006 || fu > 0.994;
            if gap {
                return (1.0, 0.45);
            }
            let id = hash2(row as i32, col as i32, seed + 3);
            let grain = fbm(u * 0.5 + id * 9.0, v * 9.0, s, 3);
            ((0.15 + 0.5 * (0.5 + grain)).clamp(0.0, 0.8) * 0.7 + id * 0.2, 0.88 + 0.2 * id)
        }
        "brick" => {
            let row = v.floor();
            let uu = u + if (row as i32).rem_euclid(2) == 0 { 0.0 } else { 1.0 };
            let (fu, fv) = (fr(uu / 2.0), fr(v));
            let mortar = fv < 0.12 || fu < 0.05;
            if mortar {
                return (1.0, 0.9 + 0.1 * fbm(u * 8.0, v * 8.0, s, 2));
            }
            let id = hash2((uu / 2.0).floor() as i32, row as i32, seed);
            (0.0, 0.8 + 0.25 * id + 0.12 * fbm(u * 3.0, v * 3.0, s, 3))
        }
        "stone" => {
            let w = 0.25 * fbm(u * 1.5, v * 1.5, s, 2);
            let (f1, f2, id) = voronoi(u + w, v + w, seed);
            let edge = f2 - f1;
            if edge < 0.09 {
                return (1.0, 0.7);
            }
            (0.0, 0.7 + 0.35 * id + 0.15 * fbm(u * 4.0, v * 4.0, s, 3) - 0.25 * (1.0 - smooth(0.09, 0.3, edge)))
        }
        "concrete" => (0.5 + 0.6 * fbm(u * 4.0, v * 4.0, s, 4), 0.95 + if hash2((u * 60.0) as i32, (v * 60.0) as i32, seed) > 0.985 { -0.25 } else { 0.0 }),
        "metal" => (0.5 + 0.5 * fbm(u * 0.4 + s, v * 30.0, 0.0, 3), 1.0 + 0.05 * fbm(u * 2.0, v * 2.0, s, 2)),
        "rust" => {
            let r = fbm(p.x * 1.3 + s, p.y * 1.3, p.z * 1.3, 5);
            let t = smooth(-0.05, 0.15, r);
            (t, 0.9 + 0.15 * fbm(u * 9.0, v * 9.0, s, 2))
        }
        "marble" => {
            let w = fbm(p.x * 0.8 + s, p.y * 0.8, p.z * 0.8, 5);
            let vein = (((p.x + p.z * 0.6) * 2.0 + w * 6.0).sin()).abs();
            (1.0 - smooth(0.0, 0.12, vein), 1.0)
        }
        "tiles" => {
            let (fu, fv) = (fr(u), fr(v));
            if fu < 0.04 || fv < 0.04 {
                return (1.0, 0.85);
            }
            (0.0, 0.94 + 0.08 * hash2(u.floor() as i32, v.floor() as i32, seed))
        }
        "hex_tiles" => {
            // Hexagons from a sheared grid: distance to the nearest centre.
            let (q, r) = (u * 1.1547, v - u * 0.57735);
            let (fq, fr) = (q.round(), r.round());
            let mut best = (9.0f32, 0.0f32, 0i32, 0i32);
            for dq in -1..=1 {
                for dr in -1..=1 {
                    let (cq, cr) = (fq + dq as f32, fr + dr as f32);
                    let (cx, cy) = (cq * 0.866, cr + cq * 0.5);
                    let d = ((u - cx).powi(2) + (v - cy).powi(2)).sqrt();
                    if d < best.0 {
                        best = (d, 0.0, cq as i32, cr as i32);
                    }
                }
            }
            if best.0 > 0.47 {
                return (1.0, 0.95);
            }
            (0.0, 0.9 + 0.15 * hash2(best.2, best.3, seed))
        }
        "grass" => {
            let blade = fbm(u * 30.0, v * 6.0 + s, 0.0, 2);
            let patch = fbm(u * 1.2, v * 1.2, s, 3);
            ((0.5 + blade + 0.4 * patch).clamp(0.0, 1.0), 0.9 + 0.2 * patch)
        }
        "dirt" => (0.5 + 0.7 * fbm(u * 2.0, v * 2.0, s, 5), 0.9 + if hash2((u * 40.0) as i32, (v * 40.0) as i32, seed) > 0.97 { 0.2 } else { 0.0 }),
        "sand" => {
            let ripple = (v * 6.0 + 1.5 * fbm(u * 0.8, v * 0.8, s, 2)).sin();
            (0.5 + 0.3 * ripple + 0.2 * fbm(u * 20.0, v * 20.0, s, 2), 1.0)
        }
        "fabric" => {
            let (a, b) = ((u * std::f32::consts::PI).sin(), (v * std::f32::consts::PI).sin());
            let warp = (u.floor() as i32 + v.floor() as i32) % 2 == 0;
            let t = if warp { a.abs() } else { b.abs() };
            (0.3 + 0.4 * t + 0.1 * fbm(u * 0.3, v * 0.3, s, 2), 0.85 + 0.2 * t)
        }
        "carbon" => {
            let cell = ((u.floor() as i32 + (v * 0.5).floor() as i32) % 2 + 2) % 2;
            let t = if cell == 0 { (v * std::f32::consts::PI).sin().abs() } else { (u * std::f32::consts::PI).sin().abs() };
            (if cell == 0 { 0.2 } else { 0.8 }, 0.8 + 0.35 * t)
        }
        "camo" => {
            let a = fbm(p.x * 1.2 + s, p.y * 1.2, p.z * 1.2, 4);
            let b = fbm(p.x * 1.2 + 40.0, p.y * 1.2 + s, p.z * 1.2, 4);
            if a > 0.12 {
                (1.0, 1.0)
            } else if b > 0.1 {
                (0.0, 0.7)
            } else {
                (0.0, 1.0)
            }
        }
        "scales" => {
            let row = v.floor();
            let uu = u + if (row as i32).rem_euclid(2) == 0 { 0.0 } else { 0.5 };
            let (fu, fv) = (fr(uu) - 0.5, fr(v));
            let d = (fu * fu + (fv - 0.05).powi(2)).sqrt();
            let rim = smooth(0.38, 0.5, d);
            (rim, 0.75 + 0.35 * fv)
        }
        "roof" => {
            let row = v.floor();
            let uu = u + if (row as i32).rem_euclid(2) == 0 { 0.0 } else { 0.5 };
            let (fu, fv) = (fr(uu), fr(v));
            let curve = 0.12 * (1.0 - (2.0 * fu - 1.0).powi(2));
            if fv < 0.08 + curve * 0.0 || fu < 0.04 {
                return (1.0, 0.55);
            }
            (0.15 * hash2(uu.floor() as i32, row as i32, seed), 0.7 + 0.35 * fv + curve)
        }
        "leather" => {
            let (f1, f2, _) = voronoi(u, v, seed);
            (0.3 + 0.4 * fbm(u * 0.2, v * 0.2, s, 3), 0.85 + 0.15 * smooth(0.0, 0.15, f2 - f1) - 0.05 * f1)
        }
        "ice" => {
            let (f1, f2, id) = voronoi(u * 1.2, v * 1.2, seed);
            let crack = 1.0 - smooth(0.0, 0.035, f2 - f1);
            (crack.max(0.25 * fbm(u * 3.0, v * 3.0, s, 3) + 0.1), 0.95 + 0.1 * id)
        }
        "lava" => {
            let w = 0.3 * fbm(u * 1.3, v * 1.3, s, 3);
            let (f1, f2, _) = voronoi(u + w, v + w, seed);
            let glow = 1.0 - smooth(0.0, 0.16, f2 - f1);
            (glow, 0.8 + 0.3 * fbm(u * 5.0, v * 5.0, s, 2) + 0.6 * glow)
        }
        "checker" => ((((u.floor() as i32 + v.floor() as i32) % 2) + 2) as f32 % 2.0, 1.0),
        "stripes" => (if fr((u + v) * 0.5) < 0.5 { 0.0 } else { 1.0 }, 1.0),
        _ => (0.5 + 0.7 * fbm(p.x + s, p.y, p.z, 5), 1.0),
    }
}

fn lerp_col(a: Color, b: Color, t: f32, light: f32) -> [u8; 4] {
    let t = t.clamp(0.0, 1.0);
    let ch = |x: f32, y: f32| (((x + (y - x) * t) * light).clamp(0.0, 1.0) * 255.0).round() as u8;
    [ch(a.r, b.r), ch(a.g, b.g), ch(a.b, b.b), 255]
}

/// Fills the object's texture with a pattern, texel by texel from its 3D surface.
pub fn bake_pattern(o: &mut Object, k: &str, c1: Color, c2: Color, unit: f32, seed: u32) {
    let sc = o.scale.abs().max(Vec3::splat(1e-4));
    let Some(m) = o.mesh.as_ref() else { return };
    let Some(t) = o.texture.as_mut() else { return };
    let n = t.size as i32;
    let sz = n as f32;
    let px = Arc::make_mut(&mut t.pixels);
    let unit = unit.max(1e-3);
    let mut corner = 0usize;
    for f in &m.faces {
        let fc = f.len();
        if fc < 3 || corner + fc > t.uv.len() {
            corner += fc;
            continue;
        }
        // Real size: scale the face, then pick the plane it faces most.
        let w: Vec<Vec3> = f.iter().map(|&v| m.verts[v as usize] * sc).collect();
        let mut nrm = Vec3::ZERO;
        for k2 in 0..fc {
            nrm += w[k2].cross(w[(k2 + 1) % fc]);
        }
        let a = nrm.abs();
        let plane = if a.z >= a.x && a.z >= a.y { 2 } else if a.x >= a.y { 0 } else { 1 };
        let uv: Vec<Vec2> = (0..fc).map(|k2| vec2(t.uv[corner + k2][0], t.uv[corner + k2][1]) * sz).collect();
        for k2 in 1..fc - 1 {
            let (ua, ub, uc) = (uv[0], uv[k2], uv[k2 + 1]);
            let (pa, pb, pc) = (w[0], w[k2], w[k2 + 1]);
            let det = (ub.x - ua.x) * (uc.y - ua.y) - (uc.x - ua.x) * (ub.y - ua.y);
            if det.abs() < 1e-9 {
                continue;
            }
            let edge = (ub - ua).length().max((uc - ub).length()).max((ua - uc).length()).max(1.0);
            let tol = (2.5 * edge / det.abs()).min(0.5);
            let x0 = ((ua.x.min(ub.x).min(uc.x) - 2.0).floor() as i32).max(0);
            let x1 = ((ua.x.max(ub.x).max(uc.x) + 2.0).ceil() as i32).min(n - 1);
            let y0 = ((ua.y.min(ub.y).min(uc.y) - 2.0).floor() as i32).max(0);
            let y1 = ((ua.y.max(ub.y).max(uc.y) + 2.0).ceil() as i32).min(n - 1);
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let p = vec2(x as f32 + 0.5, y as f32 + 0.5);
                    let w1 = ((p.x - ua.x) * (uc.y - ua.y) - (uc.x - ua.x) * (p.y - ua.y)) / det;
                    let w2 = ((ub.x - ua.x) * (p.y - ua.y) - (p.x - ua.x) * (ub.y - ua.y)) / det;
                    let w0 = 1.0 - w1 - w2;
                    if w0 < -tol || w1 < -tol || w2 < -tol {
                        continue;
                    }
                    let q = (pa * w0 + pb * w1 + pc * w2) / unit;
                    let (u, v) = match plane {
                        0 => (q.y, q.z),
                        1 => (q.x, q.z),
                        _ => (q.x, q.y),
                    };
                    let (mixv, light) = pattern(k, u, v, q, seed);
                    let idx = ((y * n + x) * 4) as usize;
                    px[idx..idx + 4].copy_from_slice(&lerp_col(c1, c2, mixv, light));
                }
            }
        }
        corner += fc;
    }
    o.tex_rev = crate::scene::next_id();
}

// ------------------------------------------------------------------ custom shapes

fn pts2(v: Option<&Value>) -> Result<Vec<(f32, f32)>, String> {
    let a = v.and_then(|v| v.as_array()).ok_or("needs a list of [a, b] points")?;
    a.iter()
        .map(|p| {
            let q = p.as_array().ok_or("each point is [a, b]")?;
            Ok((q.first().and_then(num).ok_or("number expected")?, q.get(1).and_then(num).ok_or("number expected")?))
        })
        .collect()
}

fn pts3(v: Option<&Value>) -> Result<Vec<Vec3>, String> {
    let a = v.and_then(|v| v.as_array()).ok_or("needs points: a list of [x, y, z]")?;
    a.iter()
        .map(|p| {
            let q = p.as_array().ok_or("each point is [x, y, z]")?;
            let g = |i: usize| q.get(i).and_then(num).ok_or("number expected");
            Ok(vec3(g(0)?, g(1)?, g(2)?))
        })
        .collect()
}

/// Catmull-Rom: `per` points per segment through every given point.
fn smooth_path(p: &[Vec3], per: usize) -> Vec<Vec3> {
    if p.len() < 3 || per < 2 {
        return p.to_vec();
    }
    let mut out = Vec::new();
    for i in 0..p.len() - 1 {
        let p0 = p[i.saturating_sub(1)];
        let (p1, p2) = (p[i], p[i + 1]);
        let p3 = p[(i + 2).min(p.len() - 1)];
        for s in 0..per {
            let t = s as f32 / per as f32;
            let (t2, t3) = (t * t, t * t * t);
            out.push(0.5 * (2.0 * p1 + (p2 - p0) * t + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2 + (3.0 * p1 - p0 - 3.0 * p2 + p3) * t3));
        }
    }
    out.push(*p.last().unwrap());
    out
}

/// A round tube along a path, `radius(t)` for t in 0..1 along it, capped ends.
pub fn sweep(path: &[Vec3], radius: &dyn Fn(f32) -> f32, sides: usize) -> MeshData {
    let mut m = MeshData::default();
    let n = path.len();
    let mut tan: Vec<Vec3> = (0..n).map(|i| (path[(i + 1).min(n - 1)] - path[i.saturating_sub(1)]).normalize_or_zero()).collect();
    for t in tan.iter_mut() {
        if *t == Vec3::ZERO {
            *t = Vec3::Z;
        }
    }
    // Parallel-transport frames: no twisting along the tube.
    let mut nrm = if tan[0].cross(Vec3::Z).length() > 0.1 { tan[0].cross(Vec3::Z).normalize() } else { tan[0].cross(Vec3::X).normalize() };
    let mut len = vec![0.0f32; n];
    for i in 1..n {
        len[i] = len[i - 1] + (path[i] - path[i - 1]).length();
    }
    let total = len[n - 1].max(1e-6);
    for i in 0..n {
        if i > 0 {
            let axis = tan[i - 1].cross(tan[i]);
            if axis.length() > 1e-6 {
                let ang = tan[i - 1].dot(tan[i]).clamp(-1.0, 1.0).acos();
                nrm = Quat::from_axis_angle(axis.normalize(), ang) * nrm;
            }
        }
        let bin = tan[i].cross(nrm).normalize_or_zero();
        let r = radius(len[i] / total).max(0.0);
        for s in 0..sides {
            let a = std::f32::consts::TAU * s as f32 / sides as f32;
            m.verts.push(path[i] + (nrm * a.cos() + bin * a.sin()) * r);
        }
    }
    let s32 = sides as u32;
    for i in 0..n as u32 - 1 {
        for s in 0..s32 {
            let j = (s + 1) % s32;
            m.faces.push(vec![i * s32 + s, i * s32 + j, (i + 1) * s32 + j, (i + 1) * s32 + s]);
        }
    }
    if radius(0.0) > 1e-4 {
        m.faces.push((0..s32).rev().collect());
    }
    let last = (n as u32 - 1) * s32;
    if radius(1.0) > 1e-4 {
        m.faces.push((last..last + s32).collect());
    }
    m
}

pub const SHAPES: &str = "sweep (tube along points: pipes, cables, tails, horns, handles, curved bodies), lathe (profile [[radius, height], ...] turned around: vases, bottles, wheels, lamps, pillars, rockets), extrude (outline [[x, z], ...] seen from the front, made thick: signs, logos, gears, car side panels, letters)";

// ------------------------------------------------------------------ animation

pub const ANIMS: &str = "spin, bob (float up and down), bounce, pulse, shake, swing (pendulum, from the top), door (open about a hinge side), slide (move by offset), drop_in, pop_in (grow from 0), pop_out, orbit (around pivot/center), path (follow points), wobble (jelly squash), flip, hover (drone: bob + sway), look_around (turn left and right)";

fn axis_of(c: &Value, def: usize) -> usize {
    match str_arg(c, "axis").map(|s| s.to_ascii_lowercase()) {
        Some(a) if a.starts_with('x') => 0,
        Some(a) if a.starts_with('y') => 1,
        Some(a) if a.starts_with('z') => 2,
        _ => def,
    }
}

fn unit(a: usize) -> Vec3 {
    [Vec3::X, Vec3::Y, Vec3::Z][a.min(2)]
}

impl App {
    /// `surface`: a ready-made texture (and matching material) on an object.
    pub fn mcp_surface(&mut self, c: &Value, undo: bool) -> Result<Value, String> {
        let names: Vec<usize> = match c.get("names").and_then(|v| v.as_array()) {
            Some(a) => a.iter().filter_map(|v| v.as_str()).map(|n| self.scene.find(n).ok_or_else(|| format!("no object named \"{n}\""))).collect::<Result<_, _>>()?,
            None => vec![self.target(c)?],
        };
        let pname = str_arg(c, "pattern").or_else(|| str_arg(c, "texture")).or_else(|| str_arg(c, "material")).ok_or_else(|| format!("surface needs pattern: {}", pattern_names()))?;
        let pi = find_pattern(pname).ok_or_else(|| format!("unknown pattern \"{pname}\": use {}", pattern_names()))?;
        let (k, _, d1, d2, du, rough, metal) = PATTERNS[pi];
        let c1 = match c.get("color") {
            Some(v) => color_of(v)?,
            None => hexc(d1),
        };
        let c2 = match c.get("color2") {
            Some(v) => color_of(v)?,
            None => hexc(d2),
        };
        let unit_m = c.get("scale").and_then(num).map(|s| s * du).unwrap_or(du);
        let seed = c.get("seed").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
        if let Some(sz) = c.get("resolution").and_then(|v| v.as_u64()) {
            self.brushes.tex_size = (sz as u32).clamp(128, 2048);
        } else if self.brushes.tex_size < 1024 {
            self.brushes.tex_size = 1024;
        }
        self.undo_point(undo);
        let mut done = Vec::new();
        for &i in &names {
            if self.scene.objects[i].mesh.is_none() {
                return Err(format!("\"{}\" has no surface (not a mesh)", self.scene.objects[i].name));
            }
            self.scene.objects[i].color = c1;
            self.ensure_texture(i, true)?;
            let o = &mut self.scene.objects[i];
            bake_pattern(o, k, c1, c2, unit_m, seed);
            o.roughness = c.get("roughness").and_then(num).unwrap_or(rough);
            o.metallic = c.get("metallic").and_then(num).unwrap_or(metal);
            if k == "lava" {
                o.emission = o.emission.max(0.4);
            }
            done.push(o.name.clone());
        }
        Ok(json!({"textured": done, "pattern": k, "tile_size_m": unit_m}))
    }

    /// `custom_shape`: sweep / lathe / extrude.
    pub fn mcp_custom_shape(&mut self, c: &Value, undo: bool) -> Result<Value, String> {
        let t = str_arg(c, "type").or_else(|| str_arg(c, "shape")).unwrap_or("sweep").to_ascii_lowercase();
        let sides = c.get("sides").and_then(num).map(|v| (v.round() as usize).clamp(3, 96));
        let (mut m, label) = match t.as_str() {
            "sweep" | "tube" | "pipe" | "curve" | "path" | "cable" | "tail" => {
                let p = pts3(c.get("points").or(c.get("path")))?;
                if p.len() < 2 {
                    return Err("sweep needs at least 2 points".into());
                }
                let path = if c.get("smooth").and_then(|v| v.as_bool()) != Some(false) { smooth_path(&p, if p.len() > 60 { 1 } else { 6 }) } else { p };
                let radii: Vec<f32> = match c.get("radius") {
                    Some(Value::Array(a)) => a.iter().filter_map(num).collect(),
                    Some(v) => vec![num(v).unwrap_or(0.1)],
                    None => {
                        let r0 = c.get("radius_start").and_then(num).unwrap_or(0.1);
                        vec![r0, c.get("radius_end").and_then(num).unwrap_or(r0)]
                    }
                };
                let radii = if radii.is_empty() { vec![0.1] } else { radii };
                let rf = move |t: f32| {
                    if radii.len() == 1 {
                        return radii[0];
                    }
                    let x = t.clamp(0.0, 1.0) * (radii.len() - 1) as f32;
                    let i = (x.floor() as usize).min(radii.len() - 2);
                    radii[i] + (radii[i + 1] - radii[i]) * (x - i as f32)
                };
                (sweep(&path, &rf, sides.unwrap_or(16)), "Tube")
            }
            "lathe" | "revolve" | "spin" | "turned" => {
                let p = pts2(c.get("profile").or(c.get("points")))?;
                if p.len() < 2 {
                    return Err("lathe needs a profile of at least 2 [radius, height] points".into());
                }
                let p: Vec<(f32, f32)> = p.into_iter().map(|(r, h)| (r.max(0.0), h)).collect();
                (crate::meshgen::lathe(&p, sides.unwrap_or(32)), "Lathe")
            }
            "extrude" | "outline" | "profile_extrude" | "flat" => {
                let p = pts2(c.get("outline").or(c.get("points")))?;
                if p.len() < 3 {
                    return Err("extrude needs an outline of at least 3 [x, z] points".into());
                }
                (crate::meshgen::extrude_outline(&p, c.get("depth").and_then(num).unwrap_or(0.2).max(0.001)), "Shape")
            }
            o => return Err(format!("custom_shape type \"{o}\": use {SHAPES}")),
        };
        // The points are where the shape goes: centre the mesh and put the object there.
        let (lo, hi) = m.bounds();
        let centre = if t == "lathe" || t == "revolve" || t == "spin" || t == "turned" { Vec3::ZERO } else { (lo + hi) * 0.5 };
        for v in &mut m.verts {
            *v -= centre;
        }
        self.undo_point(undo);
        let mut o = Object::new(self.scene.unique_name(str_arg(c, "name").unwrap_or(label)), Kind::Mesh);
        o.mesh = Some(m);
        o.smooth = c.get("smooth_shading").and_then(|v| v.as_bool()).unwrap_or(t != "extrude" && t != "outline" && t != "flat");
        o.pos = centre;
        self.scene.objects.push(o);
        let i = self.scene.objects.len() - 1;
        let mut c2 = c.clone();
        if let Some(mm) = c2.as_object_mut() {
            for k in ["name", "points", "path", "profile", "outline", "radius", "type", "shape", "depth", "sides", "smooth"] {
                mm.remove(k);
            }
        }
        if let Err(e) = self.apply_props(i, &c2) {
            self.scene.objects.pop();
            return Err(e);
        }
        self.select_only(i);
        let o = &self.scene.objects[i];
        let me = o.mesh.as_ref().unwrap();
        Ok(json!({"created": o.name, "location": [o.pos.x, o.pos.y, o.pos.z], "faces": me.faces.len()}))
    }

    /// `animate`: a whole animation from a preset.
    pub fn mcp_animate(&mut self, c: &Value, undo: bool) -> Result<Value, String> {
        let idx: Vec<usize> = match c.get("names").and_then(|v| v.as_array()) {
            Some(a) => a.iter().filter_map(|v| v.as_str()).map(|n| self.scene.find(n).ok_or_else(|| format!("no object named \"{n}\""))).collect::<Result<_, _>>()?,
            None => vec![self.target(c)?],
        };
        let preset = str_arg(c, "preset").or_else(|| str_arg(c, "animation")).or_else(|| str_arg(c, "type")).ok_or_else(|| format!("animate needs preset: {ANIMS}"))?.to_ascii_lowercase().replace([' ', '-'], "_");
        let start = c.get("start").or(c.get("frame")).and_then(|v| v.as_i64()).map(|v| v as i32).unwrap_or(self.frame_start.max(1));
        let secs = c.get("seconds").and_then(num);
        let dur = c.get("duration").or(c.get("frames")).and_then(|v| v.as_i64()).map(|v| v as i32).or(secs.map(|s| (s * self.fps).round() as i32)).unwrap_or(48).clamp(2, 100_000);
        let repeat = c.get("repeat").or(c.get("loops")).and_then(|v| v.as_u64()).unwrap_or(1).clamp(1, 200) as i32;
        let amount = c.get("amount").and_then(num);
        let stagger = c.get("stagger").and_then(num).unwrap_or(0.0);
        self.undo_point(undo);
        let mut out = Vec::new();
        for (n, &i) in idx.iter().enumerate() {
            let st = start + (stagger * self.fps * n as f32).round() as i32;
            let keys = self.anim_keys(i, &preset, c, st, dur, repeat, amount)?;
            let o = &mut self.scene.objects[i];
            let (lo_f, hi_f) = (keys.first().map_or(st, |k| k.frame), keys.last().map_or(st, |k| k.frame));
            if c.get("clear").and_then(|v| v.as_bool()) == Some(true) {
                o.keys.clear();
            } else {
                o.keys.retain(|k| k.frame < lo_f || k.frame > hi_f);
            }
            let pose = o.armature.as_ref().map(|a| a.pose.clone()).unwrap_or_default();
            for mut k in keys {
                k.pose = pose.clone();
                match o.keys.binary_search_by_key(&k.frame, |x| x.frame) {
                    Ok(j) => o.keys[j] = k,
                    Err(j) => o.keys.insert(j, k),
                }
            }
            out.push(json!({"object": o.name, "frames": [lo_f, hi_f]}));
            if self.frame_end < hi_f {
                self.frame_end = hi_f;
            }
        }
        self.evaluate_all();
        Ok(json!({"animated": out, "preset": preset, "fps": self.fps, "tip": "Play it with timeline play true; add more presets one after another by giving start."}))
    }

    #[allow(clippy::too_many_arguments)]
    fn anim_keys(&self, i: usize, preset: &str, c: &Value, start: i32, dur: i32, repeat: i32, amount: Option<f32>) -> Result<Vec<Key>, String> {
        let o = &self.scene.objects[i];
        // Keys live in the object's own space (its parent's, if it has one).
        let [p0, r0, s0] = match (&o.parent, o.local) {
            (Some(_), Some(l)) => l,
            _ => o.trs(),
        };
        let q0 = Quat::from_euler(EulerRot::ZYX, r0.z.to_radians(), r0.y.to_radians(), r0.x.to_radians());
        // Size and side points of the object (for pivots and sensible amounts).
        let (blo, bhi) = o.mesh.as_ref().filter(|m| !m.verts.is_empty()).map(|m| m.bounds()).unwrap_or((Vec3::splat(-1.0), Vec3::ONE));
        let (blo, bhi) = (blo * s0, bhi * s0);
        let size = (bhi - blo).abs();
        let height = size.z.max(0.01);
        let side = |s: &str| -> Option<Vec3> {
            let mid = (blo + bhi) * 0.5;
            let l = match s {
                "bottom" | "base" | "floor" => vec3(mid.x, mid.y, blo.z),
                "top" | "ceiling" => vec3(mid.x, mid.y, bhi.z),
                "left" => vec3(blo.x, mid.y, mid.z),
                "right" => vec3(bhi.x, mid.y, mid.z),
                "front" => vec3(mid.x, blo.y, mid.z),
                "back" => vec3(mid.x, bhi.y, mid.z),
                "center" | "centre" | "middle" => mid,
                _ => return None,
            };
            Some(p0 + q0 * l)
        };
        let pivot = match c.get("pivot") {
            Some(Value::String(s)) => Some(side(&s.to_ascii_lowercase()).ok_or_else(|| format!("pivot \"{s}\": bottom, top, left, right, front, back, center or [x, y, z]"))?),
            Some(v @ Value::Array(_)) => Some(pts3(Some(&json!([v.clone()])))?[0]),
            _ => None,
        };
        let interp_of = |n: &str, d: Interp| str_arg(c, "ease").or_else(|| str_arg(c, "interpolation")).and_then(Interp::from_name).unwrap_or_else(|| Interp::from_name(n).unwrap_or(d));
        let key = |f: i32, p: Vec3, r: Vec3, s: Vec3, ip: Interp| Key { frame: f, pos: p, rot: r, scale: s, interp: ip, pose: Vec::new() };
        // A turn of `deg` about world axis `ax` through `piv` (or the object's centre).
        let turned = |deg: f32, ax: Vec3, piv: Option<Vec3>| -> (Vec3, Vec3) {
            let q = Quat::from_axis_angle(ax, deg.to_radians());
            let p = match piv {
                Some(pv) => pv + q * (p0 - pv),
                None => p0,
            };
            (p, euler_deg(q * q0))
        };
        let mut k = Vec::new();
        let seg = dur;
        match preset {
            "spin" | "rotate" | "turn" | "turntable" => {
                let ax = unit(axis_of(c, 2));
                let turns = c.get("turns").and_then(num).unwrap_or(1.0) * if c.get("reverse").and_then(|v| v.as_bool()) == Some(true) { -1.0 } else { 1.0 };
                // Keys every quarter turn so the rotation never takes a shortcut.
                let steps = ((turns.abs() * repeat as f32 * 4.0).ceil() as i32).max(1);
                let total = seg * repeat;
                let ease = interp_of("linear", Interp::Linear);
                for s in 0..=steps {
                    let deg = 360.0 * turns * repeat as f32 * s as f32 / steps as f32;
                    let rot = if pivot.is_none() && r0 == Vec3::ZERO {
                        // Plain spin: keep clean numbers on the axis.
                        let mut r = Vec3::ZERO;
                        r[axis_of(c, 2)] = deg;
                        (p0, r)
                    } else {
                        turned(deg, ax, pivot)
                    };
                    k.push(key(start + total * s / steps, rot.0, rot.1, s0, ease));
                }
            }
            "bob" | "float" | "hover_up_down" => {
                let a = amount.unwrap_or(height * 0.15).max(0.001);
                let up = unit(axis_of(c, 2)) * a;
                for r in 0..repeat {
                    let f = start + r * seg;
                    k.push(key(f, p0, r0, s0, Interp::Bezier));
                    k.push(key(f + seg / 2, p0 + up, r0, s0, Interp::Bezier));
                }
                k.push(key(start + repeat * seg, p0, r0, s0, Interp::Bezier));
            }
            "bounce" | "jump" | "hop" => {
                let a = amount.unwrap_or(height * 0.8).max(0.001);
                for r in 0..repeat {
                    let f = start + r * seg;
                    let squash = vec3(s0.x * 1.15, s0.y * 1.15, s0.z * 0.8);
                    k.push(key(f, p0, r0, squash, Interp::EaseOut));
                    k.push(key(f + seg / 10, p0, r0, s0, Interp::EaseOut));
                    k.push(key(f + seg / 2, p0 + Vec3::Z * a, r0, vec3(s0.x * 0.95, s0.y * 0.95, s0.z * 1.08), Interp::EaseIn));
                }
                k.push(key(start + repeat * seg, p0, r0, vec3(s0.x * 1.15, s0.y * 1.15, s0.z * 0.8), Interp::EaseOut));
                k.push(key(start + repeat * seg + (seg / 10).max(1), p0, r0, s0, Interp::Bezier));
            }
            "pulse" | "heartbeat" | "breathe" => {
                let a = amount.unwrap_or(0.12);
                for r in 0..repeat {
                    let f = start + r * seg;
                    k.push(key(f, p0, r0, s0, Interp::Bezier));
                    k.push(key(f + seg / 2, p0, r0, s0 * (1.0 + a), Interp::Bezier));
                }
                k.push(key(start + repeat * seg, p0, r0, s0, Interp::Bezier));
            }
            "shake" | "rumble" | "earthquake" => {
                let a = amount.unwrap_or(size.max_element() * 0.04).max(0.001);
                let steps = (seg * repeat / 2).max(4);
                for s in 0..=steps {
                    let f = start + s * 2;
                    let fade = 1.0 - s as f32 / steps as f32;
                    let off = if s == steps { Vec3::ZERO } else { vec3(hash2(s, 1, i as u32) - 0.5, hash2(s, 2, i as u32) - 0.5, (hash2(s, 3, i as u32) - 0.5) * 0.5) * 2.0 * a * fade.max(0.3) };
                    k.push(key(f, p0 + off, r0, s0, Interp::Linear));
                }
            }
            "swing" | "pendulum" | "sway" | "wave" => {
                let a = amount.unwrap_or(25.0);
                let ax = unit(axis_of(c, 0));
                let piv = pivot.or_else(|| side("top"));
                for r in 0..repeat {
                    let f = start + r * seg;
                    let (pa, ra) = turned(a, ax, piv);
                    let (pb, rb) = turned(-a, ax, piv);
                    if r == 0 {
                        k.push(key(f, p0, r0, s0, Interp::Bezier));
                    }
                    k.push(key(f + seg / 4, pa, ra, s0, Interp::Bezier));
                    k.push(key(f + 3 * seg / 4, pb, rb, s0, Interp::Bezier));
                }
                k.push(key(start + repeat * seg, p0, r0, s0, Interp::Bezier));
            }
            "door" | "open" | "door_open" | "hinge" | "close" | "door_close" => {
                let a = amount.unwrap_or(90.0) * if c.get("reverse").and_then(|v| v.as_bool()) == Some(true) { -1.0 } else { 1.0 };
                let ax = unit(axis_of(c, 2));
                let piv = pivot.or_else(|| side("left"));
                let (po, ro) = turned(a, ax, piv);
                let closing = preset.contains("close");
                let (pa, ra, pb, rb) = if closing { (po, ro, p0, r0) } else { (p0, r0, po, ro) };
                k.push(key(start, pa, ra, s0, interp_of("ease_out", Interp::EaseOut)));
                k.push(key(start + seg, pb, rb, s0, Interp::Bezier));
                if c.get("and_back").and_then(|v| v.as_bool()) == Some(true) || repeat > 1 {
                    let hold = (seg / 2).max(1);
                    k.push(key(start + seg + hold, pb, rb, s0, interp_of("ease_out", Interp::EaseOut)));
                    k.push(key(start + 2 * seg + hold, pa, ra, s0, Interp::Bezier));
                }
            }
            "slide" | "move" | "move_to" => {
                let to = match (c.get("to"), c.get("offset")) {
                    (Some(t), _) => pts3(Some(&json!([t.clone()])))?[0],
                    (None, Some(o)) => p0 + pts3(Some(&json!([o.clone()])))?[0],
                    _ => return Err("slide needs offset [x, y, z] or to [x, y, z]".into()),
                };
                k.push(key(start, p0, r0, s0, interp_of("bezier", Interp::Bezier)));
                k.push(key(start + seg, to, r0, s0, Interp::Bezier));
                // and_back / repeat: go back and forth.
                let legs = if c.get("and_back").and_then(|v| v.as_bool()) == Some(true) { repeat.max(1) * 2 } else { repeat };
                for r in 1..legs {
                    let b = if r % 2 == 1 { p0 } else { to };
                    k.push(key(start + seg * (r + 1), b, r0, s0, Interp::Bezier));
                }
            }
            "drop_in" | "fall_in" | "fly_in" => {
                let a = amount.unwrap_or(height * 3.0 + 2.0);
                k.push(key(start, p0 + Vec3::Z * a, r0, s0, interp_of("bounce", Interp::Bounce)));
                k.push(key(start + seg, p0, r0, s0, Interp::Bezier));
            }
            "pop_in" | "grow" | "appear" | "spawn" => {
                k.push(key(start, p0, r0, s0 * 0.001, interp_of("back", Interp::Back)));
                k.push(key(start + seg.min(24).max(2), p0, r0, s0, Interp::Bezier));
            }
            "pop_out" | "shrink" | "disappear" | "despawn" => {
                k.push(key(start, p0, r0, s0, interp_of("ease_in", Interp::EaseIn)));
                k.push(key(start + seg.min(24).max(2), p0, r0, s0 * 0.001, Interp::Constant));
            }
            "orbit" | "circle" | "around" => {
                let centre = pivot.or_else(|| c.get("center").and_then(|v| pts3(Some(&json!([v.clone()]))).ok()).map(|v| v[0])).unwrap_or(Vec3::new(0.0, 0.0, p0.z));
                let ax = unit(axis_of(c, 2));
                let face = c.get("face_direction").and_then(|v| v.as_bool()).unwrap_or(false);
                let steps = 16 * repeat;
                for s in 0..=steps {
                    let deg = 360.0 * s as f32 / 16.0;
                    let q = Quat::from_axis_angle(ax, deg.to_radians());
                    let p = centre + q * (p0 - centre);
                    let r = if face { euler_deg(q * q0) } else { r0 };
                    k.push(key(start + seg * s / 16, p, r, s0, Interp::Linear));
                }
            }
            "path" | "follow" | "follow_path" | "fly" | "drive" => {
                let pts = pts3(c.get("points").or(c.get("path")))?;
                if pts.is_empty() {
                    return Err("path needs points [[x, y, z], ...]".into());
                }
                let mut all = vec![p0];
                all.extend(pts);
                let all = smooth_path(&all, 3);
                let mut len = vec![0.0f32; all.len()];
                for j in 1..all.len() {
                    len[j] = len[j - 1] + (all[j] - all[j - 1]).length();
                }
                let total = len.last().copied().unwrap_or(0.0).max(1e-6);
                let face = c.get("face_direction").and_then(|v| v.as_bool()).unwrap_or(true);
                let fwd = str_arg(c, "forward").map(|s| s.to_ascii_lowercase()).unwrap_or_else(|| "-y".into());
                let base_yaw = match fwd.as_str() { "x" | "+x" => 0.0, "-x" => 180.0, "y" | "+y" => 90.0, _ => -90.0 };
                let mut last_yaw = r0.z;
                for j in 0..all.len() {
                    let f = start + ((seg * repeat) as f32 * len[j] / total).round() as i32;
                    let mut r = r0;
                    if face {
                        let d = all[(j + 1).min(all.len() - 1)] - all[j.saturating_sub(1)];
                        if d.truncate().length() > 1e-4 {
                            let mut yaw = d.y.atan2(d.x).to_degrees() - base_yaw;
                            while yaw - last_yaw > 180.0 {
                                yaw -= 360.0;
                            }
                            while yaw - last_yaw < -180.0 {
                                yaw += 360.0;
                            }
                            last_yaw = yaw;
                            r.z = yaw;
                        } else {
                            r.z = last_yaw;
                        }
                    }
                    if k.last().map_or(true, |x: &Key| x.frame < f) {
                        k.push(key(f, all[j], r, s0, Interp::Linear));
                    }
                }
            }
            "wobble" | "jelly" | "squash" => {
                let a = amount.unwrap_or(0.2);
                let steps = 6;
                for r in 0..repeat {
                    for s in 0..steps {
                        let f = start + r * seg + seg * s / steps;
                        let damp = (1.0 - s as f32 / steps as f32) * a;
                        let sq = if s % 2 == 0 { 1.0 + damp } else { 1.0 - damp };
                        k.push(key(f, p0, r0, vec3(s0.x / sq.sqrt(), s0.y / sq.sqrt(), s0.z * sq), Interp::Bezier));
                    }
                }
                k.push(key(start + repeat * seg, p0, r0, s0, Interp::Bezier));
            }
            "flip" | "backflip" | "somersault" => {
                let ax = unit(axis_of(c, 0));
                let a = amount.unwrap_or(height * 1.2);
                for r in 0..repeat {
                    let f = start + r * seg;
                    k.push(key(f, p0, r0, s0, Interp::EaseOut));
                    let (_, rq) = turned(180.0, ax, None);
                    k.push(key(f + seg / 2, p0 + Vec3::Z * a, rq, s0, Interp::EaseIn));
                    let (_, rf) = turned(359.0, ax, None);
                    k.push(key(f + seg - 1, p0, rf, s0, Interp::Constant));
                }
                k.push(key(start + repeat * seg, p0, r0, s0, Interp::Bezier));
            }
            "hover" | "drone" | "idle_float" => {
                let a = amount.unwrap_or(height * 0.1).max(0.001);
                for r in 0..repeat {
                    let f = start + r * seg;
                    let (_, ra) = turned(3.0, Vec3::X, None);
                    let (_, rb) = turned(-3.0, Vec3::Y, None);
                    k.push(key(f, p0, r0, s0, Interp::Bezier));
                    k.push(key(f + seg / 4, p0 + Vec3::Z * a, ra, s0, Interp::Bezier));
                    k.push(key(f + seg / 2, p0, r0, s0, Interp::Bezier));
                    k.push(key(f + 3 * seg / 4, p0 + Vec3::Z * a * 0.6, rb, s0, Interp::Bezier));
                }
                k.push(key(start + repeat * seg, p0, r0, s0, Interp::Bezier));
            }
            "look_around" | "scan" | "turn_head" => {
                let a = amount.unwrap_or(45.0);
                for r in 0..repeat {
                    let f = start + r * seg;
                    let (_, ra) = turned(a, Vec3::Z, None);
                    let (_, rb) = turned(-a, Vec3::Z, None);
                    k.push(key(f, p0, r0, s0, Interp::Bezier));
                    k.push(key(f + seg / 4, p0, ra, s0, Interp::Bezier));
                    k.push(key(f + seg / 2, p0, ra, s0, Interp::Bezier));
                    k.push(key(f + 3 * seg / 4, p0, rb, s0, Interp::Bezier));
                }
                k.push(key(start + repeat * seg, p0, r0, s0, Interp::Bezier));
            }
            o => return Err(format!("animate preset \"{o}\": use {ANIMS}")),
        }
        k.sort_by_key(|x| x.frame);
        k.dedup_by_key(|x| x.frame);
        Ok(k)
    }
}

fn hexc(v: u32) -> Color {
    Color::from_rgba((v >> 16) as u8, (v >> 8) as u8, v as u8, 255)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pattern_gives_colours() {
        for p in PATTERNS {
            let mut lo: f32 = 9.0;
            let mut hi: f32 = -9.0;
            for i in 0..400 {
                let (u, v) = (i as f32 * 0.137, i as f32 * 0.071);
                let (t, l) = pattern(p.0, u, v, vec3(u, v, 0.3), 1);
                assert!(t.is_finite() && l.is_finite(), "{}", p.0);
                lo = lo.min(t * l);
                hi = hi.max(t * l);
            }
            assert!(hi - lo > 0.02, "{} is flat", p.0);
        }
        assert_eq!(find_pattern("Bricks").map(|i| PATTERNS[i].0), Some("brick"));
    }

    #[test]
    fn sweep_makes_a_closed_tube() {
        let path = smooth_path(&[Vec3::ZERO, vec3(1.0, 0.0, 1.0), vec3(2.0, 0.0, 0.0)], 6);
        let m = sweep(&path, &|t| 0.1 + 0.1 * t, 12);
        assert_eq!(m.verts.len(), path.len() * 12);
        assert_eq!(m.faces.len(), (path.len() - 1) * 12 + 2);
        // Rings stay round: every ring vertex is radius away from its path point.
        for (i, p) in path.iter().enumerate() {
            let r = 0.1 + 0.1 * (i as f32 / (path.len() - 1) as f32);
            for s in 0..12 {
                let d = (m.verts[i * 12 + s] - *p).length();
                assert!((d - r).abs() < 0.03, "ring {i}: {d} vs {r}");
            }
        }
    }
}
