//! Scene data: objects (with editable meshes and modifier stacks), keyframes.

use crate::mesh::{self, MeshData, ModSlot};
use macroquad::prelude::*;
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// A process-wide unique number (object ids and mesh revisions).
pub fn next_id() -> u64 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Plane,
    Cube,
    Circle,
    UvSphere,
    IcoSphere,
    Cylinder,
    Cone,
    Torus,
    Grid,
    Capsule,
    /// A custom mesh (made by editing tools or by an AI through MCP).
    Mesh,
    Empty,
    Light,
    Camera,
}

impl Kind {
    pub const PRIMITIVES: [Kind; 10] = [
        Kind::Plane,
        Kind::Cube,
        Kind::Circle,
        Kind::UvSphere,
        Kind::IcoSphere,
        Kind::Cylinder,
        Kind::Cone,
        Kind::Torus,
        Kind::Grid,
        Kind::Capsule,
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
            Kind::Grid => "Grid",
            Kind::Capsule => "Capsule",
            Kind::Mesh => "Mesh",
            Kind::Empty => "Empty",
            Kind::Light => "Light",
            Kind::Camera => "Camera",
        }
    }

    pub fn from_name(s: &str) -> Option<Kind> {
        let s = s.to_ascii_lowercase().replace([' ', '-'], "_");
        Some(match s.as_str() {
            "plane" => Kind::Plane,
            "cube" | "box" => Kind::Cube,
            "circle" => Kind::Circle,
            "sphere" | "uv_sphere" | "uvsphere" => Kind::UvSphere,
            "icosphere" | "ico_sphere" => Kind::IcoSphere,
            "cylinder" => Kind::Cylinder,
            "cone" => Kind::Cone,
            "torus" | "donut" => Kind::Torus,
            "grid" => Kind::Grid,
            "capsule" => Kind::Capsule,
            "mesh" => Kind::Mesh,
            "empty" => Kind::Empty,
            "light" | "point_light" => Kind::Light,
            "camera" => Kind::Camera,
            _ => return None,
        })
    }

    pub fn is_mesh(self) -> bool {
        !matches!(self, Kind::Empty | Kind::Light | Kind::Camera)
    }

    pub fn primitive(self) -> Option<MeshData> {
        Some(match self {
            Kind::Plane => mesh::plane(),
            Kind::Cube => mesh::cube(),
            Kind::Circle => mesh::circle(32),
            Kind::UvSphere => mesh::uv_sphere(32, 16),
            Kind::IcoSphere => mesh::ico_sphere(2),
            Kind::Cylinder => mesh::cylinder(32, 1.0),
            Kind::Cone => mesh::cylinder(32, 0.0),
            Kind::Torus => mesh::torus(48, 12, 1.0, 0.25),
            Kind::Grid => mesh::grid(10),
            Kind::Capsule => mesh::capsule(),
            Kind::Mesh => MeshData::default(),
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Key {
    pub frame: i32,
    pub pos: Vec3,
    pub rot: Vec3,
    pub scale: Vec3,
}

pub mod color_serde {
    use macroquad::prelude::Color;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    pub fn serialize<S: Serializer>(c: &Color, s: S) -> Result<S::Ok, S::Error> {
        [c.r, c.g, c.b, c.a].serialize(s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Color, D::Error> {
        let a = <[f32; 4]>::deserialize(d)?;
        Ok(Color::new(a[0], a[1], a[2], a[3]))
    }
}

fn new_uid() -> u64 {
    next_id()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Object {
    pub name: String,
    pub kind: Kind,
    pub pos: Vec3,
    /// Euler XYZ in degrees (Blender convention).
    pub rot: Vec3,
    pub scale: Vec3,
    #[serde(with = "color_serde")]
    pub color: Color,
    pub metallic: f32,
    pub roughness: f32,
    /// Emission strength (glows in the path tracer).
    #[serde(default)]
    pub emission: f32,
    /// Light power in watts.
    pub energy: f32,
    /// Light radius (soft shadows in the path tracer).
    #[serde(default = "default_radius")]
    pub radius: f32,
    /// Camera focal length in mm.
    pub lens: f32,
    pub visible: bool,
    #[serde(skip)]
    pub selected: bool,
    pub keys: Vec<Key>,
    /// Editable mesh (mesh objects only).
    #[serde(default)]
    pub mesh: Option<MeshData>,
    #[serde(default)]
    pub modifiers: Vec<ModSlot>,
    #[serde(default)]
    pub smooth: bool,
    /// Unique id (stable across undo; renewed on duplicate/load).
    #[serde(skip, default = "new_uid")]
    pub uid: u64,
    /// Changes whenever mesh or modifiers change (for the evaluated-mesh cache).
    #[serde(skip, default = "new_uid")]
    pub rev: u64,
}

fn default_radius() -> f32 {
    0.1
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
            emission: 0.0,
            energy: 1000.0,
            radius: 0.1,
            lens: 50.0,
            visible: true,
            selected: false,
            keys: Vec::new(),
            mesh: kind.primitive(),
            modifiers: Vec::new(),
            smooth: matches!(kind, Kind::UvSphere | Kind::IcoSphere | Kind::Torus | Kind::Capsule),
            uid: next_id(),
            rev: next_id(),
        }
    }

    /// Call after changing `mesh`, `modifiers` or `smooth`.
    pub fn touch(&mut self) {
        self.rev = next_id();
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

#[derive(Clone, Serialize, Deserialize)]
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

    pub fn find(&self, name: &str) -> Option<usize> {
        self.objects.iter().position(|o| o.name == name)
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
