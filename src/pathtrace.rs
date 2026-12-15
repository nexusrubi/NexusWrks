//! "Nexus Cycles": a small progressive CPU path tracer.
//!
//! The scene is flattened into world-space triangles with a BVH, then worker
//! threads trace one sample per pixel per pass, row by row, and send rows back
//! over a channel. The main thread accumulates them and shows the image as it
//! converges.

use macroquad::prelude::*;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

#[derive(Clone, Copy)]
pub struct Material {
    pub albedo: Vec3,
    pub metallic: f32,
    pub roughness: f32,
    pub emission: Vec3,
    /// Painted image texture (index into the scene's textures): replaces `albedo`,
    /// and emission becomes texture × `emit`.
    pub tex: Option<u32>,
    pub emit: f32,
}

/// sRGB 8-bit RGBA image.
pub struct PtTexture {
    pub size: u32,
    pub pixels: Arc<Vec<u8>>,
}

fn srgb_lut() -> &'static [f32; 256] {
    static LUT: std::sync::OnceLock<[f32; 256]> = std::sync::OnceLock::new();
    LUT.get_or_init(|| std::array::from_fn(|i| srgb_to_linear(i as f32 / 255.0)))
}

impl PtTexture {
    /// Bilinear sample (linear colour) at uv, v pointing down the image rows.
    fn sample(&self, uv: Vec2) -> Vec3 {
        let n = self.size as i32;
        let lut = srgb_lut();
        let x = uv.x * n as f32 - 0.5;
        let y = uv.y * n as f32 - 0.5;
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let px = |xx: i32, yy: i32| {
            let xx = xx.clamp(0, n - 1);
            let yy = yy.clamp(0, n - 1);
            let o = ((yy * n + xx) * 4) as usize;
            vec3(lut[self.pixels[o] as usize], lut[self.pixels[o + 1] as usize], lut[self.pixels[o + 2] as usize])
        };
        let (x0, y0) = (x0 as i32, y0 as i32);
        let top = px(x0, y0).lerp(px(x0 + 1, y0), fx);
        let bot = px(x0, y0 + 1).lerp(px(x0 + 1, y0 + 1), fx);
        top.lerp(bot, fy)
    }
}

#[derive(Clone, Copy)]
pub struct PointLight {
    pub pos: Vec3,
    /// Radiant intensity (colour × power), W/sr-ish.
    pub intensity: Vec3,
    pub radius: f32,
}

#[derive(Clone, Copy)]
struct Tri {
    v0: Vec3,
    e1: Vec3,
    e2: Vec3,
    n: [Vec3; 3],
    uv: [Vec2; 3],
    mat: u32,
}

#[derive(Clone, Copy)]
struct Node {
    min: Vec3,
    max: Vec3,
    /// Leaf: first triangle index; inner: index of the left child (right = left + 1).
    start: u32,
    count: u32,
}

#[derive(Clone, Copy)]
pub struct CameraData {
    pub pos: Vec3,
    pub fwd: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub tan_half_w: f32,
    pub tan_half_h: f32,
}

/// Everything the workers need, built once on the main thread.
pub struct PtScene {
    tris: Vec<Tri>,
    nodes: Vec<Node>,
    mats: Vec<Material>,
    textures: Vec<PtTexture>,
    lights: Vec<PointLight>,
    world_top: Vec3,
    world_bottom: Vec3,
    cam: CameraData,
}

pub struct SceneBuilder {
    tris: Vec<Tri>,
    mats: Vec<Material>,
    textures: Vec<PtTexture>,
    lights: Vec<PointLight>,
}

pub fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

pub fn color_lin(c: Color) -> Vec3 {
    vec3(srgb_to_linear(c.r), srgb_to_linear(c.g), srgb_to_linear(c.b))
}

impl SceneBuilder {
    pub fn new() -> Self {
        SceneBuilder { tris: Vec::new(), mats: Vec::new(), textures: Vec::new(), lights: Vec::new() }
    }

    /// Adds a mesh in world space. `normals` are per-vertex (smooth) or `None` for flat shading.
    pub fn add_texture(&mut self, t: PtTexture) -> u32 {
        self.textures.push(t);
        self.textures.len() as u32 - 1
    }

    /// Adds a mesh in world space. `normals` are per-vertex (smooth) or `None` for flat shading;
    /// `uvs` are per triangle (for a textured material).
    pub fn add_mesh(&mut self, pos: &[Vec3], tris: &[[u32; 3]], normals: Option<&[Vec3]>, uvs: Option<&[[Vec2; 3]]>, mat: Material) {
        let mi = self.mats.len() as u32;
        self.mats.push(mat);
        for (ti, t) in tris.iter().enumerate() {
            let (a, b, c) = (pos[t[0] as usize], pos[t[1] as usize], pos[t[2] as usize]);
            let e1 = b - a;
            let e2 = c - a;
            let fnrm = e1.cross(e2).normalize_or_zero();
            if fnrm == Vec3::ZERO {
                continue;
            }
            let n = match normals {
                Some(ns) => {
                    let pick = |i: u32| {
                        let v = ns[i as usize];
                        if v.length_squared() > 0.0 {
                            v
                        } else {
                            fnrm
                        }
                    };
                    [pick(t[0]), pick(t[1]), pick(t[2])]
                }
                None => [fnrm; 3],
            };
            let uv = uvs.and_then(|u| u.get(ti)).copied().unwrap_or([Vec2::ZERO; 3]);
            self.tris.push(Tri { v0: a, e1, e2, n, uv, mat: mi });
        }
    }

    pub fn add_light(&mut self, l: PointLight) {
        self.lights.push(l);
    }

    pub fn build(mut self, cam: CameraData, world: Vec3) -> PtScene {
        let mut nodes = Vec::new();
        if !self.tris.is_empty() {
            let n = self.tris.len();
            let cent: Vec<Vec3> = self.tris.iter().map(|t| t.v0 + (t.e1 + t.e2) / 3.0).collect();
            let mut idx: Vec<u32> = (0..n as u32).collect();
            nodes.push(Node { min: Vec3::ZERO, max: Vec3::ZERO, start: 0, count: 0 });
            build_node(&self.tris, &cent, &mut idx, &mut nodes, 0, 0, n);
            let sorted: Vec<Tri> = idx.iter().map(|&i| self.tris[i as usize]).collect();
            self.tris = sorted;
        }
        PtScene {
            tris: self.tris,
            nodes,
            mats: self.mats,
            textures: self.textures,
            lights: self.lights,
            world_top: world * 1.08,
            world_bottom: world * 0.9,
            cam,
        }
    }
}

fn tri_bounds(t: &Tri) -> (Vec3, Vec3) {
    let b = t.v0 + t.e1;
    let c = t.v0 + t.e2;
    (t.v0.min(b).min(c), t.v0.max(b).max(c))
}

fn build_node(tris: &[Tri], cent: &[Vec3], idx: &mut [u32], nodes: &mut Vec<Node>, ni: usize, start: usize, end: usize) {
    let mut mn = Vec3::splat(f32::MAX);
    let mut mx = Vec3::splat(f32::MIN);
    let mut cmn = Vec3::splat(f32::MAX);
    let mut cmx = Vec3::splat(f32::MIN);
    for &i in &idx[start..end] {
        let (a, b) = tri_bounds(&tris[i as usize]);
        mn = mn.min(a);
        mx = mx.max(b);
        cmn = cmn.min(cent[i as usize]);
        cmx = cmx.max(cent[i as usize]);
    }
    nodes[ni].min = mn;
    nodes[ni].max = mx;
    let count = end - start;
    if count <= 4 {
        nodes[ni].start = start as u32;
        nodes[ni].count = count as u32;
        return;
    }
    let ext = cmx - cmn;
    let axis = if ext.x >= ext.y && ext.x >= ext.z { 0 } else if ext.y >= ext.z { 1 } else { 2 };
    let slice = &mut idx[start..end];
    let mid = count / 2;
    slice.select_nth_unstable_by(mid, |a, b| cent[*a as usize][axis].partial_cmp(&cent[*b as usize][axis]).unwrap_or(std::cmp::Ordering::Equal));
    let left = nodes.len();
    nodes.push(Node { min: Vec3::ZERO, max: Vec3::ZERO, start: 0, count: 0 });
    nodes.push(Node { min: Vec3::ZERO, max: Vec3::ZERO, start: 0, count: 0 });
    nodes[ni].start = left as u32;
    nodes[ni].count = 0;
    build_node(tris, cent, idx, nodes, left, start, start + mid);
    build_node(tris, cent, idx, nodes, left + 1, start + mid, end);
}

struct Hit {
    t: f32,
    tri: u32,
    u: f32,
    v: f32,
}

#[inline]
fn aabb_hit(mn: Vec3, mx: Vec3, o: Vec3, inv: Vec3, tmax: f32) -> f32 {
    let t0 = (mn - o) * inv;
    let t1 = (mx - o) * inv;
    let tmin = t0.min(t1).max_element().max(0.0);
    let tfar = t0.max(t1).min_element().min(tmax);
    if tmin <= tfar {
        tmin
    } else {
        f32::INFINITY
    }
}

impl PtScene {
    fn intersect(&self, o: Vec3, d: Vec3, tmax: f32, any: bool) -> Option<Hit> {
        if self.nodes.is_empty() {
            return None;
        }
        let inv = vec3(1.0 / d.x, 1.0 / d.y, 1.0 / d.z);
        let mut best: Option<Hit> = None;
        let mut tbest = tmax;
        let mut stack = [0u32; 64];
        let mut sp = 1;
        while sp > 0 {
            sp -= 1;
            let n = &self.nodes[stack[sp] as usize];
            if aabb_hit(n.min, n.max, o, inv, tbest) == f32::INFINITY {
                continue;
            }
            if n.count > 0 {
                for ti in n.start..n.start + n.count {
                    let t = &self.tris[ti as usize];
                    let p = d.cross(t.e2);
                    let det = t.e1.dot(p);
                    if det.abs() < 1e-9 {
                        continue;
                    }
                    let id = 1.0 / det;
                    let s = o - t.v0;
                    let u = s.dot(p) * id;
                    if !(0.0..=1.0).contains(&u) {
                        continue;
                    }
                    let q = s.cross(t.e1);
                    let v = d.dot(q) * id;
                    if v < 0.0 || u + v > 1.0 {
                        continue;
                    }
                    let tt = t.e2.dot(q) * id;
                    if tt > 1e-4 && tt < tbest {
                        tbest = tt;
                        best = Some(Hit { t: tt, tri: ti, u, v });
                        if any {
                            return best;
                        }
                    }
                }
            } else if sp + 2 <= stack.len() {
                // Visit the nearer child first.
                let l = n.start;
                let (a, b) = (&self.nodes[l as usize], &self.nodes[l as usize + 1]);
                let da = aabb_hit(a.min, a.max, o, inv, tbest);
                let db = aabb_hit(b.min, b.max, o, inv, tbest);
                if da < db {
                    stack[sp] = l + 1;
                    stack[sp + 1] = l;
                } else {
                    stack[sp] = l;
                    stack[sp + 1] = l + 1;
                }
                sp += 2;
            }
        }
        best
    }

    fn sky(&self, d: Vec3) -> Vec3 {
        let t = (d.z * 0.5 + 0.5).clamp(0.0, 1.0);
        self.world_bottom.lerp(self.world_top, t)
    }

    fn trace(&self, mut o: Vec3, mut d: Vec3, bounces: u32, rng: &mut Rng) -> Vec3 {
        let mut through = Vec3::ONE;
        let mut col = Vec3::ZERO;
        for depth in 0..=bounces {
            let Some(h) = self.intersect(o, d, f32::MAX, false) else {
                col += through * self.sky(d);
                break;
            };
            let tri = &self.tris[h.tri as usize];
            let mut m = self.mats[tri.mat as usize];
            if let Some(ti) = m.tex {
                let uv = tri.uv[0] * (1.0 - h.u - h.v) + tri.uv[1] * h.u + tri.uv[2] * h.v;
                m.albedo = self.textures[ti as usize].sample(uv);
                m.emission = m.albedo * m.emit;
            }
            let p = o + d * h.t;
            let geo_n = tri.e1.cross(tri.e2).normalize();
            let mut n = (tri.n[0] * (1.0 - h.u - h.v) + tri.n[1] * h.u + tri.n[2] * h.v).normalize_or_zero();
            if n == Vec3::ZERO {
                n = geo_n;
            }
            // Two-sided: face the incoming ray.
            let (n, geo_n) = if geo_n.dot(d) > 0.0 { (-n, -geo_n) } else { (n, geo_n) };
            let n = if n.dot(geo_n) < 0.0 { geo_n } else { n };
            if depth == 0 {
                col += through * m.emission;
            } else {
                // Emissive surfaces are only found by chance: clamp them to tame fireflies.
                let e = through * m.emission;
                let mx = e.max_element();
                col += if mx > 2.0 { e * (2.0 / mx) } else { e };
            }
            if depth == bounces {
                break;
            }
            let p_off = p + geo_n * 1e-3;
            let cos_o = (-d).dot(n).max(0.0);
            let f0 = Vec3::splat(0.04).lerp(m.albedo, m.metallic);
            let fres = f0 + (Vec3::ONE - f0) * (1.0 - cos_o).powi(5);
            let spec_p = if m.metallic > 0.5 { 1.0 } else { (fres.max_element() * (1.0 - m.roughness * 0.5)).clamp(0.02, 0.9) * (1.0 - m.metallic) + m.metallic };
            if rng.f() < spec_p {
                // Glossy reflection (roughness perturbs the mirror direction).
                let r = d - n * 2.0 * d.dot(n);
                let rough = m.roughness * m.roughness;
                let nd = (r + rng.sphere() * rough).normalize_or_zero();
                if nd.dot(geo_n) <= 0.0 {
                    break;
                }
                let tint = if m.metallic > 0.5 { m.albedo.lerp(fres, 0.3) } else { fres };
                through *= tint / spec_p;
                // Light highlights on rough surfaces: cheap NEE with a phong-ish lobe.
                if rough > 0.02 {
                    let expo = (2.0 / (rough * rough) - 2.0).clamp(1.0, 2000.0);
                    for l in &self.lights {
                        let lp = l.pos + rng.sphere() * l.radius;
                        let ld = lp - p_off;
                        let dist2 = ld.length_squared();
                        let ldn = ld / dist2.sqrt();
                        let cosl = ldn.dot(n);
                        if cosl <= 0.0 {
                            continue;
                        }
                        let lobe = ldn.dot(r).max(0.0).powf(expo) * (expo + 2.0) / std::f32::consts::TAU;
                        if lobe < 1e-4 || self.intersect(p_off, ldn, dist2.sqrt() - 1e-3, true).is_some() {
                            continue;
                        }
                        col += through * l.intensity * lobe * cosl / dist2;
                    }
                }
                o = p_off;
                d = nd;
            } else {
                let diff = m.albedo * (1.0 - m.metallic) / (1.0 - spec_p);
                // Next-event estimation for point lights (soft shadows via radius).
                for l in &self.lights {
                    let lp = l.pos + rng.sphere() * l.radius;
                    let ld = lp - p_off;
                    let dist2 = ld.length_squared().max(1e-4);
                    let ldn = ld / dist2.sqrt();
                    let cosl = ldn.dot(n);
                    if cosl <= 0.0 {
                        continue;
                    }
                    if self.intersect(p_off, ldn, dist2.sqrt() - 1e-3, true).is_some() {
                        continue;
                    }
                    col += through * diff * l.intensity * (cosl / std::f32::consts::PI / dist2);
                }
                through *= diff;
                o = p_off;
                d = rng.cosine(n);
            }
            // Russian roulette after a few bounces.
            if depth >= 3 {
                let q = through.max_element().clamp(0.05, 0.95);
                if rng.f() > q {
                    break;
                }
                through /= q;
            }
        }
        // Clamp fireflies.
        let mx = col.max_element();
        if mx > 20.0 {
            col * (20.0 / mx)
        } else {
            col
        }
    }

    fn primary(&self, x: f32, y: f32, w: f32, h: f32) -> Vec3 {
        let c = &self.cam;
        let sx = (x / w * 2.0 - 1.0) * c.tan_half_w;
        let sy = (1.0 - y / h * 2.0) * c.tan_half_h;
        (c.fwd + c.right * sx + c.up * sy).normalize()
    }
}

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        let mut r = Rng(seed.wrapping_mul(0x9E3779B97F4A7C15) ^ 0xD1B54A32D192ED03);
        r.next();
        r
    }
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn f(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
    fn sphere(&mut self) -> Vec3 {
        loop {
            let v = vec3(self.f() * 2.0 - 1.0, self.f() * 2.0 - 1.0, self.f() * 2.0 - 1.0);
            if v.length_squared() <= 1.0 {
                return v;
            }
        }
    }
    fn cosine(&mut self, n: Vec3) -> Vec3 {
        let r1 = self.f() * std::f32::consts::TAU;
        let r2 = self.f();
        let r = r2.sqrt();
        let (t, b) = n.any_orthonormal_pair();
        (t * (r1.cos() * r) + b * (r1.sin() * r) + n * (1.0 - r2).sqrt()).normalize()
    }
}

fn aces(x: f32) -> f32 {
    let (a, b, c, d, e) = (2.51, 0.03, 2.43, 0.59, 0.14);
    ((x * (a * x + b)) / (x * (c * x + d) + e)).clamp(0.0, 1.0)
}

fn to_srgb8(v: f32) -> u8 {
    let v = aces(v);
    let s = if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0 + 0.5).clamp(0.0, 255.0) as u8
}

/// A running (or finished) progressive render.
pub struct Job {
    pub width: u32,
    pub height: u32,
    pub samples: u32,
    accum: Vec<Vec3>,
    row_samples: Vec<u32>,
    rx: Receiver<(u32, Vec<Vec3>)>,
    cancel: Arc<AtomicBool>,
    image: Image,
    pub texture: Texture2D,
    dirty: bool,
    rows_done: usize,
    pub started: f64,
    pub finished: Option<f64>,
    /// Where the finished image should be saved automatically (MCP renders).
    pub autosave: Option<std::path::PathBuf>,
    pub saved: Option<std::path::PathBuf>,
}

impl Job {
    pub fn start(scene: PtScene, width: u32, height: u32, samples: u32, bounces: u32) -> Job {
        let width = width.max(8);
        let height = height.max(8);
        let samples = samples.max(1);
        let scene = Arc::new(scene);
        let cancel = Arc::new(AtomicBool::new(false));
        let counter = Arc::new(AtomicUsize::new(0));
        let (tx, rx) = channel();
        let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(1, 16);
        let total = samples as usize * height as usize;
        for _ in 0..threads {
            let scene = scene.clone();
            let cancel = cancel.clone();
            let counter = counter.clone();
            let tx = tx.clone();
            std::thread::spawn(move || loop {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let i = counter.fetch_add(1, Ordering::Relaxed);
                if i >= total {
                    break;
                }
                let pass = (i / height as usize) as u64;
                let y = (i % height as usize) as u32;
                let mut rng = Rng::new(pass * 7_919_993 + y as u64 * 104_729 + 17);
                let mut row = Vec::with_capacity(width as usize);
                for x in 0..width {
                    let (jx, jy) = if pass == 0 { (0.5, 0.5) } else { (rng.f(), rng.f()) };
                    let d = scene.primary(x as f32 + jx, y as f32 + jy, width as f32, height as f32);
                    row.push(scene.trace(scene.cam.pos, d, bounces, &mut rng));
                }
                if tx.send((y, row)).is_err() {
                    break;
                }
            });
        }
        let image = Image::gen_image_color(width as u16, height as u16, Color::new(0.1, 0.1, 0.1, 1.0));
        let texture = Texture2D::from_image(&image);
        texture.set_filter(FilterMode::Linear);
        Job {
            width,
            height,
            samples,
            accum: vec![Vec3::ZERO; (width * height) as usize],
            row_samples: vec![0; height as usize],
            rx,
            cancel,
            image,
            texture,
            dirty: false,
            rows_done: 0,
            started: get_time(),
            finished: None,
            autosave: None,
            saved: None,
        }
    }

    /// Pulls finished rows into the accumulation buffer and refreshes the texture.
    pub fn poll(&mut self) {
        let budget = get_time() + 0.012;
        while let Ok((y, row)) = self.rx.try_recv() {
            let w = self.width as usize;
            let base = y as usize * w;
            for (x, c) in row.into_iter().enumerate() {
                self.accum[base + x] += c;
            }
            self.row_samples[y as usize] += 1;
            let n = self.row_samples[y as usize] as f32;
            for x in 0..w {
                let c = self.accum[base + x] / n;
                let px = (base + x) * 4;
                self.image.bytes[px] = to_srgb8(c.x);
                self.image.bytes[px + 1] = to_srgb8(c.y);
                self.image.bytes[px + 2] = to_srgb8(c.z);
                self.image.bytes[px + 3] = 255;
            }
            self.rows_done += 1;
            self.dirty = true;
            if get_time() > budget {
                break;
            }
        }
        if self.dirty {
            self.texture.update(&self.image);
            self.dirty = false;
        }
        if self.finished.is_none() && self.rows_done >= self.samples as usize * self.height as usize {
            self.finished = Some(get_time());
            if let Some(p) = self.autosave.take() {
                if self.save_png(&p).is_ok() {
                    self.saved = Some(p);
                }
            }
        }
    }

    /// Completed passes (samples per pixel available everywhere).
    pub fn samples_done(&self) -> u32 {
        self.row_samples.iter().copied().min().unwrap_or(0)
    }

    pub fn progress(&self) -> f32 {
        self.rows_done as f32 / (self.samples as f32 * self.height as f32)
    }

    pub fn is_done(&self) -> bool {
        self.finished.is_some()
    }

    pub fn elapsed(&self) -> f64 {
        self.finished.unwrap_or_else(get_time) - self.started
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn png_bytes(&self) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        let img = image::RgbaImage::from_raw(self.width, self.height, self.image.bytes.clone()).ok_or("bad image")?;
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut out), image::ImageOutputFormat::Png)
            .map_err(|e| e.to_string())?;
        Ok(out)
    }

    pub fn save_png(&self, path: &std::path::Path) -> Result<(), String> {
        if let Some(d) = path.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        std::fs::write(path, self.png_bytes()?).map_err(|e| e.to_string())
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bvh_hits_cube() {
        let m = crate::mesh::cube();
        let e = crate::mesh::EvalMesh::build(&m);
        let mut b = SceneBuilder::new();
        let mat = Material { albedo: Vec3::splat(0.8), metallic: 0.0, roughness: 0.5, emission: Vec3::ZERO, tex: None, emit: 0.0 };
        b.add_mesh(&e.pos, &e.tris, None, None, mat);
        let cam = CameraData { pos: vec3(0.0, -5.0, 0.0), fwd: Vec3::Y, right: Vec3::X, up: Vec3::Z, tan_half_w: 0.5, tan_half_h: 0.5 };
        let s = b.build(cam, Vec3::splat(0.2));
        let h = s.intersect(vec3(0.0, -5.0, 0.0), Vec3::Y, f32::MAX, false).expect("hit");
        assert!((h.t - 4.0).abs() < 1e-3, "t = {}", h.t);
        assert!(s.intersect(vec3(0.0, -5.0, 3.0), Vec3::Y, f32::MAX, false).is_none());
        let mut rng = Rng::new(1);
        let c = s.trace(cam.pos, Vec3::Y, 3, &mut rng);
        assert!(c.is_finite());
    }
}

// ---------------------------------------------------------------- app glue

impl crate::app::App {
    /// Flattens the current scene (as seen by the scene camera) for the path tracer.
    pub fn build_pt_scene(&self, width: u32, height: u32) -> Result<PtScene, String> {
        let c = self.scene_camera().ok_or("No camera in scene - add one (Add > Camera)")?;
        let q = c.rotation();
        let fwd = (q * vec3(0.0, 0.0, -1.0)).normalize();
        let up = (q * Vec3::Y).normalize();
        let right = fwd.cross(up).normalize();
        let a = width as f32 / height as f32;
        let lens = c.lens.max(1.0);
        let (tw, th) = if a >= 1.0 { (18.0 / lens, 18.0 / lens / a) } else { (18.0 / lens * a, 18.0 / lens) };
        let cam = CameraData { pos: c.pos, fwd, right, up, tan_half_w: tw, tan_half_h: th };
        let mut b = SceneBuilder::new();
        for o in &self.scene.objects {
            if !o.visible {
                continue;
            }
            if o.kind == crate::scene::Kind::Light {
                let col = color_lin(o.color);
                b.add_light(PointLight { pos: o.pos, intensity: col * (o.energy / (4.0 * std::f32::consts::PI * std::f32::consts::PI)), radius: o.radius.max(0.0) });
                continue;
            }
            let Some(e) = self.eval(o) else { continue };
            let m = o.matrix();
            let nm = m.inverse().transpose();
            let pos: Vec<Vec3> = e.pos.iter().map(|p| m.transform_point3(*p)).collect();
            let nrm: Vec<Vec3> = e.vnormals.iter().map(|n| nm.transform_vector3(*n).normalize_or_zero()).collect();
            let albedo = color_lin(o.color);
            let mut mat = Material { albedo, metallic: o.metallic.clamp(0.0, 1.0), roughness: o.roughness.clamp(0.0, 1.0), emission: albedo * o.emission.max(0.0), tex: None, emit: o.emission.max(0.0) };
            // Painted texture, if it still fits the evaluated mesh.
            let mut uvs = None;
            if let Some(t) = &o.texture {
                let need = e.tri_corners.iter().map(|c| c[0].max(c[1]).max(c[2]) as usize + 1).max().unwrap_or(0);
                if t.sig == e.sig && t.uv.len() >= need && e.tri_corners.len() == e.tris.len() {
                    let uv = |k: u32| vec2(t.uv[k as usize][0], t.uv[k as usize][1]);
                    uvs = Some(e.tri_corners.iter().map(|c| [uv(c[0]), uv(c[1]), uv(c[2])]).collect::<Vec<_>>());
                    mat.tex = Some(b.add_texture(PtTexture { size: t.size, pixels: t.pixels.clone() }));
                }
            }
            b.add_mesh(&pos, &e.tris, if o.smooth { Some(&nrm) } else { None }, uvs.as_deref(), mat);
        }
        let world = color_lin(self.world_color) * self.world_strength;
        Ok(b.build(cam, world))
    }

    /// Starts a path-traced render of the scene camera at the render resolution × percentage.
    pub fn start_path_render(&mut self) -> Result<(u32, u32), String> {
        let pct = self.res_pct.clamp(5.0, 100.0) / 100.0;
        let w = ((self.res.0 * pct).round() as u32).clamp(16, 4096);
        let h = ((self.res.1 * pct).round() as u32).clamp(16, 4096);
        let sc = self.build_pt_scene(w, h)?;
        self.pt_job = Some(Job::start(sc, w, h, self.pt_samples, self.pt_bounces));
        Ok((w, h))
    }
}
