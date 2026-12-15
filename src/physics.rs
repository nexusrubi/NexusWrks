//! Physics playtest (F5): rigid and squishy bodies, anchored parts, a floor,
//! grab-and-fling, and impact events that drive the VFX (`fx.rs`) and SFX (`sfx.rs`).
//!
//! Every unanchored body is a small cloud of particles held together by shape
//! matching (Müller et al. 2005). With stiffness 1 the cloud is rigid and its rotation
//! comes out of the contacts (boxes tip over edges, balls roll). With lower stiffness
//! plus a linear squash/stretch term the body is squishy and jiggles. The mesh itself is
//! drawn with the affine transform that best fits the cloud, so a jelly cube visibly
//! squashes when it lands and stretches as it bounces back up.

use crate::app::App;
use crate::scene::{Kind, Object};
use macroquad::prelude::*;
use serde::{Deserialize, Serialize};

macro_rules! named_enum {
    ($(#[$m:meta])* $name:ident { $first:ident => $fl:expr $(, $v:ident => $l:expr)* $(,)? }) => {
        $(#[$m])*
        #[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
        pub enum $name { $first $(, $v)* }
        impl Default for $name {
            fn default() -> Self { $name::$first }
        }
        impl $name {
            pub const ALL: &'static [$name] = &[$name::$first $(, $name::$v)*];
            pub fn label(self) -> &'static str {
                match self { $name::$first => $fl $(, $name::$v => $l)* }
            }
            pub fn from_name(n: &str) -> Option<Self> {
                let n = n.to_ascii_lowercase().replace(['_', '-', ' '], "");
                Self::ALL.iter().copied().find(|v| v.label().to_ascii_lowercase().replace(' ', "") == n)
            }
            pub fn names() -> String {
                Self::ALL.iter().map(|v| v.label().to_ascii_lowercase()).collect::<Vec<_>>().join(", ")
            }
        }
    };
}

pub(crate) use named_enum;

named_enum!(BodyType { Rigid => "Rigid", Squishy => "Squishy" });
named_enum!(Collision { Auto => "Auto", Block => "Box", Ball => "Sphere" });
named_enum!(ImpactFx { None => "None", Dust => "Dust", Sparks => "Sparks", Confetti => "Confetti", Stars => "Stars", Splash => "Splash", Explosion => "Explosion", Magic => "Magic", Electric => "Electric", Hearts => "Hearts", Poof => "Smoke Poof" });
named_enum!(TrailFx { None => "None", Fire => "Fire", Smoke => "Smoke", Sparkles => "Sparkles", Bubbles => "Bubbles", Rainbow => "Rainbow", Magic => "Magic", Electric => "Electric", Snow => "Snow" });
named_enum!(Part { Part => "Part", Ball => "Ball", JellyCube => "Jelly Cube", SquishyBall => "Squishy Ball", MetalCrate => "Metal Crate", Bomb => "Bomb", Fireball => "Fireball", Platform => "Platform", Ramp => "Ramp" });
named_enum!(Sound { None => "None", Boing => "Boing", Thud => "Thud", Clink => "Clink", Pop => "Pop", Splat => "Splat", Squish => "Squish", Boom => "Boom" });

/// Per-object physics settings (Properties → Physics).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Physics {
    /// Anchored parts never move but other parts collide with them.
    pub anchored: bool,
    pub body: BodyType,
    pub collision: Collision,
    /// kg
    pub mass: f32,
    /// 0 = dead stop, 1 = perfectly bouncy.
    pub bounciness: f32,
    pub friction: f32,
    /// Squishy bodies: 0 = firm jelly, 1 = very soft.
    pub squishiness: f32,
    pub gravity_scale: f32,
    /// Start velocity (m/s, world axes).
    pub velocity: Vec3,
    /// Start spin (degrees per second around world X, Y, Z).
    pub spin: Vec3,
    pub impact_fx: ImpactFx,
    pub trail_fx: TrailFx,
    pub sound: Sound,
    /// Blows up on its first hard impact, pushing nearby parts away.
    pub explode: bool,
}

impl Default for Physics {
    fn default() -> Self {
        Physics {
            anchored: false,
            body: BodyType::Rigid,
            collision: Collision::Auto,
            mass: 1.0,
            bounciness: 0.3,
            friction: 0.5,
            squishiness: 0.5,
            gravity_scale: 1.0,
            velocity: Vec3::ZERO,
            spin: Vec3::ZERO,
            impact_fx: ImpactFx::None,
            trail_fx: TrailFx::None,
            sound: Sound::None,
            explode: false,
        }
    }
}

impl Physics {
    /// Ready-made parts (Add → Physics, MCP `physics` `preset`).
    pub fn preset(name: &str) -> Option<Physics> {
        let d = Physics::default();
        Some(match name.to_ascii_lowercase().replace(['_', '-', ' '], "").as_str() {
            "part" | "block" | "brick" => Physics { impact_fx: ImpactFx::Dust, sound: Sound::Thud, ..d },
            "ball" | "bouncyball" => Physics { bounciness: 0.8, friction: 0.4, impact_fx: ImpactFx::Stars, sound: Sound::Boing, ..d },
            "jelly" | "jellycube" | "squishy" | "squishycube" => Physics { body: BodyType::Squishy, squishiness: 0.6, bounciness: 0.45, impact_fx: ImpactFx::Splash, sound: Sound::Squish, ..d },
            "squishyball" | "slime" | "jellyball" => Physics { body: BodyType::Squishy, squishiness: 0.75, bounciness: 0.6, impact_fx: ImpactFx::Confetti, sound: Sound::Boing, ..d },
            "metal" | "metalcrate" => Physics { mass: 4.0, bounciness: 0.15, friction: 0.35, impact_fx: ImpactFx::Sparks, sound: Sound::Clink, ..d },
            "bomb" | "tnt" => Physics { explode: true, impact_fx: ImpactFx::Explosion, trail_fx: TrailFx::Smoke, sound: Sound::Boom, ..d },
            "fireball" => Physics { bounciness: 0.5, trail_fx: TrailFx::Fire, impact_fx: ImpactFx::Sparks, sound: Sound::Pop, ..d },
            "anchored" | "static" | "platform" | "ramp" | "wall" => Physics { anchored: true, ..d },
            _ => return None,
        })
    }
}

/// Scene-wide physics settings.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PhysWorld {
    /// m/s² pulling down (-Z).
    pub gravity: f32,
    /// An infinite ground plane at Z = 0.
    pub floor: bool,
    /// Simulation speed (1 = real time).
    pub speed: f32,
    pub sound: bool,
    pub volume: f32,
    pub vfx: bool,
}

impl Default for PhysWorld {
    fn default() -> Self {
        PhysWorld { gravity: 9.81, floor: true, speed: 1.0, sound: true, volume: 0.8, vfx: true }
    }
}

// ------------------------------------------------------------------ shapes

#[derive(Clone, Copy, Debug)]
pub(crate) enum Shape {
    Sphere(f32),
    Box(Vec3),
}

impl Shape {
    fn bound(self) -> f32 {
        match self {
            Shape::Sphere(r) => r,
            Shape::Box(h) => h.length(),
        }
    }

    /// Surface sample points in the shape's own frame.
    fn points(self) -> Vec<Vec3> {
        match self {
            Shape::Box(h) => {
                let mut v = Vec::with_capacity(26);
                for x in -1..=1 {
                    for y in -1..=1 {
                        for z in -1..=1 {
                            if (x, y, z) != (0, 0, 0) {
                                v.push(vec3(x as f32, y as f32, z as f32) * h);
                            }
                        }
                    }
                }
                v
            }
            Shape::Sphere(r) => {
                // Fibonacci sphere: evenly spread points.
                let n = 32;
                let ga = std::f32::consts::PI * (3.0 - 5f32.sqrt());
                (0..n)
                    .map(|i| {
                        let z = 1.0 - 2.0 * (i as f32 + 0.5) / n as f32;
                        let rr = (1.0 - z * z).max(0.0).sqrt();
                        let a = ga * i as f32;
                        vec3(a.cos() * rr, a.sin() * rr, z) * r
                    })
                    .collect()
            }
        }
    }
}

/// A shape placed in the world.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Collider {
    pub(crate) center: Vec3,
    pub(crate) axes: Mat3,
    pub(crate) shape: Shape,
}

impl Collider {
    /// If `p` is inside, the outward normal and depth needed to push it out.
    fn push_out(&self, p: Vec3) -> Option<(Vec3, f32)> {
        let d = p - self.center;
        match self.shape {
            Shape::Sphere(r) => {
                let l = d.length();
                if l >= r {
                    return None;
                }
                let n = if l > 1e-6 { d / l } else { Vec3::Z };
                Some((n, r - l))
            }
            Shape::Box(h) => {
                let loc = self.axes.transpose() * d;
                let pen = h - loc.abs();
                if pen.min_element() <= 0.0 {
                    return None;
                }
                let i = if pen.x <= pen.y && pen.x <= pen.z { 0 } else if pen.y <= pen.z { 1 } else { 2 };
                let n = self.axes.col(i) * loc[i].signum();
                Some((n, pen[i]))
            }
        }
    }

    pub(crate) fn bound(&self) -> f32 {
        self.shape.bound()
    }

    /// If a sphere at `c` with radius `r` overlaps, the outward normal and depth to push it out.
    pub(crate) fn sphere_push(&self, c: Vec3, r: f32) -> Option<(Vec3, f32)> {
        let d = c - self.center;
        if d.length() > self.bound() + r {
            return None;
        }
        match self.shape {
            Shape::Sphere(rad) => {
                let l = d.length();
                if l >= rad + r {
                    return None;
                }
                let n = if l > 1e-6 { d / l } else { Vec3::Z };
                Some((n, rad + r - l))
            }
            Shape::Box(h) => {
                let loc = self.axes.transpose() * d;
                let q = loc.clamp(-h, h);
                let diff = loc - q;
                let dl = diff.length();
                if dl > 1e-6 {
                    if dl >= r {
                        return None;
                    }
                    return Some((self.axes * (diff / dl), r - dl));
                }
                // Centre inside the box: leave through the nearest face.
                let pen = h - loc.abs();
                let i = if pen.x <= pen.y && pen.x <= pen.z { 0 } else if pen.y <= pen.z { 1 } else { 2 };
                let sign = if loc[i] >= 0.0 { 1.0 } else { -1.0 };
                Some((self.axes.col(i) * sign, pen[i] + r))
            }
        }
    }

    /// Distance along a ray to the shape's surface (for camera and spawn placement).
    pub(crate) fn ray(&self, ro: Vec3, rd: Vec3, max: f32) -> Option<f32> {
        match self.shape {
            Shape::Sphere(r) => {
                let oc = ro - self.center;
                let b = oc.dot(rd);
                let c = oc.length_squared() - r * r;
                let disc = b * b - c;
                if disc < 0.0 {
                    return None;
                }
                let t = -b - disc.sqrt();
                (t >= 0.0 && t <= max).then_some(t)
            }
            Shape::Box(h) => {
                let inv = self.axes.transpose();
                let o = inv * (ro - self.center);
                let d = inv * rd;
                let (mut t0, mut t1) = (0.0f32, max);
                for i in 0..3 {
                    if d[i].abs() < 1e-8 {
                        if o[i].abs() > h[i] {
                            return None;
                        }
                        continue;
                    }
                    let (a, b) = ((-h[i] - o[i]) / d[i], (h[i] - o[i]) / d[i]);
                    let (a, b) = if a < b { (a, b) } else { (b, a) };
                    t0 = t0.max(a);
                    t1 = t1.min(b);
                    if t0 > t1 {
                        return None;
                    }
                }
                Some(t0)
            }
        }
    }
}

/// The collision shape of an object as it stands now: (world centre, rotation, shape).
pub(crate) fn object_shape(o: &Object, collision: Collision) -> Option<Collider> {
    let m = o.mesh.as_ref()?;
    if m.verts.is_empty() {
        return None;
    }
    let (mut mn, mut mx) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for v in &m.verts {
        mn = mn.min(*v);
        mx = mx.max(*v);
    }
    let half = ((mx - mn) * 0.5 * o.scale.abs()).max(Vec3::splat(0.01));
    let center = o.matrix().transform_point3((mn + mx) * 0.5);
    let sphere = match collision {
        Collision::Ball => true,
        Collision::Block => false,
        Collision::Auto => matches!(o.kind, Kind::UvSphere | Kind::IcoSphere),
    };
    Some(Collider {
        center,
        axes: Mat3::from_quat(o.rotation()),
        shape: if sphere { Shape::Sphere(half.max_element()) } else { Shape::Box(half) },
    })
}

fn outer(a: Vec3, b: Vec3) -> Mat3 {
    Mat3::from_cols(a * b.x, a * b.y, a * b.z)
}

/// Rotational part of a 3×3 matrix (Müller et al. 2016), warm-started from `q`.
fn extract_rotation(a: Mat3, mut q: Quat) -> Quat {
    for _ in 0..12 {
        let r = Mat3::from_quat(q);
        let den = (r.x_axis.dot(a.x_axis) + r.y_axis.dot(a.y_axis) + r.z_axis.dot(a.z_axis)).abs() + 1e-9;
        let omega = (r.x_axis.cross(a.x_axis) + r.y_axis.cross(a.y_axis) + r.z_axis.cross(a.z_axis)) / den;
        let w = omega.length();
        if w < 1e-7 {
            break;
        }
        q = (Quat::from_axis_angle(omega / w, w) * q).normalize();
    }
    q
}

// ------------------------------------------------------------------ bodies

#[derive(Clone, Copy, Debug)]
struct Contact {
    n: Vec3,
    bounce: f32,
    /// Velocity of whatever was hit (zero for the floor and anchored parts).
    vel: Vec3,
}

pub struct Body {
    pub uid: u64,
    x: Vec<Vec3>,
    xp: Vec<Vec3>,
    pub(crate) v: Vec<Vec3>,
    v_pre: Vec<Vec3>,
    q: Vec<Vec3>,
    contact: Vec<Option<Contact>>,
    aqq_inv: Mat3,
    /// Rest centroid and object matrix when the body was created.
    c0: Vec3,
    m0: Mat4,
    axes0: Mat3,
    shape: Shape,
    pub c: Vec3,
    rot: Quat,
    /// The transform the mesh is drawn with (rotation, or best-fit affine when squishy).
    fit: Mat3,
    pub p: Physics,
    cool: f32,
}

impl Body {
    fn new(o: &Object, p: &Physics) -> Option<Body> {
        let col = object_shape(o, p.collision)?;
        let x: Vec<Vec3> = col.shape.points().into_iter().map(|pt| col.center + col.axes * pt).collect();
        let n = x.len();
        let c0 = x.iter().copied().sum::<Vec3>() / n as f32;
        let q: Vec<Vec3> = x.iter().map(|p| *p - c0).collect();
        let aqq = q.iter().fold(Mat3::ZERO, |m, qi| m + outer(*qi, *qi));
        let w = p.spin * (std::f32::consts::PI / 180.0);
        let v: Vec<Vec3> = q.iter().map(|qi| p.velocity + w.cross(*qi)).collect();
        Some(Body {
            uid: o.uid,
            xp: x.clone(),
            v_pre: v.clone(),
            v,
            x,
            contact: vec![None; n],
            aqq_inv: if aqq.determinant().abs() > 1e-12 { aqq.inverse() } else { Mat3::IDENTITY },
            c0,
            m0: o.matrix(),
            axes0: col.axes,
            shape: col.shape,
            q,
            c: c0,
            rot: Quat::IDENTITY,
            fit: Mat3::IDENTITY,
            p: p.clone(),
            cool: 0.0,
        })
    }

    pub(crate) fn mass(&self) -> f32 {
        self.p.mass.max(0.01)
    }

    fn centroid(&self) -> Vec3 {
        self.x.iter().copied().sum::<Vec3>() / self.x.len() as f32
    }

    pub fn velocity(&self) -> Vec3 {
        self.v.iter().copied().sum::<Vec3>() / self.v.len() as f32
    }

    pub(crate) fn collider(&self) -> Collider {
        let r = Mat3::from_quat(self.rot);
        Collider { center: self.centroid(), axes: r * self.axes0, shape: self.shape }
    }

    fn bound(&self) -> f32 {
        self.shape.bound() * 1.2
    }

    /// Stiffness and squash/stretch amount from the settings.
    fn stiffness(&self) -> (f32, f32) {
        match self.p.body {
            BodyType::Rigid => (1.0, 0.0),
            BodyType::Squishy => {
                let s = self.p.squishiness.clamp(0.0, 1.0);
                (0.5 - 0.46 * s, 0.35 + 0.55 * s)
            }
        }
    }

    fn shape_match(&mut self) {
        let (alpha, beta) = self.stiffness();
        let c = self.centroid();
        let apq = self.x.iter().zip(&self.q).fold(Mat3::ZERO, |m, (x, q)| m + outer(*x - c, *q));
        self.rot = extract_rotation(apq, self.rot);
        let r = Mat3::from_quat(self.rot);
        let g = if beta > 0.0 {
            let a = apq * self.aqq_inv;
            let det = a.determinant();
            // Volume-preserving linear part, blended with the rotation.
            let a = if det > 1e-4 && det.is_finite() { a * (1.0 / det.cbrt()) } else { r };
            a * beta + r * (1.0 - beta)
        } else {
            r
        };
        for (x, q) in self.x.iter_mut().zip(&self.q) {
            let goal = g * *q + c;
            *x += (goal - *x) * alpha;
        }
    }

    fn update_fit(&mut self) {
        self.c = self.centroid();
        let r = Mat3::from_quat(self.rot);
        self.fit = match self.p.body {
            BodyType::Rigid => r,
            BodyType::Squishy => {
                let c = self.c;
                let apq = self.x.iter().zip(&self.q).fold(Mat3::ZERO, |m, (x, q)| m + outer(*x - c, *q));
                let a = apq * self.aqq_inv;
                if a.is_finite() && a.determinant() > 0.05 {
                    a
                } else {
                    r
                }
            }
        };
    }

    /// The matrix the object is drawn with.
    pub fn matrix(&self) -> Mat4 {
        Mat4::from_translation(self.c) * Mat4::from_mat3(self.fit) * Mat4::from_translation(-self.c0) * self.m0
    }

    fn nearest(&self, p: Vec3) -> usize {
        let mut best = (f32::MAX, 0);
        for (i, x) in self.x.iter().enumerate() {
            let d = x.distance_squared(p);
            if d < best.0 {
                best = (d, i);
            }
        }
        best.1
    }

    /// Moves the whole body (and a little extra at the nearest particle, for torque).
    fn shove(&mut self, d: Vec3, at: Vec3) {
        for x in &mut self.x {
            *x += d;
        }
        let k = self.nearest(at);
        self.x[k] += d * 0.5;
    }
}

/// Pushes a particle out along `n` by `d`, with Coulomb friction relative to `other_disp`.
fn resolve(x: &mut Vec3, xp: Vec3, n: Vec3, d: f32, mu: f32, other_disp: Vec3) {
    *x += n * d;
    let dx = (*x - xp) - other_disp;
    let dt = dx - n * dx.dot(n);
    let l = dt.length();
    if l > 1e-9 {
        if l < mu * d * 1.2 {
            *x -= dt;
        } else {
            *x -= dt * (mu * d / l).min(1.0);
        }
    }
}

struct Static {
    col: Collider,
    pts: Vec<Vec3>,
    friction: f32,
    bounce: Option<f32>,
}

#[derive(Clone, Debug)]
pub struct Impact {
    pub uid: u64,
    pub pos: Vec3,
    pub normal: Vec3,
    pub speed: f32,
    pub time: f32,
}

pub struct Grab {
    pub uid: u64,
    /// Grab point in the body's rest frame (relative to its rest centroid).
    pub local: Vec3,
    pub target: Vec3,
    /// Distance from the eye, so the drag plane stays put.
    pub depth: f32,
    /// Smoothed pointer velocity in the world (becomes the throw).
    pub target_vel: Vec3,
}

/// A running playtest.
pub struct PhysSim {
    pub bodies: Vec<Body>,
    /// (uid, pos, rot, scale, visible) of every object when play started.
    snapshot: Vec<(u64, Vec3, Vec3, Vec3, bool)>,
    acc: f32,
    pub time: f32,
    pub paused: bool,
    pub grab: Option<Grab>,
    /// Impacts not yet turned into effects.
    pub pending: Vec<Impact>,
    /// Recent impacts (for MCP).
    pub log: Vec<(String, f32, f32)>,
    /// Objects hidden by explosions or falling out of the world.
    pub removed: Vec<u64>,
}

const H: f32 = 1.0 / 240.0;
const ITERS: usize = 2;

impl PhysSim {
    fn substep(&mut self, statics: &[Static], world: &PhysWorld) {
        let g = vec3(0.0, 0.0, -world.gravity);
        let nb = self.bodies.len();
        // Predict.
        let grabbed = self.grab.as_ref().map(|g| g.uid);
        for b in &mut self.bodies {
            let damp = if Some(b.uid) == grabbed { 0.97 } else { 0.9995 };
            for i in 0..b.x.len() {
                b.v[i] = (b.v[i] + g * b.p.gravity_scale * H) * damp;
                b.v_pre[i] = b.v[i];
                b.xp[i] = b.x[i];
                b.x[i] += b.v[i] * H;
                b.contact[i] = None;
            }
            b.cool -= H;
        }
        let body_vel: Vec<Vec3> = self.bodies.iter().map(|b| b.velocity()).collect();
        // Mouse grab: a spring pulling the grabbed point to the pointer.
        if let Some(gr) = &self.grab {
            if let Some(b) = self.bodies.iter_mut().find(|b| b.uid == gr.uid) {
                let p = b.centroid() + Mat3::from_quat(b.rot) * gr.local;
                let d = (gr.target - p) * 0.12;
                b.shove(d, p);
            }
        }
        for _ in 0..ITERS {
            // Floor and anchored parts.
            for b in &mut self.bodies {
                let mu = b.p.friction.clamp(0.0, 1.5);
                let bc = b.collider();
                for i in 0..b.x.len() {
                    if world.floor && b.x[i].z < 0.0 {
                        let d = -b.x[i].z;
                        let xp = b.xp[i];
                        resolve(&mut b.x[i], xp, Vec3::Z, d, mu, Vec3::ZERO);
                        b.contact[i] = Some(Contact { n: Vec3::Z, bounce: b.p.bounciness, vel: Vec3::ZERO });
                    }
                }
                for s in statics {
                    if s.col.center.distance(bc.center) > s.col.bound() + bc.bound() * 1.3 {
                        continue;
                    }
                    let mu2 = (mu * s.friction).sqrt();
                    let e = s.bounce.map_or(b.p.bounciness, |e| (e + b.p.bounciness) * 0.5);
                    for i in 0..b.x.len() {
                        if let Some((n, d)) = s.col.push_out(b.x[i]) {
                            let xp = b.xp[i];
                            resolve(&mut b.x[i], xp, n, d, mu2, Vec3::ZERO);
                            b.contact[i] = Some(Contact { n, bounce: e, vel: Vec3::ZERO });
                        }
                    }
                    // The static's own corners poking into this body.
                    let mut worst: Option<(Vec3, Vec3)> = None;
                    for pt in &s.pts {
                        if let Some((n, d)) = bc.push_out(*pt) {
                            if worst.map_or(true, |(w, _)| d > w.length()) {
                                worst = Some((-n * d, *pt));
                            }
                        }
                    }
                    if let Some((d, at)) = worst {
                        b.shove(d, at);
                    }
                }
            }
            // Body against body.
            let cols: Vec<Collider> = self.bodies.iter().map(|b| b.collider()).collect();
            let disp: Vec<Vec3> = self.bodies.iter().map(|b| b.centroid() - b.xp.iter().copied().sum::<Vec3>() / b.xp.len() as f32).collect();
            for a in 0..nb {
                for bi in a + 1..nb {
                    if cols[a].center.distance(cols[bi].center) > self.bodies[a].bound() + self.bodies[bi].bound() {
                        continue;
                    }
                    let (ma, mb) = (self.bodies[a].mass(), self.bodies[bi].mass());
                    let wa = mb / (ma + mb);
                    let wb = 1.0 - wa;
                    let (left, right) = self.bodies.split_at_mut(bi);
                    let (ba, bb) = (&mut left[a], &mut right[0]);
                    let mu = (ba.p.friction * bb.p.friction).sqrt();
                    let e = (ba.p.bounciness + bb.p.bounciness) * 0.5;
                    // A's particles inside B push A out and B back.
                    let mut push_b: Option<(Vec3, Vec3)> = None;
                    for i in 0..ba.x.len() {
                        if let Some((n, d)) = cols[bi].push_out(ba.x[i]) {
                            let xp = ba.xp[i];
                            resolve(&mut ba.x[i], xp, n, d * wa, mu, disp[bi]);
                            ba.contact[i] = Some(Contact { n, bounce: e, vel: body_vel[bi] });
                            if push_b.map_or(true, |(v, _)| d * wb > v.length()) {
                                push_b = Some((-n * d * wb, ba.x[i]));
                            }
                        }
                    }
                    let mut push_a: Option<(Vec3, Vec3)> = None;
                    for i in 0..bb.x.len() {
                        if let Some((n, d)) = cols[a].push_out(bb.x[i]) {
                            let xp = bb.xp[i];
                            resolve(&mut bb.x[i], xp, n, d * wb, mu, disp[a]);
                            bb.contact[i] = Some(Contact { n, bounce: e, vel: body_vel[a] });
                            if push_a.map_or(true, |(v, _)| d * wa > v.length()) {
                                push_a = Some((-n * d * wa, bb.x[i]));
                            }
                        }
                    }
                    if let Some((d, at)) = push_b {
                        bb.shove(d * 0.5, at);
                    }
                    if let Some((d, at)) = push_a {
                        ba.shove(d * 0.5, at);
                    }
                }
            }
            for b in &mut self.bodies {
                b.shape_match();
            }
        }
        // Keep everything out of the floor after the last shape match.
        if world.floor {
            for b in &mut self.bodies {
                for x in &mut b.x {
                    if x.z < 0.0 {
                        x.z = 0.0;
                    }
                }
            }
        }
        // Velocities, bounce and impact events.
        let thr = (2.5 * world.gravity * H).max(0.35);
        for b in &mut self.bodies {
            // Bounce the body as a whole: per-particle bounces would be averaged away by
            // shape matching (only a few particles touch at a time).
            let n_p = b.x.len() as f32;
            let vpre = b.v_pre.iter().copied().sum::<Vec3>() / n_p;
            let (mut sum_n, mut sum_vel, mut sum_pos, mut cnt, mut e) = (Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, 0.0f32, 0.0f32);
            for i in 0..b.x.len() {
                b.v[i] = (b.x[i] - b.xp[i]) / H;
                if let Some(c) = b.contact[i] {
                    let vn_i = (b.v_pre[i] - c.vel).dot(c.n);
                    if vn_i < -thr && b.p.body == BodyType::Squishy {
                        // Soft bodies bounce per particle: the hit side stops and squashes
                        // while the rest keeps going, and the springs push it back out.
                        let target = c.vel.dot(c.n) - c.bounce.clamp(0.0, 1.0) * vn_i;
                        let vn = b.v[i].dot(c.n);
                        if target > vn {
                            b.v[i] += c.n * (target - vn);
                        }
                    }
                    if vn_i < -thr {
                        sum_n += c.n;
                        sum_vel += c.vel;
                        sum_pos += b.x[i];
                        cnt += 1.0;
                        e = e.max(c.bounce.clamp(0.0, 1.0));
                    }
                }
            }
            if cnt > 0.0 {
                let n = sum_n.normalize_or(Vec3::Z);
                let vo = sum_vel / cnt;
                let vn_pre = (vpre - vo).dot(n);
                if vn_pre < -thr {
                    let vmean = b.v.iter().copied().sum::<Vec3>() / n_p;
                    let target = vo.dot(n) - e * vn_pre;
                    let cur = vmean.dot(n);
                    if target > cur && b.p.body == BodyType::Rigid {
                        for v in &mut b.v {
                            *v += n * (target - cur);
                        }
                    }
                    let speed = -vn_pre;
                    if speed > 1.2 && b.cool <= 0.0 {
                        b.cool = 0.12;
                        self.pending.push(Impact { uid: b.uid, pos: sum_pos / cnt, normal: n, speed, time: self.time });
                    }
                }
            }
            b.update_fit();
        }
        self.time += H;
    }
}

impl App {
    /// F5: start or stop the playtest.
    pub fn phys_toggle(&mut self) {
        if self.phys.is_some() {
            self.phys_stop();
        } else {
            self.phys_start();
        }
    }

    /// Starts the simulation without a message (used by Play mode too).
    pub fn phys_start_quiet(&mut self) {
        if self.phys.is_some() {
            return;
        }
        if self.mode() != crate::sculpt::Mode::Object {
            self.exit_modes();
        }
        self.playing = false;
        let snapshot = self.scene.objects.iter().map(|o| (o.uid, o.pos, o.rot, o.scale, o.visible)).collect();
        self.phys = Some(PhysSim { bodies: Vec::new(), snapshot, acc: 0.0, time: 0.0, paused: false, grab: None, pending: Vec::new(), log: Vec::new(), removed: Vec::new() });
        self.fx.clear();
    }

    pub fn phys_start(&mut self) {
        if self.phys.is_some() {
            return;
        }
        self.phys_start_quiet();
        let dynamic = self.scene.objects.iter().filter(|o| o.physics.as_ref().map_or(false, |p| !p.anchored)).count();
        let msg = match (dynamic, self.mobile) {
            (0, true) => "Nothing unanchored - Add > Physics".to_string(),
            (0, false) => "Playtest - nothing is unanchored. Add > Physics > Part, or enable Physics on an object".to_string(),
            (n, true) => format!("Playtest: {n} part(s) - drag to throw"),
            (n, false) => format!("Playtest: {n} unanchored part(s) - drag them to throw, F5 or Esc to stop"),
        };
        self.toast(msg);
    }

    /// Stops the playtest and puts every object back where it started.
    pub fn phys_stop(&mut self) {
        if self.phys.is_none() {
            return;
        }
        self.phys_stop_quiet();
        self.toast(if self.mobile { "Stopped - everything is back" } else { "Playtest stopped - everything is back where it started" });
    }

    /// Stops the simulation and restores every object, without a message.
    pub fn phys_stop_quiet(&mut self) {
        let Some(sim) = self.phys.take() else { return };
        for o in &mut self.scene.objects {
            o.sim = None;
            if let Some(&(_, p, r, s, v)) = sim.snapshot.iter().find(|t| t.0 == o.uid) {
                o.pos = p;
                o.rot = r;
                o.scale = s;
                o.visible = v;
            }
        }
        self.fx.clear();
    }

    /// The scene as it was before the playtest (for saving while playing).
    pub fn scene_at_rest(&self) -> crate::scene::Scene {
        let mut sc = self.scene.clone();
        if let Some(sim) = &self.phys {
            for o in &mut sc.objects {
                o.sim = None;
                if let Some(&(_, p, r, s, v)) = sim.snapshot.iter().find(|t| t.0 == o.uid) {
                    o.pos = p;
                    o.rot = r;
                    o.scale = s;
                    o.visible = v;
                }
            }
        }
        sc
    }

    /// Adds bodies for new unanchored objects, drops bodies whose object is gone.
    fn phys_sync(&mut self) {
        let Some(sim) = self.phys.as_mut() else { return };
        sim.bodies.retain(|b| {
            self.scene.objects.iter().any(|o| o.uid == b.uid && o.visible && o.physics.as_ref().map_or(false, |p| !p.anchored))
        });
        for o in &mut self.scene.objects {
            let Some(p) = o.physics.as_ref() else { continue };
            if p.anchored || !o.visible || !o.kind.is_mesh() || sim.removed.contains(&o.uid) {
                if p.anchored {
                    o.sim = None;
                }
                continue;
            }
            match sim.bodies.iter_mut().find(|b| b.uid == o.uid) {
                Some(b) => b.p = p.clone(),
                None => {
                    o.sim = None;
                    if !sim.snapshot.iter().any(|t| t.0 == o.uid) {
                        sim.snapshot.push((o.uid, o.pos, o.rot, o.scale, o.visible));
                    }
                    if let Some(b) = Body::new(o, p) {
                        sim.bodies.push(b);
                    }
                }
            }
        }
    }

    fn phys_statics(&self) -> Vec<Static> {
        let sim = self.phys.as_ref();
        self.scene
            .objects
            .iter()
            .filter(|o| o.visible && o.kind.is_mesh() && o.mesh.is_some())
            .filter(|o| !sim.map_or(false, |s| s.bodies.iter().any(|b| b.uid == o.uid)))
            .filter(|o| o.physics.as_ref().map_or(true, |p| p.anchored))
            .filter(|o| !crate::game::passable(o))
            .filter_map(|o| {
                let collision = o.physics.as_ref().map_or(Collision::Auto, |p| p.collision);
                let col = object_shape(o, collision)?;
                let pts = col.shape.points().into_iter().map(|p| col.center + col.axes * p).collect();
                Some(Static { col, pts, friction: o.physics.as_ref().map_or(0.6, |p| p.friction), bounce: o.physics.as_ref().map(|p| p.bounciness) })
            })
            .collect()
    }

    /// Advances the playtest by `dt` seconds of real time (called every frame).
    pub fn phys_frame(&mut self, dt: f32) {
        if self.phys.as_ref().map_or(true, |s| s.paused) {
            self.fx_update(dt);
            return;
        }
        let speed = self.phys_world.speed.clamp(0.05, 4.0);
        let sim = self.phys.as_mut().unwrap();
        sim.acc = (sim.acc + dt.min(0.1) * speed).min(H * 16.0);
        let n = (sim.acc / H) as usize;
        sim.acc -= n as f32 * H;
        self.phys_advance(n, true);
        self.fx_update(dt * speed);
    }

    /// Runs `n` fixed substeps, then updates the objects and fires effects.
    pub fn phys_advance(&mut self, n: usize, live: bool) {
        self.phys_sync();
        let statics = self.phys_statics();
        let world = self.phys_world;
        let sim = self.phys.as_mut().unwrap();
        for _ in 0..n {
            sim.substep(&statics, &world);
        }
        // Write the bodies back to their objects.
        let mut fell = Vec::new();
        for b in &sim.bodies {
            if let Some(o) = self.scene.objects.iter_mut().find(|o| o.uid == b.uid) {
                let m = b.matrix();
                o.sim = Some(m);
                o.pos = m.w_axis.truncate();
                let (z, y, x) = (Quat::from_mat3(&Mat3::from_quat(b.rot)) * o_rot0(&sim.snapshot, o.uid)).to_euler(EulerRot::ZYX);
                o.rot = vec3(x, y, z) * (180.0 / std::f32::consts::PI);
                if b.c.z < -60.0 {
                    fell.push(b.uid);
                }
            }
        }
        for uid in fell {
            self.phys_remove(uid);
        }
        self.phys_effects(live);
    }

    /// Hides an object for the rest of the playtest.
    fn phys_remove(&mut self, uid: u64) {
        if let Some(sim) = self.phys.as_mut() {
            sim.bodies.retain(|b| b.uid != uid);
            sim.removed.push(uid);
            if sim.grab.as_ref().map_or(false, |g| g.uid == uid) {
                sim.grab = None;
            }
        }
        if let Some(o) = self.scene.objects.iter_mut().find(|o| o.uid == uid) {
            o.visible = false;
            o.sim = None;
        }
    }

    /// Turns impacts into particles, sounds and explosions; emits trails.
    fn phys_effects(&mut self, live: bool) {
        let Some(sim) = self.phys.as_mut() else { return };
        let impacts = std::mem::take(&mut sim.pending);
        let trails: Vec<(TrailFx, Vec3, Vec3, f32)> = sim
            .bodies
            .iter()
            .filter(|b| b.p.trail_fx != TrailFx::None)
            .map(|b| (b.p.trail_fx, b.c, b.velocity(), b.shape.bound()))
            .collect();
        let mut explode = Vec::new();
        for im in &impacts {
            let Some(o) = self.scene.objects.iter().find(|o| o.uid == im.uid) else { continue };
            let Some(p) = o.physics.clone() else { continue };
            let name = o.name.clone();
            if let Some(sim) = self.phys.as_mut() {
                sim.log.push((name, im.speed, im.time));
                if sim.log.len() > 50 {
                    sim.log.remove(0);
                }
            }
            if self.phys_world.vfx && p.impact_fx != ImpactFx::None {
                self.fx.impact(p.impact_fx, im.pos, im.normal, im.speed);
            }
            if live && self.phys_world.sound {
                self.play_sound(p.sound, (im.speed / 7.0).clamp(0.15, 1.0));
            }
            if p.explode && im.speed > 2.0 {
                explode.push((im.uid, im.pos));
            }
        }
        if self.phys_world.vfx {
            for (k, pos, vel, size) in trails {
                self.fx.trail(k, pos, vel, size);
            }
        }
        for (uid, at) in explode {
            if self.phys.as_ref().map_or(true, |s| s.removed.contains(&uid)) {
                continue;
            }
            self.phys_remove(uid);
            if self.phys_world.vfx {
                self.fx.impact(ImpactFx::Explosion, at, Vec3::Z, 12.0);
            }
            if live && self.phys_world.sound {
                self.play_sound(Sound::Boom, 1.0);
            }
            // Blast: push nearby parts away.
            if let Some(sim) = self.phys.as_mut() {
                for b in &mut sim.bodies {
                    let d = b.c - at;
                    let l = d.length();
                    if l < 4.0 {
                        let k = 14.0 * (1.0 - l / 4.0) / b.mass().sqrt();
                        let dir = if l > 1e-3 { d / l } else { Vec3::Z };
                        for v in &mut b.v {
                            *v += (dir + Vec3::Z * 0.5) * k;
                        }
                    }
                }
            }
        }
    }

    /// Starts dragging an unanchored part under the pointer (playtest only).
    pub fn phys_grab(&mut self, ro: Vec3, rd: Vec3, hit: usize) -> bool {
        let uid = self.scene.objects[hit].uid;
        let Some(sim) = self.phys.as_mut() else { return false };
        let Some(b) = sim.bodies.iter().find(|b| b.uid == uid) else { return false };
        // Where the ray meets the body (its collider), else its centre.
        let col = b.collider();
        let mut p = col.center;
        let steps = 200;
        let far = ro.distance(col.center) + col.bound();
        for i in 0..steps {
            let t = far * i as f32 / steps as f32;
            if col.push_out(ro + rd * t).is_some() {
                p = ro + rd * t;
                break;
            }
        }
        let r = Mat3::from_quat(b.rot);
        let local = r.transpose() * (p - b.centroid());
        sim.grab = Some(Grab { uid, local, target: p, depth: (p - ro).dot(rd), target_vel: Vec3::ZERO });
        sim.paused = false;
        true
    }

    pub fn phys_drag(&mut self, ro: Vec3, rd: Vec3) {
        let dt = get_frame_time().clamp(1.0 / 240.0, 0.1);
        if let Some(g) = self.phys.as_mut().and_then(|s| s.grab.as_mut()) {
            let mut t = ro + rd * g.depth;
            if self.phys_world.floor {
                t.z = t.z.max(0.05);
            }
            g.target_vel = g.target_vel * 0.4 + (t - g.target) / dt * 0.6;
            g.target = t;
        }
    }

    pub fn phys_release(&mut self) {
        if let Some(s) = self.phys.as_mut() {
            if let Some(g) = s.grab.take() {
                // Throw it the way the pointer was moving (capped).
                if let Some(b) = s.bodies.iter_mut().find(|b| b.uid == g.uid) {
                    let mut tv = g.target_vel;
                    if tv.length() > 25.0 {
                        tv *= 25.0 / tv.length();
                    }
                    let dv = tv - b.velocity();
                    for v in &mut b.v {
                        *v += dv * 0.85;
                    }
                }
            }
        }
    }
}

impl Part {
    /// A ready-to-drop object for this part.
    pub fn make(self, name: String, at: Vec3) -> Object {
        let (kind, scale, col, preset) = match self {
            Part::Part => (Kind::Cube, vec3(0.6, 0.3, 0.3), 0x8fa3b8, "part"),
            Part::Ball => (Kind::UvSphere, Vec3::splat(0.3), 0xff4d6d, "ball"),
            Part::JellyCube => (Kind::Cube, Vec3::splat(0.4), 0x3bceac, "jelly"),
            Part::SquishyBall => (Kind::UvSphere, Vec3::splat(0.4), 0xb983ff, "squishyball"),
            Part::MetalCrate => (Kind::Cube, Vec3::splat(0.4), 0x8a8f98, "metal"),
            Part::Bomb => (Kind::UvSphere, Vec3::splat(0.3), 0x2a2a30, "bomb"),
            Part::Fireball => (Kind::UvSphere, Vec3::splat(0.25), 0xff7a1a, "fireball"),
            Part::Platform => (Kind::Cube, vec3(2.0, 2.0, 0.15), 0x6b6f78, "platform"),
            Part::Ramp => (Kind::Cube, vec3(2.0, 1.0, 0.08), 0xc69c6d, "ramp"),
        };
        let mut o = Object::new(name, kind);
        o.scale = scale;
        o.color = Color::from_rgba((col >> 16) as u8, (col >> 8) as u8, col as u8, 255);
        o.pos = at;
        match self {
            Part::JellyCube | Part::SquishyBall => {
                o.roughness = 0.15;
                o.smooth = self == Part::SquishyBall;
            }
            Part::MetalCrate => {
                o.metallic = 0.9;
                o.roughness = 0.35;
            }
            Part::Fireball => o.emission = 2.0,
            Part::Platform => o.pos.z = at.z.min(1.2),
            Part::Ramp => {
                o.pos.z = 1.0;
                o.rot = vec3(0.0, -25.0, 0.0);
            }
            _ => {}
        }
        o.physics = Physics::preset(preset);
        if self == Part::Fireball {
            if let Some(p) = o.physics.as_mut() {
                p.velocity = vec3(2.5, 0.0, 2.0);
                p.spin = vec3(0.0, 360.0, 0.0);
            }
        }
        o.touch();
        o
    }
}

fn o_rot0(snap: &[(u64, Vec3, Vec3, Vec3, bool)], uid: u64) -> Quat {
    let r = snap.iter().find(|t| t.0 == uid).map_or(Vec3::ZERO, |t| t.2) * (std::f32::consts::PI / 180.0);
    Quat::from_euler(EulerRot::ZYX, r.z, r.y, r.x)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sim_with(bodies: Vec<Body>) -> PhysSim {
        PhysSim { bodies, snapshot: Vec::new(), acc: 0.0, time: 0.0, paused: false, grab: None, pending: Vec::new(), log: Vec::new(), removed: Vec::new() }
    }

    fn cube_at(z: f32, p: Physics) -> Body {
        let mut o = Object::new("Cube".into(), Kind::Cube);
        o.pos = vec3(0.0, 0.0, z);
        o.scale = Vec3::splat(0.5);
        Body::new(&o, &p).unwrap()
    }

    #[test]
    fn cube_falls_and_rests_on_floor() {
        let mut s = sim_with(vec![cube_at(3.0, Physics { bounciness: 0.0, ..Default::default() })]);
        let w = PhysWorld::default();
        for _ in 0..(240 * 3) {
            s.substep(&[], &w);
        }
        let b = &s.bodies[0];
        assert!((b.c.z - 0.5).abs() < 0.03, "rests on the floor: {}", b.c.z);
        assert!(b.velocity().length() < 0.1);
        assert!(!s.pending.is_empty(), "landing is an impact");
    }

    #[test]
    fn bouncy_ball_bounces() {
        let mut o = Object::new("Ball".into(), Kind::UvSphere);
        o.pos = vec3(0.0, 0.0, 3.0);
        o.scale = Vec3::splat(0.3);
        let b = Body::new(&o, &Physics { bounciness: 0.8, ..Default::default() }).unwrap();
        let mut s = sim_with(vec![b]);
        let w = PhysWorld::default();
        let mut max_after = 0.0f32;
        let mut landed = false;
        for _ in 0..(240 * 2) {
            s.substep(&[], &w);
            let z = s.bodies[0].c.z;
            if z < 0.35 {
                landed = true;
            }
            if landed {
                max_after = max_after.max(z);
            }
        }
        assert!(landed);
        assert!(max_after > 1.2, "bounced back up to {max_after}");
    }

    #[test]
    fn squishy_squashes_on_landing() {
        let p = Physics { body: BodyType::Squishy, squishiness: 0.8, bounciness: 0.2, ..Default::default() };
        let mut s = sim_with(vec![cube_at(2.0, p)]);
        let w = PhysWorld::default();
        let mut min_h = f32::MAX;
        for _ in 0..(240 * 2) {
            s.substep(&[], &w);
            let f = s.bodies[0].fit;
            min_h = min_h.min(f.z_axis.z);
        }
        assert!(min_h < 0.9, "squashed to {min_h}");
        let b = &s.bodies[0];
        assert!(b.c.z > 0.2 && b.c.z < 0.7, "settles near the floor: {}", b.c.z);
    }

    #[test]
    fn stacked_on_anchored_and_other_body() {
        let mut plat = Object::new("Plat".into(), Kind::Cube);
        plat.pos = vec3(0.0, 0.0, 1.0);
        plat.scale = vec3(2.0, 2.0, 0.25);
        let col = object_shape(&plat, Collision::Auto).unwrap();
        let st = Static { pts: col.shape.points().into_iter().map(|p| col.center + col.axes * p).collect(), col, friction: 0.6, bounce: None };
        let a = cube_at(2.5, Physics { bounciness: 0.0, ..Default::default() });
        let b = cube_at(4.0, Physics { bounciness: 0.0, ..Default::default() });
        let mut s = sim_with(vec![a, b]);
        let w = PhysWorld::default();
        for _ in 0..(240 * 4) {
            s.substep(&[st.clone_static()], &w);
        }
        // Platform top is at 1.25; cube half size 0.5.
        assert!((s.bodies[0].c.z - 1.75).abs() < 0.1, "lower cube on platform: {}", s.bodies[0].c.z);
        assert!((s.bodies[1].c.z - 2.75).abs() < 0.15, "upper cube on lower cube: {}", s.bodies[1].c.z);
    }

    impl Static {
        fn clone_static(&self) -> Static {
            Static { col: self.col, pts: self.pts.clone(), friction: self.friction, bounce: self.bounce }
        }
    }
}
