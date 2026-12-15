//! Particle effects (VFX): impact bursts, trails and continuous emitters.
//!
//! Particles live in world space and are drawn inside the 3D pass as textured,
//! camera-facing quads, so objects hide the particles behind them. Glowing particles
//! (fire, sparks, magic) use additive blending; smoke, dust, water and confetti use
//! alpha blending, sorted back to front. Every particle uses a procedurally painted
//! sprite (soft dots, smoke puffs, flames, flares, rings, bubbles, streaks, shards,
//! hearts), a three-stop colour ramp, size growth, drag, turbulence and gravity.
//! Big effects also flash dynamic point lights (which light up nearby objects),
//! leave scorch marks and shake the camera.

use crate::app::{App, RenderView};
use crate::physics::{named_enum, ImpactFx, TrailFx};
use macroquad::prelude::*;
use macroquad::miniquad::{BlendFactor, BlendState, BlendValue, Comparison, Equation, PipelineParams};
use macroquad::material::{gl_use_default_material, gl_use_material, load_material, Material, MaterialParams};
use serde::{Deserialize, Serialize};

named_enum!(
    /// Continuous effects for the Emitter behaviour (campfires, fountains...).
    Emit { Campfire => "Campfire", Torch => "Torch", Smoke => "Smoke", Steam => "Steam", Fountain => "Fountain", Sparkles => "Sparkles", Magic => "Magic Portal", Fireflies => "Fireflies", Snow => "Snow", Rain => "Rain" }
);

/// Sprite cells in the atlas (4 × 3 cells of 128 px).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
enum Cell {
    Soft = 0,
    SmokeA = 1,
    SmokeB = 2,
    SmokeC = 3,
    Flame = 4,
    Flare = 5,
    Ring = 6,
    Bubble = 7,
    Streak = 8,
    Square = 9,
    Shard = 10,
    Heart = 11,
}

const CELL: u32 = 128;
const COLS: u32 = 4;
const ROWS: u32 = 3;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Blend {
    Alpha,
    Add,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Orient {
    /// Faces the camera.
    Bill,
    /// Stretched along its velocity.
    Streak,
    /// Lies flat on a surface with this normal.
    Flat(Vec3),
    /// A fixed line segment from `pos` to `pos + seg` (lightning).
    Seg(Vec3),
}

#[derive(Clone, Copy, Debug)]
struct Particle {
    pos: Vec3,
    vel: Vec3,
    life: f32,
    max: f32,
    /// Seconds before it appears.
    delay: f32,
    size: f32,
    /// Size change per second.
    grow: f32,
    /// Streaks: length per unit of speed.
    stretch: f32,
    /// Colour at birth, half-life and death.
    col: [Color; 3],
    cell: Cell,
    blend: Blend,
    orient: Orient,
    angle: f32,
    spin: f32,
    gravity: f32,
    drag: f32,
    turb: f32,
    /// Floor restitution (0 = passes through the floor, < 0 = dies with a ripple).
    bounce: f32,
    /// Seconds to fade in.
    fade_in: f32,
    /// Paper-like tumbling (confetti).
    flutter: bool,
    /// Random brightness flicker (lightning, fire).
    flicker: f32,
}

/// A short-lived point light (explosions, fire, magic).
#[derive(Clone, Copy, Debug)]
pub struct FxLight {
    pub pos: Vec3,
    pub col: Color,
    pub power: f32,
    pub life: f32,
    pub max: f32,
}

pub struct Fx {
    parts: Vec<Particle>,
    pub lights: Vec<FxLight>,
    /// Camera shake strength (decays).
    pub shake: f32,
    rng: u32,
    dt: f32,
    time: f32,
    hue: f32,
    gpu: std::cell::RefCell<Option<Gpu>>,
    /// Upper bound on live particles.
    pub max: usize,
}

struct Gpu {
    atlas: Texture2D,
    alpha: Material,
    add: Material,
}

fn c(hex: u32, a: f32) -> Color {
    Color::new(((hex >> 16) & 255) as f32 / 255.0, ((hex >> 8) & 255) as f32 / 255.0, (hex & 255) as f32 / 255.0, a)
}

fn fade(col: Color) -> Color {
    Color::new(col.r, col.g, col.b, 0.0)
}

fn ramp(a: u32, b: u32, end: u32, alpha: f32) -> [Color; 3] {
    [c(a, alpha), c(b, alpha * 0.85), c(end, 0.0)]
}

fn hsv(h: f32, s: f32, v: f32, a: f32) -> Color {
    let h = h.rem_euclid(1.0) * 6.0;
    let i = h.floor();
    let f = h - i;
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    let (r, g, b) = match i as i32 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    Color::new(r, g, b, a)
}

fn lerp_col(a: Color, b: Color, t: f32) -> Color {
    Color::new(a.r + (b.r - a.r) * t, a.g + (b.g - a.g) * t, a.b + (b.b - a.b) * t, a.a + (b.a - a.a) * t)
}

/// Two unit vectors spanning the plane with normal `n`.
fn basis(n: Vec3) -> (Vec3, Vec3) {
    let a = if n.z.abs() < 0.9 { Vec3::Z } else { Vec3::X };
    let u = n.cross(a).normalize_or(Vec3::X);
    (u, n.cross(u))
}

impl Default for Fx {
    fn default() -> Self {
        Fx { parts: Vec::new(), lights: Vec::new(), shake: 0.0, rng: 0x9e37_79b9, dt: 1.0 / 60.0, time: 0.0, hue: 0.0, gpu: Default::default(), max: 5000 }
    }
}

// ------------------------------------------------------------------ sprites

/// Smooth value noise in 0..1.
fn vnoise(x: f32, y: f32, seed: u32) -> f32 {
    let h = |ix: i32, iy: i32| -> f32 {
        let mut n = (ix as u32).wrapping_mul(374761393) ^ (iy as u32).wrapping_mul(668265263) ^ seed.wrapping_mul(2246822519);
        n = (n ^ (n >> 13)).wrapping_mul(1274126177);
        (n ^ (n >> 16)) as f32 / u32::MAX as f32
    };
    let (ix, iy) = (x.floor() as i32, y.floor() as i32);
    let (fx, fy) = (x - x.floor(), y - y.floor());
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let a = h(ix, iy) + (h(ix + 1, iy) - h(ix, iy)) * sx;
    let b = h(ix, iy + 1) + (h(ix + 1, iy + 1) - h(ix, iy + 1)) * sx;
    a + (b - a) * sy
}

fn fbm(x: f32, y: f32, seed: u32) -> f32 {
    let (mut v, mut amp, mut f, mut tot) = (0.0, 0.5, 1.0, 0.0);
    for o in 0..4 {
        v += vnoise(x * f, y * f, seed + o) * amp;
        tot += amp;
        amp *= 0.5;
        f *= 2.1;
    }
    v / tot
}

fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Brightness and opacity of a sprite cell at (x, y) in -1..1 (y down).
fn sprite(cell: u32, x: f32, y: f32) -> (f32, f32) {
    let r = (x * x + y * y).sqrt();
    match cell {
        0 => {
            let a = (1.0 - r).max(0.0);
            (1.0, a * a * (3.0 - 2.0 * a))
        }
        1..=3 => {
            // Billowy smoke: a noisy disc, lit from above.
            let n = fbm(x * 2.2 + 5.0 + cell as f32 * 3.1, y * 2.2 + 3.0, cell * 17);
            let edge = 1.0 - smooth(0.3 + n * 0.45, 1.0, r);
            let a = (edge * (0.55 + n * 0.7)).clamp(0.0, 1.0);
            let light = 0.78 + 0.22 * (-y * 0.8 + n * 0.6).clamp(-1.0, 1.0);
            (light, a)
        }
        4 => {
            // Flame: a teardrop pointing up, noisy edge.
            let yy = y * 0.5 + 0.5; // 0 top .. 1 bottom
            let width = (yy.powf(0.6) * 0.85).max(0.02);
            let n = fbm(x * 3.0, y * 3.0 + 7.0, 99);
            let d = (x.abs() / width).min(2.0) + (1.0 - yy) * 0.2;
            let a = (1.0 - smooth(0.4 + n * 0.3, 1.0, d)) * smooth(0.0, 0.25, yy) * (1.0 - smooth(0.85, 1.0, yy));
            (1.0, a.clamp(0.0, 1.0))
        }
        5 => {
            // Lens-flare star: bright core + four soft spikes.
            let core = (-r * r * 18.0).exp();
            let spikes = (-x.abs() * 9.0).exp() * (-y * y * 80.0).exp() + (-y.abs() * 9.0).exp() * (-x * x * 80.0).exp();
            let glow = (1.0 - r).max(0.0).powi(3) * 0.35;
            let edge = 1.0 - smooth(0.85, 1.0, x.abs().max(y.abs()));
            (1.0, ((core + spikes * 0.9 + glow) * edge).min(1.0))
        }
        6 => (1.0, (-((r - 0.78) / 0.09).powi(2)).exp()),
        7 => {
            // Bubble: thin rim, faint fill, highlight.
            let rim = (-((r - 0.86) / 0.07).powi(2)).exp();
            let fill = if r < 0.9 { 0.12 } else { 0.0 };
            let hl = (-((x + 0.35).powi(2) + (y + 0.35).powi(2)) * 40.0).exp();
            (1.0, (rim * 0.9 + fill + hl).min(1.0))
        }
        8 => {
            // Streak: long soft line along x.
            let a = (-(y * y) * 30.0).exp() * (1.0 - x.abs()).max(0.0).powf(0.7);
            (1.0, a)
        }
        9 => {
            let d = x.abs().max(y.abs());
            (1.0, 1.0 - smooth(0.82, 0.95, d))
        }
        10 => {
            // Shard: irregular triangle with a lit edge.
            let inside = y < 0.8 && y > -0.9 + 1.7 * x.abs().powf(1.2) * 0.9;
            let shade = 0.65 + 0.35 * (x * 0.7 - y * 0.5).clamp(-1.0, 1.0);
            (shade, if inside { 1.0 } else { 0.0 })
        }
        _ => {
            // Heart.
            let (hx, hy) = (x * 1.15, -y * 1.15 + 0.25);
            let v = (hx * hx + hy * hy - 0.55).powi(3) - hx * hx * hy * hy * hy;
            let a = 1.0 - smooth(-0.02, 0.02, v);
            (0.8 + 0.2 * (1.0 - r), a)
        }
    }
}

fn build_atlas() -> Image {
    let (w, h) = (CELL * COLS, CELL * ROWS);
    let mut img = Image::gen_image_color(w as u16, h as u16, Color::new(1.0, 1.0, 1.0, 0.0));
    for cell in 0..COLS * ROWS {
        let (ox, oy) = ((cell % COLS) * CELL, (cell / COLS) * CELL);
        for py in 1..CELL - 1 {
            for px in 1..CELL - 1 {
                let x = (px as f32 + 0.5) / CELL as f32 * 2.0 - 1.0;
                let y = (py as f32 + 0.5) / CELL as f32 * 2.0 - 1.0;
                let (l, a) = sprite(cell, x * 1.04, y * 1.04);
                img.set_pixel(ox + px, oy + py, Color::new(l, l, l, a.clamp(0.0, 1.0)));
            }
        }
    }
    img
}

const VS: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
varying lowp vec2 uv;
varying lowp vec4 color;
uniform mat4 Model;
uniform mat4 Projection;
void main() {
    gl_Position = Projection * Model * vec4(position, 1);
    color = color0 / 255.0;
    uv = texcoord;
}"#;

const FS: &str = r#"#version 100
varying lowp vec2 uv;
varying lowp vec4 color;
uniform sampler2D Texture;
void main() {
    gl_FragColor = color * texture2D(Texture, uv);
}"#;

fn material(add: bool) -> Option<Material> {
    let blend = if add {
        BlendState::new(Equation::Add, BlendFactor::Value(BlendValue::SourceAlpha), BlendFactor::One)
    } else {
        BlendState::new(Equation::Add, BlendFactor::Value(BlendValue::SourceAlpha), BlendFactor::OneMinusValue(BlendValue::SourceAlpha))
    };
    load_material(
        ShaderSource::Glsl { vertex: VS, fragment: FS },
        MaterialParams {
            pipeline_params: PipelineParams {
                depth_test: Comparison::LessOrEqual,
                depth_write: false,
                color_blend: Some(blend),
                alpha_blend: Some(BlendState::new(Equation::Add, BlendFactor::Zero, BlendFactor::One)),
                ..Default::default()
            },
            uniforms: vec![],
            textures: vec![],
        },
    )
    .map_err(|e| eprintln!("fx material: {e:?}"))
    .ok()
}

impl Fx {
    pub fn clear(&mut self) {
        self.parts.clear();
        self.lights.clear();
        self.shake = 0.0;
    }

    pub fn count(&self) -> usize {
        self.parts.len()
    }

    fn rand(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        (x >> 8) as f32 / (1u32 << 24) as f32
    }

    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.rand()
    }

    fn unit(&mut self) -> Vec3 {
        loop {
            let v = vec3(self.range(-1.0, 1.0), self.range(-1.0, 1.0), self.range(-1.0, 1.0));
            let l = v.length_squared();
            if l > 1e-4 && l <= 1.0 {
                return v / l.sqrt();
            }
        }
    }

    /// A random direction in the hemisphere around `n`, biased towards it by `bias`.
    fn hemi(&mut self, n: Vec3, bias: f32) -> Vec3 {
        let mut d = self.unit();
        if d.dot(n) < 0.0 {
            d = -d;
        }
        (d + n * bias).normalize_or_zero()
    }

    fn smoke_cell(&mut self) -> Cell {
        match (self.rand() * 3.0) as u32 {
            0 => Cell::SmokeA,
            1 => Cell::SmokeB,
            _ => Cell::SmokeC,
        }
    }

    fn push(&mut self, p: Particle) {
        if self.parts.len() < self.max {
            self.parts.push(p);
        }
    }

    fn p(pos: Vec3, cell: Cell, blend: Blend, col: [Color; 3], life: f32, size: f32) -> Particle {
        Particle {
            pos,
            vel: Vec3::ZERO,
            life,
            max: life,
            delay: 0.0,
            size,
            grow: 0.0,
            stretch: 0.0,
            col,
            cell,
            blend,
            orient: Orient::Bill,
            angle: 0.0,
            spin: 0.0,
            gravity: 0.0,
            drag: 0.0,
            turb: 0.0,
            bounce: 0.0,
            fade_in: 0.0,
            flutter: false,
            flicker: 0.0,
        }
    }

    /// Adds a point light that fades over `life` seconds.
    pub fn light(&mut self, pos: Vec3, col: Color, power: f32, life: f32) {
        if self.lights.len() >= 12 {
            // Replace the weakest.
            let weakest = self
                .lights
                .iter()
                .enumerate()
                .min_by(|a, b| (a.1.power * a.1.life / a.1.max).partial_cmp(&(b.1.power * b.1.life / b.1.max)).unwrap_or(std::cmp::Ordering::Equal))
                .map(|(i, _)| i);
            if let Some(i) = weakest {
                self.lights.swap_remove(i);
            }
        }
        self.lights.push(FxLight { pos, col, power, life, max: life });
    }

    fn flash(&mut self, pos: Vec3, col: u32, size: f32, life: f32) {
        let mut p = Self::p(pos, Cell::Soft, Blend::Add, [c(col, 1.0), c(col, 0.6), c(col, 0.0)], life, size);
        p.grow = size * 2.5;
        self.push(p);
    }

    fn ring(&mut self, pos: Vec3, n: Vec3, size: f32, col: Color, blend: Blend, delay: f32) {
        let mut p = Self::p(pos + n * 0.02, Cell::Ring, blend, [col, Color::new(col.r, col.g, col.b, col.a * 0.6), fade(col)], 0.5, size * 0.25);
        p.grow = size * 3.2;
        p.orient = Orient::Flat(n);
        p.delay = delay;
        self.push(p);
    }

    fn sparks(&mut self, pos: Vec3, n: Vec3, count: usize, speed: f32, spread: f32) {
        for _ in 0..count {
            let d = self.hemi(n, spread);
            let mut p = Self::p(pos, Cell::Streak, Blend::Add, ramp(0xfffbe0, 0xffb030, 0xff2000, 1.0), self.range(0.3, 0.75), self.range(0.018, 0.035));
            p.vel = d * self.range(0.5, 1.0) * speed;
            p.orient = Orient::Streak;
            p.stretch = 0.045;
            p.gravity = 9.8;
            p.drag = 0.7;
            p.bounce = 0.35;
            self.push(p);
        }
    }

    fn lightning(&mut self, from: Vec3, dir: Vec3, len: f32, width: f32) {
        let segs = 7;
        let step = len / segs as f32;
        let dir = dir.normalize_or(Vec3::Z);
        let (u, v) = basis(dir);
        let mut a = from;
        let life = self.range(0.12, 0.22);
        for i in 0..segs {
            let jit = (u * self.range(-1.0, 1.0) + v * self.range(-1.0, 1.0)) * step * 0.55;
            let b = a + dir * step + jit;
            let w = width * (1.0 - i as f32 / segs as f32 * 0.6);
            for (size, col) in [(w * 3.5, c(0x5a9bff, 0.55)), (w, c(0xf2f8ff, 1.0))] {
                let mut p = Self::p(a, Cell::Streak, Blend::Add, [col, col, fade(col)], life, size);
                p.orient = Orient::Seg(b - a);
                p.flicker = 0.6;
                self.push(p);
            }
            // Occasional fork.
            if i > 1 && i < segs - 2 && self.rand() < 0.25 {
                let fd = (dir + u * self.range(-1.2, 1.2) + v * self.range(-1.2, 1.2)).normalize_or_zero();
                let fb = b + fd * step * 1.2;
                let col = c(0xbcd8ff, 0.8);
                let mut p = Self::p(b, Cell::Streak, Blend::Add, [col, col, fade(col)], life * 0.8, w * 0.7);
                p.orient = Orient::Seg(fb - b);
                p.flicker = 0.6;
                self.push(p);
            }
            a = b;
        }
    }

    /// A burst where something hit something.
    pub fn impact(&mut self, kind: ImpactFx, pos: Vec3, n: Vec3, speed: f32) {
        let k = (speed / 5.0).clamp(0.3, 2.5);
        let n = n.normalize_or(Vec3::Z);
        match kind {
            ImpactFx::None => {}
            ImpactFx::Dust => {
                for _ in 0..(8.0 + 10.0 * k) as usize {
                    let d = self.hemi(n, 0.15);
                    let t = (d - n * d.dot(n)).normalize_or_zero();
                    let sh = self.range(-0.06, 0.08);
                    let col = Color::new(0.66 + sh, 0.6 + sh, 0.5 + sh, 0.55);
                    let cell = self.smoke_cell();
                    let mut p = Self::p(pos + t * self.range(0.0, 0.15), cell, Blend::Alpha, [col, Color::new(col.r, col.g, col.b, 0.35), fade(col)], self.range(0.7, 1.4), self.range(0.08, 0.16) * k.sqrt());
                    p.vel = t * self.range(0.8, 2.4) * k + n * self.range(0.2, 0.9);
                    p.grow = 0.45 * k.sqrt();
                    p.drag = 3.0;
                    p.gravity = -0.25;
                    p.turb = 0.6;
                    p.angle = self.range(0.0, 6.28);
                    p.spin = self.range(-1.0, 1.0);
                    p.fade_in = 0.06;
                    self.push(p);
                }
                // Pebbles.
                for _ in 0..(4.0 + 6.0 * k) as usize {
                    let d = self.hemi(n, 0.8);
                    let g = self.range(0.3, 0.5);
                    let col = Color::new(g * 1.1, g, g * 0.85, 1.0);
                    let mut p = Self::p(pos, Cell::Shard, Blend::Alpha, [col, col, fade(col)], self.range(0.6, 1.0), self.range(0.02, 0.04));
                    p.vel = d * self.range(1.5, 3.5) * k.sqrt();
                    p.gravity = 9.8;
                    p.bounce = 0.3;
                    p.spin = self.range(-10.0, 10.0);
                    self.push(p);
                }
                self.ring(pos, n, 0.4 * k, Color::new(0.85, 0.78, 0.66, 0.45), Blend::Alpha, 0.0);
            }
            ImpactFx::Sparks => {
                self.sparks(pos, n, (18.0 + 18.0 * k) as usize, 7.5 * k.sqrt(), 0.5);
                self.flash(pos + n * 0.05, 0xffd890, 0.25 * k.sqrt(), 0.1);
                for _ in 0..(4.0 * k) as usize + 2 {
                    let d = self.hemi(n, 0.6);
                    let mut p = Self::p(pos, Cell::Soft, Blend::Add, ramp(0xffe8a0, 0xff7020, 0x801000, 1.0), self.range(0.5, 1.0), self.range(0.025, 0.045));
                    p.vel = d * self.range(1.0, 2.5);
                    p.gravity = 4.0;
                    p.drag = 1.0;
                    p.bounce = 0.4;
                    self.push(p);
                }
                self.light(pos + n * 0.2, c(0xffb050, 1.0), 2.5 * k.sqrt(), 0.18);
            }
            ImpactFx::Confetti => {
                const PAL: [u32; 8] = [0xff4d6d, 0xffd23f, 0x3bceac, 0x4d96ff, 0xb983ff, 0xff8c42, 0x6bff6b, 0xffffff];
                for i in 0..(28.0 + 24.0 * k) as usize {
                    let d = self.hemi(n, 0.9);
                    let col = c(PAL[i % PAL.len()], 1.0);
                    let cell = if i % 5 == 0 { Cell::Streak } else { Cell::Square };
                    let mut p = Self::p(pos, cell, Blend::Alpha, [col, col, fade(col)], self.range(1.4, 2.6), self.range(0.035, 0.06));
                    p.vel = d * self.range(2.5, 6.0) * k.sqrt();
                    p.gravity = 3.2;
                    p.drag = 1.8;
                    p.turb = 1.5;
                    p.spin = self.range(-10.0, 10.0);
                    p.angle = self.range(0.0, 6.28);
                    p.flutter = true;
                    p.bounce = 0.1;
                    self.push(p);
                }
                for _ in 0..8 {
                    let d = self.hemi(n, 0.5);
                    let mut p = Self::p(pos, Cell::Flare, Blend::Add, ramp(0xffffff, 0xfff0a0, 0xffa0ff, 1.0), self.range(0.3, 0.6), self.range(0.06, 0.12));
                    p.vel = d * self.range(1.0, 3.0);
                    p.drag = 2.0;
                    p.spin = self.range(-3.0, 3.0);
                    self.push(p);
                }
                self.flash(pos, 0xffffff, 0.2, 0.08);
            }
            ImpactFx::Stars => {
                for _ in 0..(6.0 + 5.0 * k) as usize {
                    let d = self.hemi(n, 1.2);
                    let mut p = Self::p(pos, Cell::Flare, Blend::Add, ramp(0xffffe0, 0xffd040, 0xff8000, 1.0), self.range(0.6, 1.1), self.range(0.12, 0.22));
                    p.vel = d * self.range(1.5, 3.8) * k.sqrt();
                    p.gravity = 2.5;
                    p.drag = 1.4;
                    p.spin = self.range(-5.0, 5.0);
                    p.angle = self.range(0.0, 6.28);
                    self.push(p);
                }
                for _ in 0..10 {
                    let d = self.hemi(n, 0.3);
                    let mut p = Self::p(pos, Cell::Soft, Blend::Add, ramp(0xffffff, 0xfff4b0, 0xffc040, 1.0), self.range(0.3, 0.6), 0.03);
                    p.vel = d * self.range(2.0, 4.5);
                    p.drag = 2.5;
                    self.push(p);
                }
                self.ring(pos, n, 0.35 * k, c(0xfff1a8, 0.8), Blend::Add, 0.0);
                self.light(pos + n * 0.2, c(0xffe080, 1.0), 1.2, 0.25);
            }
            ImpactFx::Splash => {
                for _ in 0..(22.0 + 18.0 * k) as usize {
                    let d = self.hemi(n, 0.9);
                    let mut p = Self::p(pos, Cell::Streak, Blend::Alpha, [c(0xd8f6ff, 0.95), c(0x7fd0ff, 0.8), c(0x2a7fff, 0.0)], self.range(0.5, 1.0), self.range(0.02, 0.04));
                    p.vel = d * self.range(1.8, 5.0) * k.sqrt();
                    p.orient = Orient::Streak;
                    p.stretch = 0.03;
                    p.gravity = 9.8;
                    p.drag = 0.3;
                    p.bounce = 0.15;
                    self.push(p);
                }
                for _ in 0..8 {
                    let d = self.hemi(n, 0.4);
                    let mut p = Self::p(pos, Cell::SmokeB, Blend::Alpha, [c(0xe8fbff, 0.35), c(0xc0ecff, 0.2), c(0xc0ecff, 0.0)], self.range(0.5, 0.9), self.range(0.08, 0.14));
                    p.vel = d * self.range(0.6, 1.4);
                    p.grow = 0.5;
                    p.drag = 2.5;
                    self.push(p);
                }
                for i in 0..3 {
                    self.ring(pos, n, (0.35 + 0.2 * i as f32) * k, c(0xbdeeff, 0.7), Blend::Alpha, i as f32 * 0.12);
                }
            }
            ImpactFx::Explosion => self.explosion(pos, k.max(1.0)),
            ImpactFx::Magic => {
                for i in 0..(26.0 + 14.0 * k) as usize {
                    let a = i as f32 * 0.9;
                    let r = self.range(0.1, 0.5);
                    let off = vec3(a.cos(), a.sin(), 0.0) * r;
                    let col = if i % 2 == 0 { ramp(0xffffff, 0xc070ff, 0x4020ff, 1.0) } else { ramp(0xffffff, 0x60f0ff, 0x2060ff, 1.0) };
                    let mut p = Self::p(pos + off, Cell::Soft, Blend::Add, col, self.range(0.7, 1.4), self.range(0.04, 0.08));
                    // Swirl around the up axis while rising.
                    p.vel = vec3(-a.sin(), a.cos(), 0.0) * self.range(1.5, 3.0) + Vec3::Z * self.range(0.8, 2.5);
                    p.drag = 1.2;
                    p.turb = 2.5;
                    p.gravity = -0.6;
                    self.push(p);
                }
                for _ in 0..6 {
                    let d = self.hemi(n, 1.0);
                    let mut p = Self::p(pos, Cell::Flare, Blend::Add, ramp(0xffffff, 0xd8a0ff, 0x8040ff, 1.0), self.range(0.5, 0.9), self.range(0.1, 0.2));
                    p.vel = d * self.range(0.8, 2.0);
                    p.drag = 1.5;
                    p.spin = self.range(-4.0, 4.0);
                    self.push(p);
                }
                self.ring(pos, n, 0.6 * k, c(0xc080ff, 0.9), Blend::Add, 0.0);
                self.ring(pos, n, 0.4 * k, c(0x60e0ff, 0.8), Blend::Add, 0.1);
                self.flash(pos, 0xc0a0ff, 0.35, 0.15);
                self.light(pos + n * 0.3, c(0xa070ff, 1.0), 2.5, 0.6);
            }
            ImpactFx::Electric => {
                let bolts = 3 + (k * 2.0) as usize;
                for _ in 0..bolts {
                    let d = self.hemi(n, 0.5);
                    let len = self.range(0.5, 1.2) * k.sqrt();
                    self.lightning(pos, d, len, 0.03);
                }
                self.sparks(pos, n, 14, 6.0, 0.3);
                self.flash(pos, 0xc8e0ff, 0.4, 0.12);
                self.light(pos + n * 0.3, c(0x80b0ff, 1.0), 3.5, 0.25);
            }
            ImpactFx::Hearts => {
                const PAL: [u32; 4] = [0xff4d8d, 0xff7aa8, 0xff2d55, 0xffb0cc];
                for i in 0..(7.0 + 5.0 * k) as usize {
                    let d = self.hemi(n, 1.4);
                    let col = c(PAL[i % 4], 1.0);
                    let mut p = Self::p(pos, Cell::Heart, Blend::Alpha, [col, col, fade(col)], self.range(1.0, 1.8), self.range(0.08, 0.15));
                    p.vel = d * self.range(1.0, 2.6);
                    p.gravity = -1.2;
                    p.drag = 2.0;
                    p.turb = 1.2;
                    p.grow = 0.05;
                    self.push(p);
                }
                for _ in 0..6 {
                    let d = self.hemi(n, 0.6);
                    let mut p = Self::p(pos, Cell::Flare, Blend::Add, ramp(0xffffff, 0xffa0c0, 0xff4080, 1.0), self.range(0.3, 0.6), 0.08);
                    p.vel = d * 2.5;
                    p.drag = 2.0;
                    self.push(p);
                }
            }
            ImpactFx::Poof => {
                for _ in 0..(14.0 + 8.0 * k) as usize {
                    let d = self.unit();
                    let g = self.range(0.78, 0.95);
                    let col = Color::new(g, g, g, 0.8);
                    let cell = self.smoke_cell();
                    let mut p = Self::p(pos + d * 0.1, cell, Blend::Alpha, [col, Color::new(g, g, g, 0.5), fade(col)], self.range(0.6, 1.1), self.range(0.12, 0.22) * k.sqrt());
                    p.vel = d * self.range(1.5, 3.5) * k.sqrt();
                    p.drag = 4.0;
                    p.grow = 0.6;
                    p.angle = self.range(0.0, 6.28);
                    p.spin = self.range(-2.0, 2.0);
                    p.fade_in = 0.04;
                    self.push(p);
                }
            }
        }
    }

    /// Flash, fireball, smoke column, debris, embers, shockwave, scorch mark, light and shake.
    pub fn explosion(&mut self, pos: Vec3, k: f32) {
        let s = k.sqrt();
        self.flash(pos, 0xfff8e0, 1.2 * s, 0.14);
        // Fireball.
        for _ in 0..(40.0 * s) as usize {
            let d = self.unit();
            let cell = if self.rand() < 0.5 { Cell::Flame } else { Cell::Soft };
            let mut p = Self::p(pos + d * 0.15, cell, Blend::Add, [c(0xfffbe8, 1.0), c(0xff9a20, 0.9), c(0x8a1000, 0.0)], self.range(0.45, 0.95), self.range(0.25, 0.45) * s);
            p.vel = (d + Vec3::Z * 0.35) * self.range(2.5, 7.5) * s;
            p.drag = 4.0;
            p.grow = 1.1 * s;
            p.gravity = -2.0;
            p.turb = 2.0;
            p.angle = self.range(0.0, 6.28);
            p.spin = self.range(-2.0, 2.0);
            p.flicker = 0.15;
            self.push(p);
        }
        // Smoke column (appears as the fire dies).
        for _ in 0..(34.0 * s) as usize {
            let d = self.unit();
            let g = self.range(0.12, 0.26);
            let col = Color::new(g * 1.05, g, g * 0.95, 0.75);
            let cell = self.smoke_cell();
            let mut p = Self::p(pos + d * 0.3, cell, Blend::Alpha, [col, Color::new(g + 0.1, g + 0.1, g + 0.1, 0.55), Color::new(0.4, 0.4, 0.4, 0.0)], self.range(2.2, 4.0), self.range(0.3, 0.5) * s);
            p.vel = (d * 0.8 + Vec3::Z * self.range(0.6, 1.6)) * self.range(1.0, 3.0) * s;
            p.drag = 1.6;
            p.grow = 0.7 * s;
            p.gravity = -0.9;
            p.turb = 0.8;
            p.delay = self.range(0.05, 0.3);
            p.fade_in = 0.25;
            p.angle = self.range(0.0, 6.28);
            p.spin = self.range(-0.6, 0.6);
            self.push(p);
        }
        // Hot debris and shards.
        self.sparks(pos, Vec3::Z, (45.0 * s) as usize, 13.0 * s, 0.35);
        for _ in 0..(16.0 * s) as usize {
            let d = self.hemi(Vec3::Z, 0.4);
            let g = self.range(0.15, 0.3);
            let col = Color::new(g, g * 0.9, g * 0.85, 1.0);
            let mut p = Self::p(pos, Cell::Shard, Blend::Alpha, [col, col, fade(col)], self.range(1.2, 2.2), self.range(0.05, 0.11) * s);
            p.vel = d * self.range(4.0, 10.0) * s;
            p.gravity = 9.8;
            p.drag = 0.4;
            p.bounce = 0.3;
            p.spin = self.range(-14.0, 14.0);
            self.push(p);
        }
        // Embers drifting up.
        for _ in 0..(30.0 * s) as usize {
            let d = self.unit();
            let mut p = Self::p(pos + d * 0.4, Cell::Soft, Blend::Add, ramp(0xffe0a0, 0xff6a10, 0x600000, 1.0), self.range(1.5, 3.0), self.range(0.025, 0.05));
            p.vel = d * self.range(0.5, 2.5) + Vec3::Z * self.range(1.0, 2.5);
            p.drag = 1.0;
            p.gravity = -0.4;
            p.turb = 3.0;
            p.flicker = 0.4;
            self.push(p);
        }
        // Shockwave on the ground and a scorch mark.
        let ground = vec3(pos.x, pos.y, pos.z.clamp(0.0, 0.4));
        self.ring(ground, Vec3::Z, 2.0 * s, c(0xffd090, 0.9), Blend::Add, 0.0);
        self.ring(ground, Vec3::Z, 1.4 * s, Color::new(0.9, 0.9, 0.9, 0.35), Blend::Alpha, 0.06);
        if pos.z < 1.0 {
            let col = Color::new(0.05, 0.04, 0.03, 0.7);
            let mut p = Self::p(ground + Vec3::Z * 0.01, Cell::SmokeA, Blend::Alpha, [col, col, fade(col)], 9.0, 1.1 * s);
            p.orient = Orient::Flat(Vec3::Z);
            p.angle = self.range(0.0, 6.28);
            p.fade_in = 0.1;
            self.push(p);
        }
        self.light(pos + Vec3::Z * 0.5, c(0xffa040, 1.0), 9.0 * s, 0.9);
        self.shake = (self.shake + 0.35 * s).min(1.0);
    }

    /// Continuous effect following a body (call once per simulated frame).
    pub fn trail(&mut self, kind: TrailFx, pos: Vec3, vel: Vec3, size: f32) {
        let dt = self.dt;
        let rate = match kind {
            TrailFx::None => return,
            TrailFx::Fire => 90.0,
            TrailFx::Smoke => 26.0,
            TrailFx::Sparkles => 24.0,
            TrailFx::Bubbles => 12.0,
            TrailFx::Rainbow => 70.0,
            TrailFx::Magic => 40.0,
            TrailFx::Electric => 8.0,
            TrailFx::Snow => 20.0,
        };
        let s = size.clamp(0.1, 3.0);
        let mut n = rate * dt * s.max(0.4);
        while n > 0.0 {
            if n < 1.0 && self.rand() > n {
                break;
            }
            n -= 1.0;
            let off = self.unit() * s * self.range(0.0, 0.5);
            match kind {
                TrailFx::Fire => {
                    let cell = if self.rand() < 0.6 { Cell::Flame } else { Cell::Soft };
                    let mut p = Self::p(pos + off, cell, Blend::Add, [c(0xfff6c0, 1.0), c(0xff8a1a, 0.85), c(0x901000, 0.0)], self.range(0.3, 0.65), s * self.range(0.55, 0.95));
                    p.vel = -vel * 0.12 + self.unit() * 0.35;
                    p.gravity = -3.5;
                    p.drag = 1.5;
                    p.grow = -0.7 * s;
                    p.turb = 1.5;
                    p.flicker = 0.2;
                    self.push(p);
                    if self.rand() < 0.3 {
                        let g = self.range(0.15, 0.25);
                        let col = Color::new(g, g, g, 0.45);
                        let cell = self.smoke_cell();
                        let mut q = Self::p(pos + off + Vec3::Z * s * 0.3, cell, Blend::Alpha, [col, Color::new(g + 0.1, g + 0.1, g + 0.1, 0.3), fade(col)], self.range(0.9, 1.6), s * 0.5);
                        q.vel = -vel * 0.08 + Vec3::Z * 0.6;
                        q.grow = 0.6 * s;
                        q.drag = 1.0;
                        q.delay = 0.25;
                        q.fade_in = 0.2;
                        q.angle = self.range(0.0, 6.28);
                        q.spin = self.range(-1.0, 1.0);
                        self.push(q);
                    }
                    if self.rand() < 0.25 {
                        let mut q = Self::p(pos + off, Cell::Soft, Blend::Add, ramp(0xffe0a0, 0xff6010, 0x500000, 1.0), self.range(0.8, 1.5), 0.03 * s.sqrt());
                        q.vel = self.unit() * 1.2 + Vec3::Z * 1.5;
                        q.turb = 3.0;
                        q.drag = 1.0;
                        q.flicker = 0.4;
                        self.push(q);
                    }
                }
                TrailFx::Smoke => {
                    let g = self.range(0.35, 0.55);
                    let col = Color::new(g, g, g, 0.5);
                    let cell = self.smoke_cell();
                    let mut p = Self::p(pos + off, cell, Blend::Alpha, [col, Color::new(g, g, g, 0.35), fade(col)], self.range(1.2, 2.2), s * self.range(0.4, 0.7));
                    p.vel = -vel * 0.1 + self.unit() * 0.2;
                    p.gravity = -0.8;
                    p.drag = 1.0;
                    p.grow = 0.5 * s;
                    p.turb = 0.6;
                    p.fade_in = 0.15;
                    p.angle = self.range(0.0, 6.28);
                    p.spin = self.range(-0.8, 0.8);
                    self.push(p);
                }
                TrailFx::Sparkles => {
                    let mut p = Self::p(pos + off * 2.0, Cell::Flare, Blend::Add, ramp(0xffffff, 0xc0f0ff, 0x60a0ff, 1.0), self.range(0.4, 0.8), s * self.range(0.1, 0.2));
                    p.vel = self.unit() * 0.3;
                    p.spin = self.range(-4.0, 4.0);
                    p.angle = self.range(0.0, 6.28);
                    p.flicker = 0.3;
                    self.push(p);
                }
                TrailFx::Bubbles => {
                    let mut p = Self::p(pos + off * 1.5, Cell::Bubble, Blend::Alpha, [c(0xe0faff, 0.9), c(0xbff0ff, 0.8), c(0xbff0ff, 0.0)], self.range(1.2, 2.2), s * self.range(0.07, 0.16));
                    p.vel = self.unit() * 0.2;
                    p.gravity = -1.2;
                    p.drag = 1.5;
                    p.turb = 1.0;
                    self.push(p);
                }
                TrailFx::Rainbow => {
                    self.hue = (self.hue + dt * 0.6).rem_euclid(1.0);
                    let col = hsv(self.hue, 0.8, 1.0, 0.9);
                    let mut p = Self::p(pos + off * 0.3, Cell::Soft, Blend::Add, [col, col, fade(col)], 0.8, s * 0.45);
                    p.grow = -0.45 * s;
                    self.push(p);
                }
                TrailFx::Magic => {
                    let a = self.time * 9.0 + self.rand() * 0.5;
                    let o = vec3(a.cos(), a.sin(), 0.0) * s * 0.6;
                    let col = if self.rand() < 0.5 { ramp(0xffffff, 0xc070ff, 0x4020ff, 1.0) } else { ramp(0xffffff, 0x60f0ff, 0x2060ff, 1.0) };
                    let mut p = Self::p(pos + o, Cell::Soft, Blend::Add, col, self.range(0.5, 1.0), s * 0.12);
                    p.vel = -vel * 0.1 + Vec3::Z * 0.6;
                    p.turb = 2.0;
                    p.drag = 1.0;
                    self.push(p);
                }
                TrailFx::Electric => {
                    let d = self.unit();
                    let dir = self.unit();
                    let len = s * self.range(0.4, 0.9);
                    self.lightning(pos + d * s * 0.4, dir, len, 0.02);
                    self.light(pos, c(0x80b0ff, 1.0), 1.0, 0.1);
                }
                TrailFx::Snow => {
                    let mut p = Self::p(pos + off * 1.5, Cell::Soft, Blend::Alpha, [c(0xffffff, 0.95), c(0xf0f8ff, 0.9), c(0xf0f8ff, 0.0)], self.range(1.0, 2.0), s * self.range(0.03, 0.06));
                    p.vel = -vel * 0.1;
                    p.gravity = 0.8;
                    p.drag = 2.0;
                    p.turb = 1.5;
                    self.push(p);
                }
                TrailFx::None => {}
            }
        }
        if kind == TrailFx::Fire {
            self.light(pos, c(0xff8a30, 1.0), 1.6 * s.sqrt(), 0.06);
        } else if kind == TrailFx::Magic {
            self.light(pos, c(0xa070ff, 1.0), 0.8, 0.06);
        }
    }

    /// A continuous emitter at `pos` (size ≈ radius in metres); call every frame.
    pub fn emit(&mut self, kind: Emit, pos: Vec3, size: f32, rate_scale: f32) {
        let dt = self.dt;
        let s = size.clamp(0.05, 10.0);
        let rate = match kind {
            Emit::Campfire => 70.0,
            Emit::Torch => 45.0,
            Emit::Smoke => 14.0,
            Emit::Steam => 18.0,
            Emit::Fountain => 90.0,
            Emit::Sparkles => 18.0,
            Emit::Magic => 50.0,
            Emit::Fireflies => 3.0,
            Emit::Snow => 50.0,
            Emit::Rain => 160.0,
        } * rate_scale.clamp(0.0, 5.0)
            * if matches!(kind, Emit::Snow | Emit::Rain) { s.max(0.3) } else { 1.0 };
        let mut n = rate * dt;
        while n > 0.0 {
            if n < 1.0 && self.rand() > n {
                break;
            }
            n -= 1.0;
            match kind {
                Emit::Campfire | Emit::Torch => {
                    let w = if kind == Emit::Torch { 0.35 } else { 1.0 };
                    let off = vec3(self.range(-1.0, 1.0), self.range(-1.0, 1.0), 0.0) * s * 0.35 * w;
                    let cell = if self.rand() < 0.65 { Cell::Flame } else { Cell::Soft };
                    let mut p = Self::p(pos + off, cell, Blend::Add, [c(0xfff6c0, 1.0), c(0xff8a1a, 0.85), c(0x901000, 0.0)], self.range(0.4, 0.8), s * self.range(0.35, 0.6) * w.sqrt());
                    p.vel = Vec3::Z * self.range(0.8, 1.6) * s.sqrt() - off * 1.2;
                    p.grow = -0.4 * s * w;
                    p.turb = 1.5;
                    p.drag = 0.8;
                    p.flicker = 0.2;
                    self.push(p);
                    if self.rand() < 0.18 {
                        let g = self.range(0.18, 0.3);
                        let col = Color::new(g, g, g, 0.4);
                        let cell = self.smoke_cell();
                        let mut q = Self::p(pos + off + Vec3::Z * s * 0.6, cell, Blend::Alpha, [col, Color::new(g + 0.15, g + 0.15, g + 0.15, 0.25), fade(col)], self.range(2.0, 3.5), s * 0.3);
                        q.vel = Vec3::Z * self.range(0.5, 0.9);
                        q.grow = 0.35 * s;
                        q.turb = 0.7;
                        q.delay = 0.3;
                        q.fade_in = 0.4;
                        q.angle = self.range(0.0, 6.28);
                        q.spin = self.range(-0.6, 0.6);
                        self.push(q);
                    }
                    if self.rand() < 0.2 {
                        let mut q = Self::p(pos + off, Cell::Soft, Blend::Add, ramp(0xffe0a0, 0xff6010, 0x500000, 1.0), self.range(1.0, 2.0), 0.025 * s.sqrt());
                        q.vel = vec3(self.range(-0.3, 0.3), self.range(-0.3, 0.3), self.range(1.2, 2.4));
                        q.turb = 3.0;
                        q.drag = 0.6;
                        q.flicker = 0.5;
                        self.push(q);
                    }
                }
                Emit::Smoke | Emit::Steam => {
                    let steam = kind == Emit::Steam;
                    let g = if steam { self.range(0.88, 0.98) } else { self.range(0.25, 0.45) };
                    let col = Color::new(g, g, g, if steam { 0.35 } else { 0.55 });
                    let cell = self.smoke_cell();
                    let off = vec3(self.range(-1.0, 1.0), self.range(-1.0, 1.0), 0.0) * s * 0.25;
                    let mut p = Self::p(pos + off, cell, Blend::Alpha, [col, Color::new(g, g, g, col.a * 0.6), fade(col)], self.range(2.5, 4.0), s * 0.35);
                    p.vel = Vec3::Z * self.range(0.6, 1.2) * if steam { 1.5 } else { 1.0 };
                    p.grow = 0.4 * s;
                    p.turb = 0.8;
                    p.fade_in = 0.4;
                    p.angle = self.range(0.0, 6.28);
                    p.spin = self.range(-0.5, 0.5);
                    self.push(p);
                }
                Emit::Fountain => {
                    let d = (Vec3::Z + vec3(self.range(-0.25, 0.25), self.range(-0.25, 0.25), 0.0)).normalize();
                    let mut p = Self::p(pos, Cell::Streak, Blend::Alpha, [c(0xe8faff, 0.9), c(0x8fd8ff, 0.8), c(0x4090ff, 0.0)], self.range(1.0, 1.4), s * 0.05);
                    p.vel = d * self.range(4.0, 5.0) * s.sqrt();
                    p.orient = Orient::Streak;
                    p.stretch = 0.03;
                    p.gravity = 9.8;
                    p.bounce = 0.1;
                    self.push(p);
                    if self.rand() < 0.15 {
                        let mut q = Self::p(pos + d * s * 0.5, Cell::SmokeB, Blend::Alpha, [c(0xffffff, 0.2), c(0xe0f6ff, 0.15), c(0xe0f6ff, 0.0)], 1.2, s * 0.25);
                        q.vel = d * 1.5;
                        q.grow = 0.4 * s;
                        q.drag = 1.5;
                        self.push(q);
                    }
                }
                Emit::Sparkles => {
                    let off = self.unit() * s * self.range(0.2, 1.0);
                    let mut p = Self::p(pos + off, Cell::Flare, Blend::Add, ramp(0xffffff, 0xfff0a0, 0xffc040, 1.0), self.range(0.6, 1.2), s * self.range(0.1, 0.2));
                    p.vel = Vec3::Z * 0.2;
                    p.spin = self.range(-2.0, 2.0);
                    p.flicker = 0.3;
                    self.push(p);
                }
                Emit::Magic => {
                    let a = self.rand() * std::f32::consts::TAU;
                    let o = vec3(a.cos(), a.sin(), 0.0) * s;
                    let col = if self.rand() < 0.5 { ramp(0xffffff, 0xc070ff, 0x4020ff, 1.0) } else { ramp(0xffffff, 0x60f0ff, 0x2060ff, 1.0) };
                    let mut p = Self::p(pos + o, Cell::Soft, Blend::Add, col, self.range(0.8, 1.4), s * 0.08);
                    // Orbit inwards and up.
                    p.vel = vec3(-a.sin(), a.cos(), 0.0) * 1.8 * s - o * 0.8 + Vec3::Z * 0.5;
                    p.drag = 0.5;
                    self.push(p);
                }
                Emit::Fireflies => {
                    let off = self.unit() * s;
                    let mut p = Self::p(pos + off, Cell::Soft, Blend::Add, [c(0xeaff80, 0.0), c(0xd8ff60, 1.0), c(0x90ff40, 0.0)], self.range(3.0, 5.0), 0.05);
                    p.vel = self.unit() * 0.2;
                    p.turb = 1.2;
                    p.drag = 0.8;
                    p.flicker = 0.5;
                    self.push(p);
                }
                Emit::Snow => {
                    let off = vec3(self.range(-1.0, 1.0), self.range(-1.0, 1.0), 0.0) * s;
                    let mut p = Self::p(pos + off, Cell::Soft, Blend::Alpha, [c(0xffffff, 0.0), c(0xffffff, 0.95), c(0xf0f8ff, 0.0)], self.range(4.0, 6.0), self.range(0.03, 0.06));
                    p.vel = Vec3::Z * -0.8;
                    p.turb = 1.2;
                    p.drag = 0.5;
                    p.gravity = 0.4;
                    self.push(p);
                }
                Emit::Rain => {
                    let off = vec3(self.range(-1.0, 1.0), self.range(-1.0, 1.0), 0.0) * s;
                    let mut p = Self::p(pos + off, Cell::Streak, Blend::Alpha, [c(0xd0e8ff, 0.55), c(0xb0d0ff, 0.5), c(0xb0d0ff, 0.3)], 1.5, 0.012);
                    p.vel = vec3(0.6, 0.2, -11.0);
                    p.orient = Orient::Streak;
                    p.stretch = 0.03;
                    p.bounce = -1.0; // dies on the floor with a ripple
                    self.push(p);
                }
            }
        }
        match kind {
            Emit::Campfire => {
                let f = 0.85 + 0.15 * (self.time * 13.0).sin() * (self.time * 7.3).cos();
                self.light(pos + Vec3::Z * s * 0.5, c(0xff8a30, 1.0), 3.0 * s.sqrt() * f, 0.05);
            }
            Emit::Torch => self.light(pos + Vec3::Z * s * 0.3, c(0xff9a40, 1.0), 1.4 * s.sqrt(), 0.05),
            Emit::Magic => self.light(pos, c(0x9a70ff, 1.0), 1.5 * s.sqrt(), 0.05),
            _ => {}
        }
    }

    pub fn update(&mut self, dt: f32, floor: bool) {
        self.dt = dt.clamp(1e-4, 0.1);
        let dt = self.dt;
        self.time += dt;
        let t = self.time;
        let mut ripples = Vec::new();
        for p in &mut self.parts {
            if p.delay > 0.0 {
                p.delay -= dt;
                continue;
            }
            if matches!(p.orient, Orient::Seg(_)) {
                p.life -= dt;
                continue;
            }
            p.vel.z -= p.gravity * dt;
            if p.turb > 0.0 {
                let q = p.pos * 1.7;
                let w = vec3((q.y + t * 2.3).sin() + (q.z * 1.3 - t).cos(), (q.z + t * 1.9).sin() + (q.x * 1.1 + t * 0.7).cos(), (q.x + t * 1.7).sin() * 0.6);
                p.vel += w * p.turb * dt;
            }
            p.vel *= (-p.drag * dt).exp();
            p.pos += p.vel * dt;
            if floor && p.bounce != 0.0 && p.pos.z < 0.0 {
                if p.bounce < 0.0 {
                    p.life = 0.0;
                    ripples.push(vec3(p.pos.x, p.pos.y, 0.0));
                    continue;
                }
                p.pos.z = 0.0;
                p.vel.z = -p.vel.z * p.bounce;
                p.vel.x *= 0.6;
                p.vel.y *= 0.6;
                p.spin *= 0.5;
            }
            p.life -= dt;
            p.angle += p.spin * dt;
            p.size = (p.size + p.grow * dt).max(0.0);
        }
        self.parts.retain(|p| p.life > 0.0 && p.size > 0.0);
        for r in ripples.into_iter().take(6) {
            if self.rand() < 0.35 {
                let mut p = Self::p(r + Vec3::Z * 0.01, Cell::Ring, Blend::Alpha, [c(0xd0e8ff, 0.5), c(0xd0e8ff, 0.3), c(0xd0e8ff, 0.0)], 0.35, 0.02);
                p.grow = 0.45;
                p.orient = Orient::Flat(Vec3::Z);
                self.push(p);
            }
        }
        for l in &mut self.lights {
            l.life -= dt;
        }
        self.lights.retain(|l| l.life > 0.0);
        self.shake = (self.shake - dt * 1.6).max(0.0);
    }

    /// Light falling on a surface point from the effect lights (added to shading).
    pub fn light_at(&self, p: Vec3, n: Vec3) -> Vec3 {
        let mut sum = Vec3::ZERO;
        for l in &self.lights {
            let d = l.pos - p;
            let d2 = d.length_squared().max(0.04);
            let ndl = (n.dot(d) / d2.sqrt()).max(0.0) * 0.8 + 0.2;
            let k = l.power * (l.life / l.max).clamp(0.0, 1.0) * ndl / (1.0 + d2 * 1.5);
            sum += vec3(l.col.r, l.col.g, l.col.b) * k;
        }
        sum
    }

    /// A small random camera offset while shaking.
    pub fn shake_offset(&self) -> Vec3 {
        if self.shake <= 0.0 {
            return Vec3::ZERO;
        }
        let a = self.shake * self.shake * 0.25;
        let t = self.time * 47.0;
        vec3(t.sin() * 0.9 + (t * 1.7).cos() * 0.4, (t * 1.3).cos() * 0.8, (t * 2.1).sin() * 0.6) * a
    }

    /// Draws every particle; call inside the 3D pass (camera already set).
    pub fn draw3d(&self, rv: &RenderView) {
        if self.parts.is_empty() {
            return;
        }
        let mut cell = self.gpu.borrow_mut();
        if cell.is_none() {
            let atlas = Texture2D::from_image(&build_atlas());
            atlas.set_filter(FilterMode::Linear);
            match (material(false), material(true)) {
                (Some(alpha), Some(add)) => *cell = Some(Gpu { atlas, alpha, add }),
                _ => return,
            }
        }
        let gpu = cell.as_ref().unwrap();
        let (right, up, fwd) = (rv.right, rv.up, rv.fwd);
        let mut alpha: Vec<(f32, usize)> = Vec::new();
        let mut add: Vec<usize> = Vec::new();
        for (i, p) in self.parts.iter().enumerate() {
            if p.delay > 0.0 {
                continue;
            }
            let depth = (p.pos - rv.eye).dot(fwd);
            if depth < 0.05 && !rv.ortho {
                continue;
            }
            match p.blend {
                Blend::Alpha => alpha.push((depth, i)),
                Blend::Add => add.push(i),
            }
        }
        alpha.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        let time = self.time;
        let quad = |p: &Particle, verts: &mut Vec<Vertex>, idx: &mut Vec<u16>| {
            let age = 1.0 - (p.life / p.max).clamp(0.0, 1.0);
            let mut col = if age < 0.5 { lerp_col(p.col[0], p.col[1], age * 2.0) } else { lerp_col(p.col[1], p.col[2], (age - 0.5) * 2.0) };
            let since = p.max - p.life;
            if p.fade_in > 0.0 {
                col.a *= (since / p.fade_in).clamp(0.0, 1.0);
            }
            if p.flicker > 0.0 {
                let f = ((p.pos.x * 31.0 + time * 37.0).sin() * (p.pos.y * 17.0 + time * 23.0).cos()) * 0.5 + 0.5;
                col.a *= 1.0 - p.flicker * f;
            }
            if col.a <= 0.003 {
                return;
            }
            let cell = p.cell as u32;
            let (u0, v0) = ((cell % COLS) as f32 / COLS as f32, (cell / COLS) as f32 / ROWS as f32);
            let (du, dv) = (1.0 / COLS as f32, 1.0 / ROWS as f32);
            let s = p.size;
            let (ax, ay, center) = match p.orient {
                Orient::Bill => {
                    let (sa, ca) = p.angle.sin_cos();
                    let mut ax = (right * ca + up * sa) * s;
                    let ay = (-right * sa + up * ca) * s;
                    if p.flutter {
                        ax *= (p.angle * 1.7).cos().abs().max(0.15);
                    }
                    (ax, ay, p.pos)
                }
                Orient::Streak => {
                    let v = p.vel;
                    let vd = if rv.ortho { fwd } else { (p.pos - rv.eye).normalize_or(fwd) };
                    let along = (v - vd * v.dot(vd)).normalize_or(up);
                    let side = along.cross(vd).normalize_or(right);
                    let len = s + v.length() * p.stretch;
                    (along * len, side * s, p.pos - along * len * 0.5)
                }
                Orient::Flat(n) => {
                    let (u, w) = basis(n);
                    let (sa, ca) = p.angle.sin_cos();
                    ((u * ca + w * sa) * s, (-u * sa + w * ca) * s, p.pos)
                }
                Orient::Seg(seg) => {
                    let vd = if rv.ortho { fwd } else { (p.pos - rv.eye).normalize_or(fwd) };
                    let side = seg.cross(vd).normalize_or(right);
                    (seg * 0.5 * 1.15, side * s, p.pos + seg * 0.5)
                }
            };
            let b = verts.len() as u16;
            for (cx, cy) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let pos = center + ax * cx + ay * cy;
                // Image v grows downwards; sprite "up" is -v.
                let uv = vec2(u0 + (cx * 0.5 + 0.5) * du, v0 + (0.5 - cy * 0.5) * dv);
                verts.push(Vertex::new2(pos, uv, col));
            }
            idx.extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
        };
        let flush = |verts: &mut Vec<Vertex>, idx: &mut Vec<u16>, mat: &Material| {
            if idx.is_empty() {
                return;
            }
            gl_use_material(mat);
            let mesh = Mesh { vertices: std::mem::take(verts), indices: std::mem::take(idx), texture: Some(gpu.atlas.clone()) };
            draw_mesh(&mesh);
            gl_use_default_material();
        };
        let (mut verts, mut idx) = (Vec::with_capacity(4096), Vec::with_capacity(6144));
        for (_, i) in &alpha {
            quad(&self.parts[*i], &mut verts, &mut idx);
            if verts.len() >= 4000 {
                flush(&mut verts, &mut idx, &gpu.alpha);
            }
        }
        flush(&mut verts, &mut idx, &gpu.alpha);
        for i in &add {
            quad(&self.parts[*i], &mut verts, &mut idx);
            if verts.len() >= 4000 {
                flush(&mut verts, &mut idx, &gpu.add);
            }
        }
        flush(&mut verts, &mut idx, &gpu.add);
    }
}

impl App {
    pub fn fx_update(&mut self, dt: f32) {
        let floor = self.phys_world.floor;
        self.fx.max = if self.mobile { 2500 } else { 6000 };
        self.fx.update(dt, floor);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_effect_spawns_and_dies() {
        let mut fx = Fx::default();
        for k in ImpactFx::ALL {
            fx.impact(*k, Vec3::Z, Vec3::Z, 6.0);
        }
        for k in TrailFx::ALL {
            for _ in 0..30 {
                fx.trail(*k, Vec3::Z, Vec3::X, 0.4);
            }
        }
        assert!(fx.count() > 300, "{}", fx.count());
        for e in Emit::ALL {
            let mut f2 = Fx::default();
            for _ in 0..120 {
                f2.emit(*e, Vec3::Z, 0.5, 1.0);
                f2.update(1.0 / 60.0, true);
            }
            assert!(f2.count() > 0, "{e:?} emitted nothing");
        }
        assert!(!fx.lights.is_empty());
        for _ in 0..60 * 12 {
            fx.update(1.0 / 60.0, true);
        }
        assert_eq!(fx.count(), 0);
        assert!(fx.lights.is_empty());
    }

    #[test]
    fn sprites_have_shape() {
        for cell in 0..COLS * ROWS {
            let (_, centre) = sprite(cell, 0.0, 0.05);
            let (_, corner) = sprite(cell, 0.98, 0.98);
            assert!(corner < 0.05, "cell {cell} corner {corner}");
            if cell != 6 && cell != 7 && cell != 10 {
                assert!(centre > 0.2, "cell {cell} centre {centre}");
            }
        }
    }
}
