//! Viewport particle effects for the physics playtest: impact bursts (dust, sparks,
//! confetti, stars, splash, explosion) and trails (fire, smoke, sparkles, bubbles,
//! rainbow). Particles live in world space and are drawn as screen-space sprites.

use crate::app::{App, RenderView};
use crate::physics::{ImpactFx, TrailFx};
use macroquad::prelude::*;

#[derive(Clone, Copy, PartialEq)]
enum Look {
    Puff,
    Glow,
    Spark,
    Confetti,
    Star,
    Drop,
    Bubble,
    Ring,
}

#[derive(Clone, Copy)]
struct Particle {
    pos: Vec3,
    vel: Vec3,
    normal: Vec3,
    life: f32,
    max: f32,
    size: f32,
    grow: f32,
    col: Color,
    col2: Color,
    look: Look,
    angle: f32,
    spin: f32,
    gravity: f32,
    drag: f32,
    bounce: bool,
}

pub struct Fx {
    parts: Vec<Particle>,
    rng: u32,
    dt: f32,
    hue: f32,
}

const MAX: usize = 3000;

fn c(hex: u32, a: f32) -> Color {
    Color::new(((hex >> 16) & 255) as f32 / 255.0, ((hex >> 8) & 255) as f32 / 255.0, (hex & 255) as f32 / 255.0, a)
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

impl Default for Fx {
    fn default() -> Self {
        Fx { parts: Vec::new(), rng: 0x9e37_79b9, dt: 1.0 / 60.0, hue: 0.0 }
    }
}

impl Fx {
    pub fn clear(&mut self) {
        self.parts.clear();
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

    fn push(&mut self, p: Particle) {
        if self.parts.len() < MAX {
            self.parts.push(p);
        }
    }

    fn base(pos: Vec3, look: Look, col: Color, col2: Color, life: f32, size: f32) -> Particle {
        Particle { pos, vel: Vec3::ZERO, normal: Vec3::Z, life, max: life, size, grow: 0.0, col, col2, look, angle: 0.0, spin: 0.0, gravity: 0.0, drag: 0.0, bounce: false }
    }

    fn ring(&mut self, pos: Vec3, n: Vec3, size: f32, col: Color) {
        let mut p = Self::base(pos + n * 0.02, Look::Ring, col, Color::new(col.r, col.g, col.b, 0.0), 0.45, size * 0.2);
        p.grow = size * 3.0;
        p.normal = n;
        self.push(p);
    }

    /// A burst where something hit something.
    pub fn impact(&mut self, kind: ImpactFx, pos: Vec3, n: Vec3, speed: f32) {
        let k = (speed / 5.0).clamp(0.3, 2.5);
        match kind {
            ImpactFx::None => {}
            ImpactFx::Dust => {
                for _ in 0..(6.0 + 8.0 * k) as usize {
                    let d = self.hemi(n, 0.1);
                    let t = (d - n * d.dot(n)).normalize_or_zero();
                    let shade = self.range(0.0, 0.15);
                    let mut p = Self::base(pos + t * self.range(0.0, 0.15), Look::Puff, Color::new(0.62 + shade, 0.56 + shade, 0.48 + shade, 0.55), Color::new(0.6, 0.57, 0.52, 0.0), self.range(0.5, 1.0), self.range(0.06, 0.13) * k.sqrt());
                    p.vel = t * self.range(0.8, 2.2) * k + n * self.range(0.2, 0.8);
                    p.grow = 0.35;
                    p.drag = 3.0;
                    p.gravity = -0.3;
                    self.push(p);
                }
                self.ring(pos, n, 0.35 * k, Color::new(0.8, 0.75, 0.65, 0.4));
            }
            ImpactFx::Sparks => {
                for _ in 0..(12.0 + 14.0 * k) as usize {
                    let d = self.hemi(n, 0.4);
                    let mut p = Self::base(pos, Look::Spark, c(0xfff3a0, 1.0), c(0xff4010, 0.0), self.range(0.25, 0.6), 0.02);
                    p.vel = d * self.range(2.5, 7.0) * k;
                    p.gravity = 9.8;
                    p.drag = 0.6;
                    p.bounce = true;
                    self.push(p);
                }
            }
            ImpactFx::Confetti => {
                const PAL: [u32; 7] = [0xff4d6d, 0xffd23f, 0x3bceac, 0x4d96ff, 0xb983ff, 0xff8c42, 0x6bff6b];
                for i in 0..(24.0 + 20.0 * k) as usize {
                    let d = self.hemi(n, 0.9);
                    let col = c(PAL[i % PAL.len()], 1.0);
                    let mut p = Self::base(pos, Look::Confetti, col, Color::new(col.r, col.g, col.b, 0.0), self.range(1.2, 2.2), self.range(0.04, 0.07));
                    p.vel = d * self.range(2.0, 5.5) * k.sqrt();
                    p.gravity = 3.5;
                    p.drag = 1.6;
                    p.spin = self.range(-12.0, 12.0);
                    p.angle = self.range(0.0, 6.28);
                    p.bounce = true;
                    self.push(p);
                }
            }
            ImpactFx::Stars => {
                for _ in 0..(5.0 + 4.0 * k) as usize {
                    let d = self.hemi(n, 1.2);
                    let mut p = Self::base(pos, Look::Star, c(0xffe066, 1.0), c(0xffb000, 0.0), self.range(0.6, 1.0), self.range(0.07, 0.12));
                    p.vel = d * self.range(1.5, 3.5) * k.sqrt();
                    p.gravity = 2.5;
                    p.drag = 1.2;
                    p.spin = self.range(-6.0, 6.0);
                    self.push(p);
                }
                self.ring(pos, n, 0.3 * k, c(0xfff1a8, 0.7));
            }
            ImpactFx::Splash => {
                for _ in 0..(18.0 + 16.0 * k) as usize {
                    let d = self.hemi(n, 0.8);
                    let mut p = Self::base(pos, Look::Drop, c(0x7fd8ff, 0.9), c(0x2a7fff, 0.0), self.range(0.5, 0.9), self.range(0.025, 0.05));
                    p.vel = d * self.range(1.5, 4.5) * k.sqrt();
                    p.gravity = 9.8;
                    p.drag = 0.4;
                    p.bounce = true;
                    self.push(p);
                }
                self.ring(pos, n, 0.45 * k, c(0x9ee6ff, 0.6));
            }
            ImpactFx::Explosion => {
                for _ in 0..50 {
                    let d = self.unit();
                    let mut p = Self::base(pos + d * 0.1, Look::Glow, c(0xffffb0, 1.0), c(0xff3000, 0.0), self.range(0.4, 0.9), self.range(0.15, 0.3));
                    p.vel = (d + Vec3::Z * 0.3) * self.range(2.0, 7.0);
                    p.drag = 3.5;
                    p.grow = 0.9;
                    p.gravity = -1.0;
                    self.push(p);
                }
                for _ in 0..30 {
                    let d = self.unit();
                    let g = self.range(0.15, 0.3);
                    let mut p = Self::base(pos + d * 0.3, Look::Puff, Color::new(g, g, g, 0.7), Color::new(0.35, 0.35, 0.35, 0.0), self.range(1.4, 2.6), self.range(0.2, 0.35));
                    p.vel = (d + Vec3::Z) * self.range(1.0, 3.0);
                    p.drag = 2.0;
                    p.grow = 0.8;
                    p.gravity = -1.2;
                    self.push(p);
                }
                for _ in 0..40 {
                    let d = self.unit();
                    let mut p = Self::base(pos, Look::Spark, c(0xfff3a0, 1.0), c(0xff4010, 0.0), self.range(0.4, 0.9), 0.02);
                    p.vel = (d + Vec3::Z * 0.4) * self.range(5.0, 11.0);
                    p.gravity = 9.8;
                    p.drag = 0.5;
                    p.bounce = true;
                    self.push(p);
                }
                self.ring(pos, Vec3::Z, 1.4, c(0xffd080, 0.8));
            }
        }
    }

    /// Continuous effect following a body (call once per simulated frame).
    pub fn trail(&mut self, kind: TrailFx, pos: Vec3, vel: Vec3, size: f32) {
        let dt = self.dt;
        let rate = match kind {
            TrailFx::None => return,
            TrailFx::Fire => 70.0,
            TrailFx::Smoke => 22.0,
            TrailFx::Sparkles => 18.0,
            TrailFx::Bubbles => 10.0,
            TrailFx::Rainbow => 60.0,
        };
        let mut n = rate * dt;
        let s = size.clamp(0.1, 3.0);
        while n > 0.0 {
            if n < 1.0 && self.rand() > n {
                break;
            }
            n -= 1.0;
            let off = self.unit() * s * self.range(0.0, 0.5);
            match kind {
                TrailFx::Fire => {
                    let mut p = Self::base(pos + off, Look::Glow, c(0xffe680, 0.95), c(0xd02000, 0.0), self.range(0.35, 0.7), s * self.range(0.55, 0.9));
                    p.vel = -vel * 0.15 + self.unit() * 0.4;
                    p.gravity = -3.0;
                    p.drag = 1.5;
                    p.grow = -0.8 * s;
                    self.push(p);
                }
                TrailFx::Smoke => {
                    let g = self.range(0.35, 0.55);
                    let mut p = Self::base(pos + off, Look::Puff, Color::new(g, g, g, 0.5), Color::new(g, g, g, 0.0), self.range(1.2, 2.0), s * self.range(0.4, 0.7));
                    p.vel = -vel * 0.1 + self.unit() * 0.2;
                    p.gravity = -0.8;
                    p.drag = 1.0;
                    p.grow = 0.5 * s;
                    self.push(p);
                }
                TrailFx::Sparkles => {
                    let mut p = Self::base(pos + off * 2.0, Look::Star, c(0xffffff, 1.0), c(0x80e0ff, 0.0), self.range(0.4, 0.8), s * self.range(0.06, 0.12));
                    p.vel = self.unit() * 0.3;
                    p.spin = self.range(-4.0, 4.0);
                    self.push(p);
                }
                TrailFx::Bubbles => {
                    let mut p = Self::base(pos + off * 1.5, Look::Bubble, c(0xbff0ff, 0.9), c(0xbff0ff, 0.0), self.range(1.2, 2.0), s * self.range(0.06, 0.14));
                    p.vel = self.unit() * 0.2;
                    p.gravity = -1.2;
                    p.drag = 1.5;
                    self.push(p);
                }
                TrailFx::Rainbow => {
                    self.hue = (self.hue + dt * 0.6).rem_euclid(1.0);
                    let col = hsv(self.hue, 0.8, 1.0, 0.85);
                    let mut p = Self::base(pos + off * 0.3, Look::Glow, col, Color::new(col.r, col.g, col.b, 0.0), 0.7, s * 0.35);
                    p.grow = -0.4 * s;
                    self.push(p);
                }
                TrailFx::None => {}
            }
        }
    }

    pub fn update(&mut self, dt: f32, floor: bool) {
        self.dt = dt.clamp(1e-4, 0.1);
        let dt = self.dt;
        for p in &mut self.parts {
            p.vel.z -= p.gravity * dt;
            p.vel *= (-p.drag * dt).exp();
            p.pos += p.vel * dt;
            if p.bounce && floor && p.pos.z < 0.0 {
                p.pos.z = 0.0;
                p.vel.z = -p.vel.z * 0.3;
                p.vel.x *= 0.6;
                p.vel.y *= 0.6;
                p.spin *= 0.5;
            }
            p.life -= dt;
            p.angle += p.spin * dt;
            p.size = (p.size + p.grow * dt).max(0.0);
        }
        self.parts.retain(|p| p.life > 0.0 && p.size > 0.0);
    }

    pub fn draw(&self, rv: &RenderView) {
        if self.parts.is_empty() {
            return;
        }
        let right = rv.fwd.cross(Vec3::Z).normalize_or(Vec3::X);
        let mut order: Vec<(f32, usize)> = self.parts.iter().enumerate().map(|(i, p)| (-(p.pos - rv.eye).dot(rv.fwd), i)).collect();
        order.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        for (negdepth, i) in order {
            if -negdepth < 0.05 {
                continue;
            }
            let p = &self.parts[i];
            let Some(sp) = rv.project(p.pos) else { continue };
            let Some(se) = rv.project(p.pos + right * p.size) else { continue };
            let r = sp.distance(se).clamp(0.5, 400.0);
            let t = 1.0 - (p.life / p.max).clamp(0.0, 1.0);
            let mut col = Color::new(
                p.col.r + (p.col2.r - p.col.r) * t,
                p.col.g + (p.col2.g - p.col.g) * t,
                p.col.b + (p.col2.b - p.col.b) * t,
                p.col.a + (p.col2.a - p.col.a) * t,
            );
            match p.look {
                Look::Puff => draw_circle(sp.x, sp.y, r, col),
                Look::Glow => {
                    draw_circle(sp.x, sp.y, r, Color::new(col.r, col.g * 0.7, col.b * 0.5, col.a * 0.45));
                    draw_circle(sp.x, sp.y, r * 0.55, col);
                }
                Look::Spark => {
                    if let Some(tail) = rv.project(p.pos - p.vel * 0.035) {
                        draw_line(sp.x, sp.y, tail.x, tail.y, (r * 1.2).clamp(1.0, 3.0), col);
                    }
                }
                Look::Confetti => {
                    // A tumbling paper square.
                    let w = r;
                    let h = r * 0.6 * (p.angle * 1.7).cos().abs().max(0.15);
                    let (sa, ca) = p.angle.sin_cos();
                    let ax = vec2(ca, sa);
                    let ay = vec2(-sa, ca);
                    let q = |x: f32, y: f32| sp + ax * x + ay * y;
                    draw_triangle(q(-w, -h), q(w, -h), q(w, h), col);
                    draw_triangle(q(-w, -h), q(w, h), q(-w, h), col);
                }
                Look::Star => {
                    if p.look == Look::Star && p.max < 0.9 && p.spin != 0.0 {
                        // Sparkles twinkle.
                        col.a *= 0.55 + 0.45 * (p.life * 25.0).sin().abs();
                    }
                    let (sa, ca) = p.angle.sin_cos();
                    let rot = |x: f32, y: f32| sp + vec2(x * ca - y * sa, x * sa + y * ca);
                    let k = r * 0.3;
                    for (dx, dy) in [(0.0, -1.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)] {
                        let tip = rot(dx * r * 1.4, dy * r * 1.4);
                        draw_triangle(tip, rot(dy * k, -dx * k), rot(-dy * k, dx * k), col);
                    }
                    draw_circle(sp.x, sp.y, k * 1.1, col);
                }
                Look::Drop => {
                    draw_circle(sp.x, sp.y, r, col);
                    draw_circle(sp.x - r * 0.3, sp.y - r * 0.3, r * 0.35, Color::new(1.0, 1.0, 1.0, col.a * 0.7));
                }
                Look::Bubble => {
                    draw_circle_lines(sp.x, sp.y, r, (r * 0.15).clamp(1.0, 2.5), col);
                    draw_circle(sp.x - r * 0.35, sp.y - r * 0.35, r * 0.2, Color::new(1.0, 1.0, 1.0, col.a));
                }
                Look::Ring => {
                    // An expanding shock ring lying in the impact plane.
                    let n = p.normal.normalize_or(Vec3::Z);
                    let u = n.any_orthonormal_vector();
                    let v = n.cross(u);
                    let mut prev: Option<Vec2> = None;
                    for k in 0..=28 {
                        let a = k as f32 / 28.0 * std::f32::consts::TAU;
                        let w = p.pos + (u * a.cos() + v * a.sin()) * p.size;
                        let s = rv.project(w);
                        if let (Some(a), Some(b)) = (prev, s) {
                            draw_line(a.x, a.y, b.x, b.y, 2.5, col);
                        }
                        prev = s;
                    }
                }
            }
        }
    }
}

impl App {
    pub fn fx_update(&mut self, dt: f32) {
        let floor = self.phys_world.floor;
        self.fx.update(dt, floor);
    }
}
