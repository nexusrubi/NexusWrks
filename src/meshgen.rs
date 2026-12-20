//! Mesh generator: single-mesh models (rocks, crystals, trees, swords, terrain...)
//! with their colours baked into a texture, so each is one Roblox MeshPart.
//! Also turns pictures into meshes (logo extrude, heightmap) and joins any parts
//! into one mesh, and exports Roblox-ready OBJ + MTL + PNG under the triangle limit.

use crate::app::App;
use crate::mesh::{self, MeshData};
use crate::scene::{Kind, Object, PaintTexture};
use glam::{Mat4, Quat, Vec3};
use macroquad::color::Color;
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

/// Generator names, for menus, the AI guide and errors.
pub const KINDS: &[(&str, &str)] = &[
    ("rock", "Rock / boulder"),
    ("crystal", "Crystal cluster"),
    ("tree", "Round tree"),
    ("pine", "Pine tree"),
    ("bush", "Bush"),
    ("mushroom", "Mushroom"),
    ("sword", "Sword"),
    ("axe", "Axe"),
    ("terrain", "Terrain chunk"),
    ("island", "Island"),
    ("cloud", "Cloud"),
    ("gem", "Gem"),
    ("vase", "Vase"),
    ("barrel", "Barrel"),
    ("coin", "Coin"),
    ("heart", "Heart"),
    ("star", "Star"),
];

/// Roblox's limit for one imported mesh.
pub const ROBLOX_MAX_TRIS: usize = 20_000;

pub fn kind_of(s: &str) -> Option<&'static str> {
    let k = s.trim().to_ascii_lowercase().replace([' ', '-'], "_");
    let k = k.trim_start_matches("mesh_").trim_end_matches("_mesh");
    let alias = match k {
        "boulder" | "stone" | "asteroid" => "rock",
        "crystals" | "crystal_cluster" | "ore" => "crystal",
        "oak" | "round_tree" | "tree_round" => "tree",
        "pine_tree" | "fir" | "spruce" | "christmas_tree" => "pine",
        "shrub" => "bush",
        "blade" | "katana" => "sword",
        "hill" | "hills" | "mountain" | "mountains" | "landscape" | "ground" => "terrain",
        "diamond" | "jewel" | "ruby" | "emerald" => "gem",
        "pot" => "vase",
        "keg" => "barrel",
        other => other,
    };
    KINDS.iter().find(|(n, _)| *n == alias).map(|(n, _)| *n)
}

pub fn names() -> String {
    KINDS.iter().map(|(n, _)| *n).collect::<Vec<_>>().join(", ")
}

/// Options shared by every generator.
#[derive(Clone, Debug)]
pub struct Opts {
    pub seed: u32,
    /// 1 (blocky, few triangles) .. 5 (detailed).
    pub detail: u32,
    /// Overall size in metres (= studs).
    pub size: f32,
    /// Main colour (None: the generator's own).
    pub color: Option<Color>,
    pub color2: Option<Color>,
}

impl Default for Opts {
    fn default() -> Self {
        Opts { seed: 1, detail: 3, size: 0.0, color: None, color2: None }
    }
}

/// A mesh with one colour per face.
#[derive(Default)]
pub struct Gen {
    pub m: MeshData,
    pub cols: Vec<[u8; 4]>,
}

fn c8(c: Color) -> [u8; 4] {
    [(c.r * 255.0) as u8, (c.g * 255.0) as u8, (c.b * 255.0) as u8, 255]
}

fn hex(v: u32) -> Color {
    Color::from_rgba((v >> 16) as u8, (v >> 8) as u8, v as u8, 255)
}

fn shade(c: Color, k: f32) -> Color {
    Color::new((c.r * k).min(1.0), (c.g * k).min(1.0), (c.b * k).min(1.0), 1.0)
}

impl Gen {
    /// Adds `m` moved by `t`, every face in colour `c`.
    fn add(&mut self, m: &MeshData, t: Mat4, c: Color) {
        self.add_with(m, t, |_| c);
    }

    fn add_with(&mut self, m: &MeshData, t: Mat4, col: impl Fn(Vec3) -> Color) {
        let base = self.m.verts.len() as u32;
        let flip = t.determinant() < 0.0;
        self.m.verts.extend(m.verts.iter().map(|v| t.transform_point3(*v)));
        for f in &m.faces {
            let mut nf: Vec<u32> = f.iter().map(|i| i + base).collect();
            if flip {
                nf.reverse();
            }
            let ctr = nf.iter().map(|&i| self.m.verts[i as usize]).sum::<Vec3>() / nf.len() as f32;
            self.cols.push(c8(col(ctr)));
            self.m.faces.push(nf);
        }
    }

    fn tris(&self) -> usize {
        self.m.faces.iter().map(|f| f.len().saturating_sub(2)).sum()
    }
}

// ------------------------------------------------------------------ helpers

struct Rng(u32);
impl Rng {
    fn f(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 % 100_000) as f32 / 100_000.0
    }
    fn r(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
}

fn fbm(p: Vec3, oct: u32) -> f32 {
    let (mut a, mut f, mut s) = (0.5, 1.0, 0.0);
    for _ in 0..oct {
        s += a * mesh::noise3(p.x * f, p.y * f, p.z * f);
        a *= 0.5;
        f *= 2.03;
    }
    s
}

fn trs(pos: Vec3, rot: Quat, scale: Vec3) -> Mat4 {
    Mat4::from_scale_rotation_translation(scale, rot, pos)
}

/// A shape turned around Z from (radius, height) points, bottom to top, capped.
pub(crate) fn lathe(profile: &[(f32, f32)], n: usize) -> MeshData {
    let mut m = MeshData::default();
    for &(r, z) in profile {
        for s in 0..n {
            let a = TAU * s as f32 / n as f32;
            m.verts.push(Vec3::new(r * a.cos(), r * a.sin(), z));
        }
    }
    let n32 = n as u32;
    for i in 0..profile.len() as u32 - 1 {
        for s in 0..n32 {
            let j = (s + 1) % n32;
            m.faces.push(vec![i * n32 + s, i * n32 + j, (i + 1) * n32 + j, (i + 1) * n32 + s]);
        }
    }
    if profile[0].0 > 1e-4 {
        m.faces.push((0..n32).rev().collect());
    }
    let last = (profile.len() as u32 - 1) * n32;
    if profile[profile.len() - 1].0 > 1e-4 {
        m.faces.push((last..last + n32).collect());
    }
    m
}

/// Bumpy ball: an icosphere pushed in and out by noise.
fn lumpy(sub: usize, amount: f32, seed: f32) -> MeshData {
    let mut m = mesh::ico_sphere(sub);
    for v in &mut m.verts {
        let n = v.normalize_or_zero();
        let d = 1.0 + amount * fbm(n * 1.4 + Vec3::splat(seed), 3) + amount * 0.35 * fbm(n * 3.7 + Vec3::splat(seed * 1.7), 2);
        *v = n * d;
    }
    m
}

/// Pointed prism (crystal), `sides` around, base at z=0.
fn crystal_shard(sides: usize, r: f32, h: f32, tip: f32) -> MeshData {
    lathe(&[(r * 0.85, 0.0), (r, h * 0.15), (r * 0.92, h), (0.0, h + tip)], sides)
}

fn star_outline(points: usize, r_out: f32, r_in: f32) -> Vec<(f32, f32)> {
    (0..points * 2)
        .map(|i| {
            let a = PI / 2.0 + PI * i as f32 / points as f32;
            let r = if i % 2 == 0 { r_out } else { r_in };
            (r * a.cos(), r * a.sin())
        })
        .collect()
}

/// A flat outline (x, z) made thick along Y (centre fan, so concave stars work).
pub(crate) fn extrude_outline(pts: &[(f32, f32)], depth: f32) -> MeshData {
    let mut m = MeshData::default();
    // Counter-clockwise in (x, z) so the caps face front (-Y) and back (+Y).
    let area: f32 = (0..pts.len()).map(|i| {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        a.0 * b.1 - b.0 * a.1
    }).sum();
    let mut pts = pts.to_vec();
    if area < 0.0 {
        pts.reverse();
    }
    let n = pts.len() as u32;
    let d = depth / 2.0;
    for &(x, z) in &pts {
        m.verts.push(Vec3::new(x, -d, z));
    }
    for &(x, z) in &pts {
        m.verts.push(Vec3::new(x, d, z));
    }
    let (cx, cz) = pts.iter().fold((0.0, 0.0), |a, p| (a.0 + p.0, a.1 + p.1));
    let (cx, cz) = (cx / n as f32, cz / n as f32);
    m.verts.push(Vec3::new(cx, -d, cz));
    m.verts.push(Vec3::new(cx, d, cz));
    let (cf, cb) = (2 * n, 2 * n + 1);
    for i in 0..n {
        let j = (i + 1) % n;
        m.faces.push(vec![cf, i, j]);
        m.faces.push(vec![cb, n + j, n + i]);
        m.faces.push(vec![i, n + i, n + j, j]);
    }
    m
}

// ------------------------------------------------------------------ generators

pub fn generate(kind: &str, o: &Opts) -> Result<Gen, String> {
    let k = kind_of(kind).ok_or_else(|| format!("no mesh generator \"{kind}\". Generators: {}", names()))?;
    let mut g = Gen::default();
    let mut rng = Rng(o.seed.wrapping_mul(2654435761).max(1));
    let sd = (o.seed % 1000) as f32 * 1.37;
    let det = o.detail.clamp(1, 5) as usize;
    let col = |d: u32| o.color.unwrap_or_else(|| hex(d));
    let col2 = |d: u32| o.color2.unwrap_or_else(|| hex(d));
    let size = |d: f32| if o.size > 0.0 { o.size } else { d };
    match k {
        "rock" => {
            let s = size(2.0);
            let base = col(0x8a8580);
            let mut m = lumpy(det.min(4), 0.45, sd);
            for v in &mut m.verts {
                v.z = v.z.max(-0.45);
            }
            let sc = Vec3::new(s * 0.5 * rng.r(0.9, 1.2), s * 0.5 * rng.r(0.75, 1.0), s * 0.5 * rng.r(0.55, 0.8));
            g.add_with(&m, trs(Vec3::new(0.0, 0.0, 0.45 * sc.z), Quat::from_rotation_z(rng.r(0.0, TAU)), sc), |p| shade(base, 0.85 + 0.3 * (fbm(p * 2.0 + Vec3::splat(sd), 2) + 0.5)));
        }
        "crystal" => {
            let s = size(2.0);
            let c = col(0x46d3ff);
            let count = 4 + det + (rng.f() * 3.0) as usize;
            for i in 0..count {
                let main = i == 0;
                let h = if main { s } else { s * rng.r(0.35, 0.75) };
                let r = h * rng.r(0.12, 0.18);
                let a = rng.r(0.0, TAU);
                let tilt = if main { 0.0 } else { rng.r(0.25, 0.7) };
                let rot = Quat::from_rotation_z(a) * Quat::from_rotation_y(tilt);
                let off = if main { Vec3::ZERO } else { Vec3::new(a.cos(), a.sin(), 0.0) * r * rng.r(0.6, 1.4) };
                let m = crystal_shard(6, r, h, r * 1.6);
                let k = rng.r(0.8, 1.2);
                g.add(&m, trs(off, rot, Vec3::ONE), shade(c, k));
            }
            let rock = lumpy(1, 0.3, sd);
            g.add(&rock, trs(Vec3::ZERO, Quat::IDENTITY, Vec3::new(s * 0.3, s * 0.3, s * 0.1)), col2(0x5b5560));
        }
        "tree" | "pine" | "bush" => {
            let h = size(if k == "bush" { 1.2 } else { 6.0 });
            let wood = col2(0x6b4a2b);
            let leaf = col(if k == "pine" { 0x2f6b3a } else { 0x4c9a3c });
            if k != "bush" {
                let trunk = mesh::cylinder(6 + det * 2, 0.65);
                let th = if k == "pine" { h * 0.35 } else { h * 0.5 };
                g.add(&trunk, trs(Vec3::new(0.0, 0.0, th / 2.0), Quat::IDENTITY, Vec3::new(h * 0.05, h * 0.05, th / 2.0)), wood);
            }
            if k == "pine" {
                let tiers = 3 + det / 2;
                for t in 0..tiers {
                    let f = t as f32 / tiers as f32;
                    let r = h * 0.3 * (1.0 - f * 0.65);
                    let cone = mesh::cylinder(6 + det * 2, 0.0);
                    let z = h * (0.25 + f * 0.55);
                    g.add(&cone, trs(Vec3::new(0.0, 0.0, z + h * 0.12), Quat::from_rotation_z(rng.r(0.0, 1.0)), Vec3::new(r, r, h * 0.17)), shade(leaf, 0.9 + f * 0.25));
                }
            } else {
                let blobs = if k == "bush" { 4 + det } else { 3 + det };
                let (cz, cr) = if k == "bush" { (h * 0.4, h * 0.45) } else { (h * 0.68, h * 0.3) };
                for b in 0..blobs {
                    let a = TAU * b as f32 / blobs as f32 + rng.r(0.0, 0.6);
                    let rr = if b == 0 { 0.0 } else { cr * rng.r(0.5, 0.9) };
                    let p = Vec3::new(a.cos() * rr, a.sin() * rr, cz + rng.r(-0.2, 0.35) * cr);
                    let s = cr * rng.r(0.6, 0.85);
                    let m = lumpy(det.min(3).max(1), 0.22, sd + b as f32);
                    g.add_with(&m, trs(p, Quat::IDENTITY, Vec3::splat(s)), |q| shade(leaf, 0.85 + 0.3 * ((q.z - cz) / cr * 0.5 + 0.5).clamp(0.0, 1.0)));
                }
            }
        }
        "mushroom" => {
            let h = size(1.5);
            let stem = lathe(&[(0.2, 0.0), (0.16, 0.5), (0.14, 0.9)], 6 + det * 2);
            g.add(&stem, Mat4::from_scale(Vec3::splat(h)), col2(0xf1e7d0));
            let cap = crate::shapes::dome(8 + det * 4);
            g.add(&cap, trs(Vec3::new(0.0, 0.0, h * 0.82), Quat::IDENTITY, Vec3::new(h * 0.55, h * 0.55, h * 0.38)), col(0xd8382f));
            for i in 0..(3 + det) {
                let a = rng.r(0.0, TAU);
                let t = rng.r(0.25, 1.0);
                let p = Vec3::new(a.cos() * t.cos(), a.sin() * t.cos(), t.sin());
                let dot = mesh::ico_sphere(1);
                let pos = Vec3::new(p.x * h * 0.55, p.y * h * 0.55, h * 0.82 + p.z * h * 0.38);
                let _ = i;
                g.add(&dot, trs(pos, Quat::IDENTITY, Vec3::splat(h * 0.07)), hex(0xffffff));
            }
        }
        "sword" | "axe" => {
            let l = size(if k == "sword" { 4.0 } else { 3.2 });
            let metal = col(0xc9d1d9);
            let grip = col2(0x5a3a22);
            // Handle along Z, blade/head on top.
            let handle_h = if k == "sword" { l * 0.22 } else { l * 0.8 };
            let gm = mesh::cylinder(8, 1.0);
            g.add(&gm, trs(Vec3::new(0.0, 0.0, handle_h / 2.0), Quat::IDENTITY, Vec3::new(l * 0.025, l * 0.025, handle_h / 2.0)), grip);
            let pommel = mesh::ico_sphere(1);
            g.add(&pommel, trs(Vec3::ZERO, Quat::IDENTITY, Vec3::splat(l * 0.045)), shade(metal, 0.8));
            if k == "sword" {
                let guard = mesh::cube();
                g.add(&guard, trs(Vec3::new(0.0, 0.0, handle_h), Quat::IDENTITY, Vec3::new(l * 0.13, l * 0.03, l * 0.02)), shade(metal, 0.75));
                // Blade: diamond cross-section with a pointed tip.
                let w = l * 0.055;
                let t = l * 0.012;
                let bl = l * 0.72;
                let z0 = handle_h + l * 0.02;
                let mut b = MeshData::default();
                let sec = |z: f32, k: f32| vec![Vec3::new(w * k, 0.0, z), Vec3::new(0.0, t * k, z), Vec3::new(-w * k, 0.0, z), Vec3::new(0.0, -t * k, z)];
                b.verts.extend(sec(z0, 1.0));
                b.verts.extend(sec(z0 + bl * 0.85, 0.9));
                b.verts.push(Vec3::new(0.0, 0.0, z0 + bl));
                for i in 0..4u32 {
                    let j = (i + 1) % 4;
                    b.faces.push(vec![i, j, 4 + j, 4 + i]);
                    b.faces.push(vec![4 + i, 4 + j, 8]);
                }
                b.faces.push(vec![3, 2, 1, 0]);
                g.add(&b, Mat4::IDENTITY, metal);
            } else {
                let head = extrude_outline(&[(0.0, -0.18), (0.42, -0.32), (0.5, 0.0), (0.42, 0.32), (0.0, 0.18), (-0.12, 0.1), (-0.12, -0.1)], 0.06);
                g.add(&head, trs(Vec3::new(l * 0.02, 0.0, handle_h * 0.92), Quat::IDENTITY, Vec3::splat(l * 0.55)), metal);
            }
        }
        "terrain" | "island" => {
            let s = size(if k == "island" { 30.0 } else { 40.0 });
            let n = 8 * (det + 1) * 2;
            let mut m = mesh::grid(n);
            let hmax = s * 0.18;
            let (sand, grass, rock, snow, dirt) = (hex(0xd9c48a), col(0x5c9a3a), col2(0x7d7a74), hex(0xf2f4f7), hex(0x8a6a44));
            for v in &mut m.verts {
                let p = Vec3::new(v.x, v.y, 0.0) * 1.6 + Vec3::new(sd, sd * 0.7, 0.0);
                let mut h = (fbm(p, 5) + 0.25).max(0.0);
                if k == "island" {
                    let r = (v.x * v.x + v.y * v.y).sqrt();
                    h = (h + 0.35) * (1.0 - (r / 0.95).powf(2.2)).max(0.0) - 0.06;
                }
                *v = Vec3::new(v.x * s * 0.5, v.y * s * 0.5, h * hmax);
            }
            let snow_line = hmax * 0.55;
            let mm = m.clone();
            g.add_with(&m, Mat4::IDENTITY, |c| {
                if c.z < hmax * 0.03 {
                    if k == "island" { sand } else { dirt }
                } else if c.z > snow_line {
                    snow
                } else if c.z > hmax * 0.32 {
                    rock
                } else {
                    grass
                }
            });
            // Steep faces show rock.
            let start = g.cols.len() - mm.faces.len();
            for (fi, f) in mm.faces.iter().enumerate() {
                let n = mm.face_normal(f).normalize_or_zero();
                if n.z.abs() < 0.6 && g.cols[start + fi] != c8(snow) {
                    g.cols[start + fi] = c8(rock);
                }
            }
            if k == "island" {
                let water = mesh::circle(32);
                let wm = MeshData { verts: water.verts.clone(), faces: vec![(0..water.verts.len() as u32).collect()], edges: Vec::new() };
                g.add(&wm, trs(Vec3::new(0.0, 0.0, hmax * 0.01), Quat::IDENTITY, Vec3::new(s * 0.75, s * 0.75, 1.0)), hex(0x2f8fd8));
            }
        }
        "cloud" => {
            let s = size(6.0);
            let c = col(0xf7f9fc);
            for b in 0..(4 + det) {
                let x = rng.r(-0.5, 0.5) * s * 0.7;
                let y = rng.r(-0.2, 0.2) * s * 0.4;
                let r = s * rng.r(0.16, 0.28) * (1.0 - (x / s).abs());
                let m = lumpy(det.min(3).max(1), 0.12, sd + b as f32);
                g.add_with(&m, trs(Vec3::new(x, y, r * 0.5), Quat::IDENTITY, Vec3::new(r, r, r * 0.8)), |p| shade(c, 0.9 + 0.1 * (p.z / s).clamp(0.0, 1.0)));
            }
        }
        "gem" => {
            let s = size(1.0);
            let n = 6 + det * 2;
            let m = lathe(&[(0.0, -0.6), (1.0, 0.0), (0.98, 0.08), (0.62, 0.38)], n);
            g.add_with(&m, Mat4::from_scale(Vec3::splat(s * 0.5)) * Mat4::from_translation(Vec3::new(0.0, 0.0, 0.6)), |p| shade(col(0xe0245e), 0.8 + 0.4 * (p.x * 3.0 + p.y * 5.0).sin().abs()));
        }
        "vase" => {
            let h = size(1.5);
            let n = 10 + det * 4;
            let prof = [(0.3, 0.0), (0.42, 0.08), (0.55, 0.35), (0.5, 0.6), (0.28, 0.82), (0.25, 0.95), (0.33, 1.0)];
            let m = lathe(&prof.map(|(r, z)| (r * h * 0.5, z * h)), n);
            g.add_with(&m, Mat4::IDENTITY, |p| if (p.z / h - 0.45).abs() < 0.05 { col2(0x1f3a5f) } else { col(0xc8693a) });
        }
        "barrel" => {
            let h = size(1.6);
            let n = 10 + det * 4;
            let prof: Vec<(f32, f32)> = (0..=8).map(|i| {
                let t = i as f32 / 8.0;
                (h * (0.3 + 0.06 * (t * PI).sin()), t * h)
            }).collect();
            let m = lathe(&prof, n);
            g.add_with(&m, Mat4::IDENTITY, |p| {
                let t = p.z / h;
                if (t - 0.12).abs() < 0.04 || (t - 0.88).abs() < 0.04 { col2(0x4a4a4f) } else { shade(col(0x8b5a2b), 0.85 + 0.2 * ((p.x.atan2(p.y) * 8.0).sin() * 0.5 + 0.5)) }
            });
        }
        "coin" => {
            let s = size(1.0);
            let m = mesh::cylinder(12 + det * 4, 1.0);
            g.add(&m, trs(Vec3::new(0.0, 0.0, s * 0.5), Quat::from_rotation_x(PI / 2.0), Vec3::new(s * 0.5, s * 0.5, s * 0.06)), col(0xf5c542));
        }
        "heart" | "star" => {
            let s = size(1.5);
            let pts: Vec<(f32, f32)> = if k == "star" {
                star_outline(5, 0.5, 0.21)
            } else {
                let n = 16 + det * 8;
                (0..n)
                    .map(|i| {
                        let t = TAU * i as f32 / n as f32;
                        let x = 16.0 * t.sin().powi(3);
                        let y = 13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos();
                        (-x / 34.0, y / 34.0)
                    })
                    .collect()
            };
            let m = extrude_outline(&pts, 0.2);
            g.add(&m, trs(Vec3::new(0.0, 0.0, s * 0.55), Quat::IDENTITY, Vec3::splat(s)), col(if k == "star" { 0xffd23f } else { 0xe63950 }));
        }
        _ => unreachable!(),
    }
    Ok(g)
}

/// Square texture with every face's atlas tile filled with its colour.
pub fn bake_colors(m: &MeshData, cols: &[[u8; 4]]) -> PaintTexture {
    let n = m.faces.len().max(1);
    let grid = (n as f32).sqrt().ceil() as u32;
    let size = (grid * 6).next_power_of_two().clamp(256, 2048);
    let uv = crate::sculpt::make_atlas(m, size);
    let mut px = vec![255u8; (size * size * 4) as usize];
    let tile = size as f32 / grid as f32;
    for (fi, c) in cols.iter().enumerate().take(m.faces.len()) {
        let (tx, ty) = ((fi as u32 % grid) as f32 * tile, (fi as u32 / grid) as f32 * tile);
        let (x0, y0) = (tx.floor() as u32, ty.floor() as u32);
        let (x1, y1) = (((tx + tile).ceil() as u32).min(size), ((ty + tile).ceil() as u32).min(size));
        for y in y0..y1 {
            let row = (y * size) as usize * 4;
            for x in x0..x1 {
                let o = row + x as usize * 4;
                px[o..o + 4].copy_from_slice(c);
            }
        }
    }
    PaintTexture { size, uv, sig: mesh::topo_sig(m), pixels: Arc::new(px) }
}

/// Picture -> mesh: a logo/sign cut out and made thick (cells where the picture
/// is not background), coloured by the picture.
pub fn picture_extrude(px: &[u8], tex: u32, w: u32, h: u32, detail: u32, size: f32, depth: f32) -> Result<MeshData, String> {
    let res = [24u32, 40, 64, 96, 128][detail.clamp(1, 5) as usize - 1];
    let (gw, gh) = if w >= h { (res, ((res * h) / w).max(1)) } else { (((res * w) / h).max(1), res) };
    let sample = |gx: u32, gy: u32| -> [u8; 4] {
        let x = ((gx as f32 + 0.5) / gw as f32 * tex as f32) as u32;
        let y = ((gy as f32 + 0.5) / gh as f32 * tex as f32) as u32;
        let o = ((y.min(tex - 1) * tex + x.min(tex - 1)) * 4) as usize;
        [px[o], px[o + 1], px[o + 2], px[o + 3]]
    };
    // Background: transparency if the picture has it, else the corner colour.
    let has_alpha = px.chunks(4).any(|p| p[3] < 128);
    let bg = sample(0, 0);
    let solid = |gx: u32, gy: u32| -> bool {
        let p = sample(gx, gy);
        if has_alpha {
            p[3] >= 128
        } else {
            let d: i32 = (0..3).map(|i| (p[i] as i32 - bg[i] as i32).abs()).sum();
            d > 60
        }
    };
    let cells: Vec<bool> = (0..gh).flat_map(|y| (0..gw).map(move |x| (x, y))).map(|(x, y)| solid(x, y)).collect();
    if !cells.iter().any(|c| *c) {
        return Err("couldn't find a shape in the picture (use a logo or a picture on a plain or transparent background)".into());
    }
    let cell = size / gw.max(gh) as f32;
    let (ox, oz) = (-(gw as f32) * cell / 2.0, gh as f32 * cell);
    let d = depth / 2.0;
    let at = |x: u32, y: u32| cells[(y * gw + x) as usize];
    let mut m = MeshData::default();
    let quad = |m: &mut MeshData, a: Vec3, b: Vec3, c: Vec3, dd: Vec3| {
        let i = m.verts.len() as u32;
        m.verts.extend([a, b, c, dd]);
        m.faces.push(vec![i, i + 1, i + 2, i + 3]);
    };
    let px_ = |x: f32| ox + x * cell;
    let pz = |y: f32| oz - y * cell;
    for y in 0..gh {
        // Front and back: one quad per run of solid cells.
        let mut x = 0;
        while x < gw {
            if !at(x, y) {
                x += 1;
                continue;
            }
            let s = x;
            while x < gw && at(x, y) {
                x += 1;
            }
            let (x0, x1, z0, z1) = (px_(s as f32), px_(x as f32), pz(y as f32 + 1.0), pz(y as f32));
            quad(&mut m, Vec3::new(x0, -d, z0), Vec3::new(x1, -d, z0), Vec3::new(x1, -d, z1), Vec3::new(x0, -d, z1));
            quad(&mut m, Vec3::new(x1, d, z0), Vec3::new(x0, d, z0), Vec3::new(x0, d, z1), Vec3::new(x1, d, z1));
        }
        for x in 0..gw {
            if !at(x, y) {
                continue;
            }
            let (x0, x1, z0, z1) = (px_(x as f32), px_(x as f32 + 1.0), pz(y as f32 + 1.0), pz(y as f32));
            if y == 0 || !at(x, y - 1) {
                quad(&mut m, Vec3::new(x0, -d, z1), Vec3::new(x1, -d, z1), Vec3::new(x1, d, z1), Vec3::new(x0, d, z1));
            }
            if y + 1 == gh || !at(x, y + 1) {
                quad(&mut m, Vec3::new(x1, -d, z0), Vec3::new(x0, -d, z0), Vec3::new(x0, d, z0), Vec3::new(x1, d, z0));
            }
            if x == 0 || !at(x - 1, y) {
                quad(&mut m, Vec3::new(x0, -d, z0), Vec3::new(x0, -d, z1), Vec3::new(x0, d, z1), Vec3::new(x0, d, z0));
            }
            if x + 1 == gw || !at(x + 1, y) {
                quad(&mut m, Vec3::new(x1, -d, z1), Vec3::new(x1, -d, z0), Vec3::new(x1, d, z0), Vec3::new(x1, d, z1));
            }
        }
    }
    Ok(m)
}

/// Picture -> heightmap terrain: brighter is higher.
pub fn picture_heightmap(px: &[u8], tex: u32, w: u32, h: u32, detail: u32, size: f32, height: f32) -> MeshData {
    let res = [24usize, 40, 64, 96, 128][detail.clamp(1, 5) as usize - 1];
    let (gw, gh) = if w >= h { (res, ((res as u32 * h) / w).max(2) as usize) } else { (((res as u32 * w) / h).max(2) as usize, res) };
    let cell = size / gw.max(gh) as f32;
    let mut m = MeshData::default();
    for y in 0..=gh {
        for x in 0..=gw {
            let tx = ((x as f32 / gw as f32) * (tex - 1) as f32) as u32;
            let ty = ((y as f32 / gh as f32) * (tex - 1) as f32) as u32;
            let o = ((ty * tex + tx) * 4) as usize;
            let l = (px[o] as f32 * 0.3 + px[o + 1] as f32 * 0.59 + px[o + 2] as f32 * 0.11) / 255.0;
            m.verts.push(Vec3::new((x as f32 - gw as f32 / 2.0) * cell, (gh as f32 / 2.0 - y as f32) * cell, l * height));
        }
    }
    let row = (gw + 1) as u32;
    for y in 0..gh as u32 {
        for x in 0..gw as u32 {
            let i = y * row + x;
            m.faces.push(vec![i + row, i + row + 1, i + 1, i]);
        }
    }
    m
}

/// Splits n-gons into triangles (fans) for counting and export.
pub fn tri_count(m: &MeshData) -> usize {
    m.faces.iter().map(|f| f.len().saturating_sub(2)).sum()
}

// ------------------------------------------------------------------ app

pub struct Joined {
    pub mesh: MeshData,
    /// Per face-corner UVs and the texture, when the colours are baked.
    pub tex: PaintTexture,
    pub tris: usize,
    pub reduced: bool,
}

impl App {
    /// Creates a generated mesh object. Returns its index.
    pub fn generate_mesh(&mut self, kind: &str, o: &Opts, name: Option<&str>, at: Option<Vec3>) -> Result<usize, String> {
        let g = generate(kind, o)?;
        if g.tris() == 0 {
            return Err("the generator made an empty mesh".into());
        }
        let k = kind_of(kind).unwrap_or("mesh");
        let label = KINDS.iter().find(|(n, _)| *n == k).map(|(_, l)| *l).unwrap_or("Mesh");
        let base = name.map(|s| s.to_string()).unwrap_or_else(|| label.split(" /").next().unwrap_or(label).to_string());
        let mut obj = Object::new(self.scene.unique_name(&base), Kind::Mesh);
        obj.color = macroquad::color::WHITE;
        obj.smooth = matches!(k, "cloud" | "vase" | "barrel" | "coin" | "mushroom") && o.detail >= 3;
        obj.texture = Some(bake_colors(&g.m, &g.cols));
        obj.pos = at.unwrap_or_else(|| {
            let p = self.cursor_or_origin();
            if p == Vec3::ZERO { p } else { p - Vec3::new(g.m.bounds().0.x, 0.0, 0.0) }
        });
        obj.mesh = Some(g.m);
        obj.touch();
        obj.tex_rev = crate::scene::next_id();
        self.scene.objects.push(obj);
        let i = self.scene.objects.len() - 1;
        Ok(i)
    }

    /// Beside what is already in the scene (so new ones don't overlap).
    pub(crate) fn cursor_or_origin(&self) -> Vec3 {
        let mut hi = f32::MIN;
        for i in 0..self.scene.objects.len() {
            if let Some((a, b)) = self.world_bounds(i) {
                if (b - a).max_element() < 80.0 {
                    hi = hi.max(b.x);
                }
            }
        }
        if hi == f32::MIN { Vec3::ZERO } else { Vec3::new(hi + 3.0, 0.0, 0.0) }
    }

    /// Joins objects into one world-space mesh with their colours (and painted or
    /// imported pictures, one colour per face) baked into one texture, reduced to
    /// at most `max_tris` triangles.
    pub fn join_meshes(&self, idx: &[usize], max_tris: usize) -> Result<Joined, String> {
        let mut g = Gen::default();
        let mut single_tex: Option<(MeshData, PaintTexture)> = None;
        let meshes: Vec<usize> = idx.iter().copied().filter(|&i| self.scene.objects.get(i).map_or(false, |o| o.mesh.is_some() && o.visible)).collect();
        if meshes.is_empty() {
            return Err("nothing to join: select mesh objects (or name a group)".into());
        }
        for &i in &meshes {
            let o = &self.scene.objects[i];
            let m = mesh::apply_modifiers(o.mesh.as_ref().unwrap(), &o.modifiers);
            let t = o.matrix();
            let tex = o.texture.as_ref().filter(|t| t.sig == mesh::topo_sig(&m) && t.uv.len() >= m.faces.iter().map(|f| f.len()).sum::<usize>());
            if meshes.len() == 1 {
                if let Some(tx) = tex {
                    let mut wm = m.clone();
                    for v in &mut wm.verts {
                        *v = t.transform_point3(*v);
                    }
                    single_tex = Some((wm, tx.clone()));
                }
            }
            let base = o.color;
            let mut corner = 0usize;
            let before = g.cols.len();
            g.add(&m, t, base);
            if let Some(tx) = tex {
                // One colour per face from the picture (average of its corners).
                for (fi, f) in m.faces.iter().enumerate() {
                    let mut acc = [0u32; 3];
                    for k in 0..f.len() {
                        let uv = tx.uv[corner + k];
                        let x = ((uv[0].clamp(0.0, 1.0)) * (tx.size - 1) as f32) as u32;
                        let y = ((uv[1].clamp(0.0, 1.0)) * (tx.size - 1) as f32) as u32;
                        let p = ((y * tx.size + x) * 4) as usize;
                        for c in 0..3 {
                            acc[c] += tx.pixels.get(p + c).copied().unwrap_or(255) as u32;
                        }
                    }
                    corner += f.len();
                    let n = f.len().max(1) as u32;
                    let tint = |v: u32, k: f32| ((v / n) as f32 * k).min(255.0) as u8;
                    g.cols[before + fi] = [tint(acc[0], base.r), tint(acc[1], base.g), tint(acc[2], base.b), 255];
                }
            }
        }
        let tris = g.tris();
        if let Some((m, tex)) = single_tex.filter(|_| tris <= max_tris) {
            return Ok(Joined { tris, mesh: m, tex, reduced: false });
        }
        let mut m = g.m;
        let mut cols = g.cols;
        let mut reduced = false;
        if tris > max_tris {
            // Vertex clustering; each new face takes the colour of the old face
            // nearest to its centre.
            let old = m.clone();
            let old_c: Vec<Vec3> = old.faces.iter().map(|f| f.iter().map(|&i| old.verts[i as usize]).sum::<Vec3>() / f.len() as f32).collect();
            let mut ratio = (max_tris as f32 / tris as f32) * 0.9;
            for _ in 0..6 {
                m = mesh::decimate(&old, ratio);
                if tri_count(&m) <= max_tris {
                    break;
                }
                ratio *= 0.7;
            }
            let (lo, hi) = old.bounds();
            let cell = ((hi - lo).max_element() / 24.0).max(1e-4);
            let mut buckets: std::collections::HashMap<(i32, i32, i32), Vec<usize>> = std::collections::HashMap::new();
            let key = |p: Vec3| (((p.x - lo.x) / cell) as i32, ((p.y - lo.y) / cell) as i32, ((p.z - lo.z) / cell) as i32);
            for (i, c) in old_c.iter().enumerate() {
                buckets.entry(key(*c)).or_default().push(i);
            }
            cols = m
                .faces
                .iter()
                .map(|f| {
                    let c = f.iter().map(|&i| m.verts[i as usize]).sum::<Vec3>() / f.len() as f32;
                    let k = key(c);
                    let mut best = (f32::MAX, [200u8, 200, 200, 255]);
                    for dx in -1..=1 {
                        for dy in -1..=1 {
                            for dz in -1..=1 {
                                if let Some(v) = buckets.get(&(k.0 + dx, k.1 + dy, k.2 + dz)) {
                                    for &i in v {
                                        let d = old_c[i].distance_squared(c);
                                        if d < best.0 {
                                            best = (d, cols[i]);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    best.1
                })
                .collect();
            reduced = true;
        }
        let tris = tri_count(&m);
        let tex = bake_colors(&m, &cols);
        Ok(Joined { mesh: m, tex, tris, reduced })
    }

    /// Writes `j` as Roblox-ready OBJ + MTL + PNG (Y up, 1 m = 1 stud) into
    /// documents/roblox_meshes. Returns the OBJ path.
    pub fn write_roblox_mesh(&self, j: &Joined, name: &str) -> Result<std::path::PathBuf, String> {
        let clean = crate::files::clean_name(name);
        let clean = if clean.is_empty() { "Mesh".to_string() } else { clean };
        let mut dir = crate::files::export_dir().join("roblox_meshes");
        if std::fs::create_dir_all(&dir).is_err() {
            dir = crate::files::docs_dir().join("roblox_meshes");
        }
        std::fs::create_dir_all(&dir).map_err(|e| format!("couldn't make {}: {e}", dir.display()))?;
        // Centre at the bottom middle so it sits on the ground in Studio.
        let (lo, hi) = j.mesh.bounds();
        let org = Vec3::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0, lo.z);
        let mut s = format!("# NexusWorks mesh for Roblox ({} triangles). Import with Studio's 3D Importer.\nmtllib {clean}.mtl\no {clean}\n", j.tris);
        for v in &j.mesh.verts {
            let p = *v - org;
            s.push_str(&format!("v {:.5} {:.5} {:.5}\n", p.x, p.z, -p.y));
        }
        for uv in &j.tex.uv {
            s.push_str(&format!("vt {:.5} {:.5}\n", uv[0], 1.0 - uv[1]));
        }
        s.push_str("usemtl Baked\ns off\n");
        let mut corner = 1usize;
        for f in &j.mesh.faces {
            // Triangles (fans) so Studio counts the same triangles we do.
            for k in 1..f.len().saturating_sub(1) {
                let ids = [0, k, k + 1];
                s.push('f');
                for &c in &ids {
                    s.push_str(&format!(" {}/{}", f[c] + 1, corner + c));
                }
                s.push('\n');
            }
            corner += f.len();
        }
        let obj = dir.join(format!("{clean}.obj"));
        std::fs::write(&obj, s).map_err(|e| format!("couldn't write {}: {e}", obj.display()))?;
        let mtl = format!("newmtl Baked\nKd 1 1 1\nmap_Kd {clean}.png\n");
        std::fs::write(dir.join(format!("{clean}.mtl")), mtl).map_err(|e| e.to_string())?;
        let img = image::RgbaImage::from_raw(j.tex.size, j.tex.size, j.tex.pixels.as_ref().clone()).ok_or("bad texture")?;
        img.save(dir.join(format!("{clean}.png"))).map_err(|e| format!("couldn't save the texture: {e}"))?;
        crate::files::publish_export(&[obj.clone(), dir.join(format!("{clean}.mtl")), dir.join(format!("{clean}.png"))]);
        Ok(obj)
    }

    /// Replaces the objects with one joined mesh object (undo first).
    pub fn join_into_one(&mut self, idx: &[usize], name: &str, max_tris: usize) -> Result<(usize, Joined), String> {
        let j = self.join_meshes(idx, max_tris)?;
        let mut obj = Object::new(self.scene.unique_name(name), Kind::Mesh);
        let (lo, hi) = j.mesh.bounds();
        let org = Vec3::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0, lo.z);
        let mut m = j.mesh.clone();
        for v in &mut m.verts {
            *v -= org;
        }
        obj.pos = org;
        obj.color = macroquad::color::WHITE;
        let mut tex = j.tex.clone();
        tex.sig = mesh::topo_sig(&m);
        obj.texture = Some(tex);
        obj.mesh = Some(m);
        obj.touch();
        obj.tex_rev = crate::scene::next_id();
        let mut del: Vec<usize> = idx.iter().copied().filter(|&i| self.scene.objects.get(i).map_or(false, |o| o.mesh.is_some() && o.visible)).collect();
        del.sort_unstable();
        del.dedup();
        for &i in del.iter().rev() {
            self.scene.objects.remove(i);
        }
        self.scene.objects.push(obj);
        let i = self.scene.objects.len() - 1;
        Ok((i, j))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_generator_makes_a_valid_mesh() {
        for (k, _) in KINDS {
            for detail in [1, 3, 5] {
                let g = generate(k, &Opts { seed: 7, detail, ..Default::default() }).unwrap();
                assert!(g.tris() > 0, "{k}");
                assert_eq!(g.cols.len(), g.m.faces.len(), "{k}");
                let n = g.m.verts.len() as u32;
                assert!(g.m.faces.iter().all(|f| f.len() >= 3 && f.iter().all(|&i| i < n)), "{k}");
                assert!(g.m.verts.iter().all(|v| v.is_finite()), "{k}");
                assert!(g.tris() < ROBLOX_MAX_TRIS, "{k} detail {detail}: {} tris", g.tris());
            }
        }
        assert_eq!(kind_of("Pine Tree"), Some("pine"));
        assert_eq!(kind_of("mesh_boulder"), Some("rock"));
        assert!(generate("spaceship", &Opts::default()).is_err());
    }

    #[test]
    fn picture_to_mesh() {
        // A white square with a red block in the middle.
        let tex = 64u32;
        let mut px = vec![255u8; (tex * tex * 4) as usize];
        for y in 16..48 {
            for x in 20..44 {
                let o = ((y * tex + x) * 4) as usize;
                px[o..o + 3].copy_from_slice(&[220, 20, 20]);
            }
        }
        let m = picture_extrude(&px, tex, 100, 100, 2, 4.0, 0.3).unwrap();
        assert!(m.faces.len() >= 6);
        let blank = vec![255u8; (tex * tex * 4) as usize];
        assert!(picture_extrude(&blank, tex, 100, 100, 2, 4.0, 0.3).is_err());
        let hm = picture_heightmap(&px, tex, 100, 50, 1, 10.0, 2.0);
        assert!(hm.faces.len() > 100);
    }
}
