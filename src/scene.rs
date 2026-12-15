//! Scene data: objects, primitive meshes, keyframes.

use macroquad::prelude::*;
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Kind {
    Plane,
    Cube,
    Circle,
    UvSphere,
    IcoSphere,
    Cylinder,
    Cone,
    Torus,
    Empty,
    Light,
    Camera,
}

impl Kind {
    pub const MESHES: [Kind; 8] = [
        Kind::Plane,
        Kind::Cube,
        Kind::Circle,
        Kind::UvSphere,
        Kind::IcoSphere,
        Kind::Cylinder,
        Kind::Cone,
        Kind::Torus,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Plane => "Plane",
            Kind::Cube => "Cube",
            Kind::Circle => "Circle",
            Kind::UvSphere => "Sphere",
            Kind::IcoSphere => "Icosphere",
            Kind::Cylinder => "Cylinder",
            Kind::Cone => "Cone",
            Kind::Torus => "Torus",
            Kind::Empty => "Empty",
            Kind::Light => "Light",
            Kind::Camera => "Camera",
        }
    }

    pub fn is_mesh(self) -> bool {
        !matches!(self, Kind::Empty | Kind::Light | Kind::Camera)
    }
}

/// Local-space geometry of a primitive.
pub struct Geometry {
    pub tris: Vec<[Vec3; 3]>,
    pub edges: Vec<(Vec3, Vec3)>,
    pub verts: usize,
}

fn quad(tris: &mut Vec<[Vec3; 3]>, a: Vec3, b: Vec3, c: Vec3, d: Vec3) {
    tris.push([a, b, c]);
    tris.push([a, c, d]);
}

pub fn build_geometry(kind: Kind) -> Geometry {
    let mut tris = Vec::new();
    let mut edges = Vec::new();
    let mut verts = 0;
    match kind {
        Kind::Plane => {
            let p = [vec3(-1., -1., 0.), vec3(1., -1., 0.), vec3(1., 1., 0.), vec3(-1., 1., 0.)];
            quad(&mut tris, p[0], p[1], p[2], p[3]);
            for i in 0..4 {
                edges.push((p[i], p[(i + 1) % 4]));
            }
            verts = 4;
        }
        Kind::Cube => {
            let v = |x: f32, y: f32, z: f32| vec3(x, y, z);
            let c = [
                v(-1., -1., -1.), v(1., -1., -1.), v(1., 1., -1.), v(-1., 1., -1.),
                v(-1., -1., 1.), v(1., -1., 1.), v(1., 1., 1.), v(-1., 1., 1.),
            ];
            let faces = [[0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]];
            for f in faces {
                quad(&mut tris, c[f[0]], c[f[1]], c[f[2]], c[f[3]]);
            }
            for i in 0..4 {
                edges.push((c[i], c[(i + 1) % 4]));
                edges.push((c[i + 4], c[(i + 1) % 4 + 4]));
                edges.push((c[i], c[i + 4]));
            }
            verts = 8;
        }
        Kind::Circle => {
            let n = 32;
            let pts: Vec<Vec3> = (0..n).map(|i| ring_pt(i, n, 1.0, 0.0)).collect();
            for i in 0..n {
                edges.push((pts[i], pts[(i + 1) % n]));
            }
            verts = n;
        }
        Kind::UvSphere => {
            let (seg, rings) = (32, 16);
            let p = |s: usize, r: usize| {
                let th = r as f32 / rings as f32 * PI;
                let ph = s as f32 / seg as f32 * TAU;
                vec3(th.sin() * ph.cos(), th.sin() * ph.sin(), th.cos())
            };
            for r in 0..rings {
                for s in 0..seg {
                    let (a, b, c, d) = (p(s, r), p(s + 1, r), p(s + 1, r + 1), p(s, r + 1));
                    if r == 0 {
                        tris.push([a, d, c]);
                    } else if r == rings - 1 {
                        tris.push([a, d, b]);
                    } else {
                        quad(&mut tris, a, d, c, b);
                    }
                    if r > 0 {
                        edges.push((a, b));
                    }
                    edges.push((a, d));
                }
            }
            verts = seg * (rings - 1) + 2;
        }
        Kind::IcoSphere => {
            let t = (1.0 + 5f32.sqrt()) / 2.0;
            let mut vs: Vec<Vec3> = [
                (-1., t, 0.), (1., t, 0.), (-1., -t, 0.), (1., -t, 0.),
                (0., -1., t), (0., 1., t), (0., -1., -t), (0., 1., -t),
                (t, 0., -1.), (t, 0., 1.), (-t, 0., -1.), (-t, 0., 1.),
            ]
            .iter()
            .map(|&(x, y, z)| vec3(x, y, z).normalize())
            .collect();
            let mut faces: Vec<[usize; 3]> = vec![
                [0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11],
                [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8],
                [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9],
                [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1],
            ];
            // Two subdivisions, like the default icosphere in Blender.
            for _ in 0..2 {
                let mut nf = Vec::new();
                let mut mid = std::collections::HashMap::new();
                let mut m = |a: usize, b: usize, vs: &mut Vec<Vec3>| -> usize {
                    let key = (a.min(b), a.max(b));
                    *mid.entry(key).or_insert_with(|| {
                        vs.push(((vs[a] + vs[b]) * 0.5).normalize());
                        vs.len() - 1
                    })
                };
                for f in &faces {
                    let ab = m(f[0], f[1], &mut vs);
                    let bc = m(f[1], f[2], &mut vs);
                    let ca = m(f[2], f[0], &mut vs);
                    nf.push([f[0], ab, ca]);
                    nf.push([f[1], bc, ab]);
                    nf.push([f[2], ca, bc]);
                    nf.push([ab, bc, ca]);
                }
                faces = nf;
            }
            for f in &faces {
                tris.push([vs[f[0]], vs[f[1]], vs[f[2]]]);
                if f[0] < f[1] { edges.push((vs[f[0]], vs[f[1]])); }
                if f[1] < f[2] { edges.push((vs[f[1]], vs[f[2]])); }
                if f[2] < f[0] { edges.push((vs[f[2]], vs[f[0]])); }
            }
            verts = vs.len();
        }
        Kind::Cylinder | Kind::Cone => {
            let n = 32;
            let top_r = if kind == Kind::Cone { 0.0 } else { 1.0 };
            let bot: Vec<Vec3> = (0..n).map(|i| ring_pt(i, n, 1.0, -1.0)).collect();
            let top: Vec<Vec3> = (0..n).map(|i| ring_pt(i, n, top_r, 1.0)).collect();
            let (cb, ct) = (vec3(0., 0., -1.), vec3(0., 0., 1.));
            for i in 0..n {
                let j = (i + 1) % n;
                quad(&mut tris, bot[i], bot[j], top[j], top[i]);
                tris.push([cb, bot[j], bot[i]]);
                if top_r > 0.0 {
                    tris.push([ct, top[i], top[j]]);
                    edges.push((top[i], top[j]));
                    edges.push((bot[i], top[i]));
                } else if i % 4 == 0 {
                    edges.push((bot[i], top[i]));
                }
                edges.push((bot[i], bot[j]));
            }
            verts = if top_r > 0.0 { 2 * n } else { n + 1 };
        }
        Kind::Torus => {
            let (major, minor, ms, ns) = (1.0, 0.25, 48, 12);
            let p = |i: usize, j: usize| {
                let u = i as f32 / ms as f32 * TAU;
                let v = j as f32 / ns as f32 * TAU;
                let r = major + minor * v.cos();
                vec3(r * u.cos(), r * u.sin(), minor * v.sin())
            };
            for i in 0..ms {
                for j in 0..ns {
                    let (a, b, c, d) = (p(i, j), p(i + 1, j), p(i + 1, j + 1), p(i, j + 1));
                    quad(&mut tris, a, b, c, d);
                    edges.push((a, b));
                    edges.push((a, d));
                }
            }
            verts = ms * ns;
        }
        Kind::Empty => {
            for a in [Vec3::X, Vec3::Y, Vec3::Z] {
                edges.push((-a, a));
            }
        }
        Kind::Light => {
            let n = 16;
            for i in 0..n {
                edges.push((ring_pt(i, n, 0.18, 0.0), ring_pt(i + 1, n, 0.18, 0.0)));
                let a = ring_pt(i, n, 0.18, 0.0);
                let b = ring_pt(i + 1, n, 0.18, 0.0);
                edges.push((vec3(a.x, 0.0, a.y), vec3(b.x, 0.0, b.y)));
                edges.push((vec3(0.0, a.x, a.y), vec3(0.0, b.x, b.y)));
            }
        }
        Kind::Camera => {
            let (w, h, d) = (0.5, 0.28, 1.0);
            let apex = Vec3::ZERO;
            let c = [vec3(-w, -h, -d), vec3(w, -h, -d), vec3(w, h, -d), vec3(-w, h, -d)];
            for i in 0..4 {
                edges.push((apex, c[i]));
                edges.push((c[i], c[(i + 1) % 4]));
            }
            // "Up" triangle like Blender's camera.
            let t = [vec3(-w * 0.6, h * 1.15, -d), vec3(w * 0.6, h * 1.15, -d), vec3(0.0, h * 1.8, -d)];
            for i in 0..3 {
                edges.push((t[i], t[(i + 1) % 3]));
            }
        }
    }
    Geometry { tris, edges, verts }
}

fn ring_pt(i: usize, n: usize, r: f32, z: f32) -> Vec3 {
    let a = i as f32 / n as f32 * TAU;
    vec3(r * a.cos(), r * a.sin(), z)
}

#[derive(Clone, Copy, Debug)]
pub struct Key {
    pub frame: i32,
    pub pos: Vec3,
    pub rot: Vec3,
    pub scale: Vec3,
}

#[derive(Clone, Debug)]
pub struct Object {
    pub name: String,
    pub kind: Kind,
    pub pos: Vec3,
    /// Euler XYZ in degrees (Blender convention).
    pub rot: Vec3,
    pub scale: Vec3,
    pub color: Color,
    pub metallic: f32,
    pub roughness: f32,
    /// Light power in watts.
    pub energy: f32,
    /// Camera focal length in mm.
    pub lens: f32,
    pub visible: bool,
    pub selected: bool,
    pub keys: Vec<Key>,
}

impl Object {
    pub fn new(name: String, kind: Kind) -> Self {
        Object {
            name,
            kind,
            pos: Vec3::ZERO,
            rot: Vec3::ZERO,
            scale: Vec3::ONE,
            color: Color::from_rgba(204, 204, 204, 255),
            metallic: 0.0,
            roughness: 0.5,
            energy: 1000.0,
            lens: 50.0,
            visible: true,
            selected: false,
            keys: Vec::new(),
        }
    }

    pub fn rotation(&self) -> Quat {
        let r = self.rot * (PI / 180.0);
        // Extrinsic XYZ == R = Rz * Ry * Rx
        Quat::from_euler(EulerRot::ZYX, r.z, r.y, r.x)
    }

    pub fn matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rotation(), self.pos)
    }

    pub fn insert_key(&mut self, frame: i32) {
        let k = Key { frame, pos: self.pos, rot: self.rot, scale: self.scale };
        match self.keys.binary_search_by_key(&frame, |k| k.frame) {
            Ok(i) => self.keys[i] = k,
            Err(i) => self.keys.insert(i, k),
        }
    }

    pub fn has_key_at(&self, frame: i32) -> bool {
        self.keys.iter().any(|k| k.frame == frame)
    }

    /// Applies the animation at `frame` (smooth "bezier-like" easing between keys).
    pub fn evaluate(&mut self, frame: f32) {
        if self.keys.is_empty() {
            return;
        }
        let first = self.keys[0];
        let last = *self.keys.last().unwrap();
        let (p, r, s) = if frame <= first.frame as f32 {
            (first.pos, first.rot, first.scale)
        } else if frame >= last.frame as f32 {
            (last.pos, last.rot, last.scale)
        } else {
            let i = self.keys.iter().position(|k| k.frame as f32 > frame).unwrap();
            let (a, b) = (self.keys[i - 1], self.keys[i]);
            let t = (frame - a.frame as f32) / (b.frame - a.frame) as f32;
            let t = t * t * (3.0 - 2.0 * t);
            (a.pos.lerp(b.pos, t), a.rot.lerp(b.rot, t), a.scale.lerp(b.scale, t))
        };
        self.pos = p;
        self.rot = r;
        self.scale = s;
    }
}

#[derive(Clone)]
pub struct Scene {
    pub objects: Vec<Object>,
    pub active: Option<usize>,
}

impl Scene {
    /// Blender-style startup scene: camera, cube, light.
    pub fn default_scene() -> Self {
        let mut cam = Object::new("Camera".into(), Kind::Camera);
        cam.pos = vec3(7.36, -6.93, 4.96);
        cam.rot = vec3(63.6, 0.0, 46.7);
        let mut cube = Object::new("Cube".into(), Kind::Cube);
        cube.selected = true;
        let mut light = Object::new("Light".into(), Kind::Light);
        light.pos = vec3(4.08, 1.0, 5.9);
        light.color = Color::from_rgba(255, 244, 214, 255);
        Scene { objects: vec![cam, cube, light], active: Some(1) }
    }

    pub fn unique_name(&self, base: &str) -> String {
        if !self.objects.iter().any(|o| o.name == base) {
            return base.to_string();
        }
        for i in 1.. {
            let n = format!("{}.{:03}", base, i);
            if !self.objects.iter().any(|o| o.name == n) {
                return n;
            }
        }
        unreachable!()
    }

    pub fn deselect_all(&mut self) {
        for o in &mut self.objects {
            o.selected = false;
        }
    }

    pub fn active_obj(&self) -> Option<&Object> {
        self.active.and_then(|i| self.objects.get(i))
    }

    pub fn selected_count(&self) -> usize {
        self.objects.iter().filter(|o| o.selected).count()
    }
}
