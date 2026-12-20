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
    /// A skeleton of bones (see `rig.rs`).
    Armature,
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
            Kind::Armature => "Armature",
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
            "armature" | "skeleton" | "rig" | "bones" => Kind::Armature,
            _ => return None,
        })
    }

    pub fn is_mesh(self) -> bool {
        !matches!(self, Kind::Empty | Kind::Light | Kind::Camera | Kind::Armature)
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

/// How the animation moves from a keyframe to the next one.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Interp {
    #[default]
    Bezier,
    Linear,
    Constant,
    EaseIn,
    EaseOut,
    Back,
    Bounce,
    Elastic,
}

impl Interp {
    pub const ALL: [Interp; 8] = [Interp::Bezier, Interp::Linear, Interp::Constant, Interp::EaseIn, Interp::EaseOut, Interp::Back, Interp::Bounce, Interp::Elastic];

    pub fn label(self) -> &'static str {
        match self {
            Interp::Bezier => "Bezier",
            Interp::Linear => "Linear",
            Interp::Constant => "Constant",
            Interp::EaseIn => "Ease In",
            Interp::EaseOut => "Ease Out",
            Interp::Back => "Back",
            Interp::Bounce => "Bounce",
            Interp::Elastic => "Elastic",
        }
    }

    pub fn from_name(n: &str) -> Option<Interp> {
        let n = n.to_ascii_lowercase().replace(['_', '-', ' '], "");
        Interp::ALL.into_iter().find(|i| i.label().to_ascii_lowercase().replace(' ', "") == n).or(match n.as_str() {
            "smooth" | "ease" | "easeinout" => Some(Interp::Bezier),
            "step" | "hold" => Some(Interp::Constant),
            _ => None,
        })
    }

    /// Maps 0..1 time to 0..1 progress.
    pub fn apply(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Interp::Bezier => t * t * (3.0 - 2.0 * t),
            Interp::Linear => t,
            Interp::Constant => 0.0,
            Interp::EaseIn => t * t * t,
            Interp::EaseOut => 1.0 - (1.0 - t).powi(3),
            Interp::Back => {
                let c = 1.70158;
                1.0 + (c + 1.0) * (t - 1.0).powi(3) + c * (t - 1.0).powi(2)
            }
            Interp::Bounce => {
                let (n, d) = (7.5625, 2.75);
                if t < 1.0 / d {
                    n * t * t
                } else if t < 2.0 / d {
                    let t = t - 1.5 / d;
                    n * t * t + 0.75
                } else if t < 2.5 / d {
                    let t = t - 2.25 / d;
                    n * t * t + 0.9375
                } else {
                    let t = t - 2.625 / d;
                    n * t * t + 0.984375
                }
            }
            Interp::Elastic => {
                if t <= 0.0 || t >= 1.0 {
                    t
                } else {
                    2f32.powf(-10.0 * t) * ((t * 10.0 - 0.75) * std::f32::consts::TAU / 3.0).sin() + 1.0
                }
            }
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Key {
    pub frame: i32,
    pub pos: Vec3,
    pub rot: Vec3,
    pub scale: Vec3,
    /// Interpolation towards the next keyframe.
    #[serde(default)]
    pub interp: Interp,
    /// Armatures: the pose of every bone at this key.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pose: Vec<crate::rig::BonePose>,
}

impl Key {
    /// Channel 0-8: location XYZ, rotation XYZ, scale XYZ.
    pub fn channel(&self, c: usize) -> f32 {
        match c / 3 {
            0 => self.pos[c % 3],
            1 => self.rot[c % 3],
            _ => self.scale[c % 3],
        }
    }
    pub fn set_channel(&mut self, c: usize, v: f32) {
        match c / 3 {
            0 => self.pos[c % 3] = v,
            1 => self.rot[c % 3] = v,
            _ => self.scale[c % 3] = v,
        }
    }
}

/// An image painted onto a mesh (Texture Paint). UVs come from an automatic per-face atlas.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PaintTexture {
    pub size: u32,
    /// One UV per face corner, faces in order (0..1, origin top-left).
    pub uv: Vec<[f32; 2]>,
    /// Topology the UVs were made for (see `crate::paint::topo_sig`).
    pub sig: u64,
    /// RGBA8 pixels, shared between undo steps until painted on.
    #[serde(with = "png_serde")]
    pub pixels: std::sync::Arc<Vec<u8>>,
}

mod png_serde {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::sync::Arc;
    // Stored as base64 PNG of a square RGBA image; the size is inferred on load.
    pub fn serialize<S: Serializer>(px: &Arc<Vec<u8>>, s: S) -> Result<S::Ok, S::Error> {
        let n = ((px.len() / 4) as f64).sqrt() as u32;
        let img = image::RgbaImage::from_raw(n, n, px.as_ref().clone()).ok_or_else(|| serde::ser::Error::custom("bad texture"))?;
        let mut out = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut out), image::ImageOutputFormat::Png)
            .map_err(serde::ser::Error::custom)?;
        crate::mcp::base64(&out).serialize(s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Arc<Vec<u8>>, D::Error> {
        let b64 = String::deserialize(d)?;
        let bytes = crate::mcp::unbase64(&b64).ok_or_else(|| serde::de::Error::custom("bad base64"))?;
        let img = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).map_err(serde::de::Error::custom)?;
        Ok(Arc::new(img.to_rgba8().into_raw()))
    }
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
    /// Painted texture (Texture Paint mode).
    #[serde(default)]
    pub texture: Option<PaintTexture>,
    /// Changes whenever `texture` pixels change (GPU texture cache).
    #[serde(skip, default = "new_uid")]
    pub tex_rev: u64,
    /// Bones (armature objects only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub armature: Option<crate::rig::Armature>,
    /// Mesh deformed by an armature (parented with automatic weights).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skin: Option<crate::rig::Skin>,
    /// Physics settings (Properties → Physics); `None` = a plain solid object.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub physics: Option<crate::physics::Physics>,
    /// Play-mode behaviours (Properties → Game): coins, spawn points, scripts...
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub behaviors: Vec<crate::game::Behavior>,
    /// Transform set by a running physics playtest (overrides pos/rot/scale).
    #[serde(skip)]
    pub sim: Option<Mat4>,
    /// Unique id (stable across undo; renewed on duplicate/load).
    #[serde(skip, default = "new_uid")]
    pub uid: u64,
    /// Changes whenever mesh or modifiers change (for the evaluated-mesh cache).
    #[serde(skip, default = "new_uid")]
    pub rev: u64,
    /// Parent object (by name). pos/rot/scale stay in world space; the child
    /// keeps `local` (its transform relative to the parent) and follows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// Can't be picked in the viewport (like a Roblox Studio Locked part); still
    /// selectable from the Outliner.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    /// Location, rotation (degrees), scale relative to the parent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local: Option<[Vec3; 3]>,
    /// The world transform the last parent update wrote (a different one means
    /// the child itself was moved, so its `local` is taken again).
    #[serde(skip)]
    pub synced: Option<[Vec3; 3]>,
    /// A timeline sound effect (this object is a speaker that plays it at `frame`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sfx: Option<crate::sfx::Clip>,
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
            texture: None,
            armature: (kind == Kind::Armature).then(crate::rig::Armature::single),
            skin: None,
            physics: None,
            behaviors: Vec::new(),
            sim: None,
            tex_rev: next_id(),
            uid: next_id(),
            rev: next_id(),
            parent: None,
            locked: false,
            local: None,
            synced: None,
            sfx: None,
        }
    }

    pub fn trs(&self) -> [Vec3; 3] {
        [self.pos, self.rot, self.scale]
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
        if let Some(m) = self.sim {
            return m;
        }
        Mat4::from_scale_rotation_translation(self.scale, self.rotation(), self.pos)
    }

    pub fn insert_key(&mut self, frame: i32) {
        let pose = self.armature.as_ref().map(|a| a.pose.clone()).unwrap_or_default();
        // A child's keys are relative to its parent, so it moves along with it.
        let [pos, rot, scale] = match (&self.parent, self.local) {
            (Some(_), Some(l)) => l,
            _ => self.trs(),
        };
        let mut k = Key { frame, pos, rot, scale, interp: Interp::Bezier, pose };
        match self.keys.binary_search_by_key(&frame, |k| k.frame) {
            Ok(i) => {
                k.interp = self.keys[i].interp;
                self.keys[i] = k
            }
            Err(i) => self.keys.insert(i, k),
        }
    }

    pub fn has_key_at(&self, frame: i32) -> bool {
        self.keys.iter().any(|k| k.frame == frame)
    }

    /// Applies the animation at `frame` (smooth "bezier-like" easing between keys).
    /// Animated (location, rotation, scale) at `frame`, if the object has keyframes.
    pub fn sample(&self, frame: f32) -> Option<(Vec3, Vec3, Vec3)> {
        let first = self.keys.first()?;
        let last = self.keys.last().unwrap();
        Some(if frame <= first.frame as f32 {
            (first.pos, first.rot, first.scale)
        } else if frame >= last.frame as f32 {
            (last.pos, last.rot, last.scale)
        } else {
            let i = self.keys.iter().position(|k| k.frame as f32 > frame).unwrap();
            let (a, b) = (&self.keys[i - 1], &self.keys[i]);
            let t = a.interp.apply((frame - a.frame as f32) / (b.frame - a.frame) as f32);
            (a.pos.lerp(b.pos, t), a.rot.lerp(b.rot, t), a.scale.lerp(b.scale, t))
        })
    }

    pub fn evaluate(&mut self, frame: f32) {
        if let Some((p, r, s)) = self.sample(frame) {
            if self.parent.is_some() {
                // Relative to the parent: Scene::update_parents places it.
                self.local = Some([p, r, s]);
                self.synced = Some(self.trs());
            } else {
                self.pos = p;
                self.rot = r;
                self.scale = s;
            }
        }
        if let Some(pose) = self.sample_pose(frame) {
            let a = self.armature.as_mut().unwrap();
            if a.pose != pose {
                a.pose = pose;
                self.rev = next_id();
            }
        }
    }

    /// Armatures: the bone pose at `frame`, if keys hold poses.
    pub fn sample_pose(&self, frame: f32) -> Option<Vec<crate::rig::BonePose>> {
        let n = self.armature.as_ref()?.bones.len();
        let keys: Vec<&Key> = self.keys.iter().filter(|k| k.pose.len() == n).collect();
        let first = *keys.first()?;
        let last = *keys.last().unwrap();
        if frame <= first.frame as f32 {
            return Some(first.pose.clone());
        }
        if frame >= last.frame as f32 {
            return Some(last.pose.clone());
        }
        let i = keys.iter().position(|k| k.frame as f32 > frame)?;
        let (a, b) = (keys[i - 1], keys[i]);
        let t = a.interp.apply((frame - a.frame as f32) / (b.frame - a.frame) as f32);
        Some(a.pose.iter().zip(&b.pose).map(|(x, y)| x.lerp(y, t)).collect())
    }
}

/// Half the side of the startup baseplate in metres (a 128 m square).
pub const BASEPLATE_HALF: f32 = 64.0;
/// Where the startup sun sits: high in the south-east sky.
pub const SUN_POS: Vec3 = Vec3::new(30.0, -25.0, 45.0);

#[derive(Clone, Serialize, Deserialize)]
pub struct Scene {
    pub objects: Vec<Object>,
    pub active: Option<usize>,
}

impl Scene {
    /// Startup scene, like a fresh Roblox Studio baseplate: a big grey plate with
    /// a grid, a spawn pad, the sun up in a daylight sky and a camera.
    pub fn default_scene() -> Self {
        let mut cam = Object::new("Camera".into(), Kind::Camera);
        cam.pos = vec3(14.0, -18.0, 9.0);
        cam.rot = vec3(68.0, 0.0, 38.0);
        let mut plate = Object::new("Baseplate".into(), Kind::Cube);
        plate.scale = vec3(BASEPLATE_HALF, BASEPLATE_HALF, 0.5);
        plate.pos = vec3(0.0, 0.0, -0.5);
        plate.color = Color::from_rgba(99, 95, 98, 255);
        plate.roughness = 0.9;
        plate.locked = true;
        let mut spawn = Object::new("SpawnLocation".into(), Kind::Cube);
        spawn.scale = vec3(3.0, 3.0, 0.25);
        spawn.pos = vec3(0.0, 0.0, 0.25);
        spawn.color = Color::from_rgba(163, 162, 165, 255);
        spawn.behaviors.push(crate::game::Behavior::Spawn);
        spawn.selected = true;
        let mut sun = Object::new("Sun".into(), Kind::Light);
        sun.pos = SUN_POS;
        sun.color = Color::from_rgba(255, 246, 226, 255);
        // Far away, so bright enough to light the whole plate in Material view.
        sun.energy = 150_000.0;
        sun.radius = 2.0;
        Scene { objects: vec![cam, plate, spawn, sun], active: Some(2) }
    }

    /// Just a camera and a light (for demos and game templates that build their own ground).
    pub fn camera_and_light() -> Self {
        let mut cam = Object::new("Camera".into(), Kind::Camera);
        cam.pos = vec3(7.36, -6.93, 4.96);
        cam.rot = vec3(63.6, 0.0, 46.7);
        let mut light = Object::new("Light".into(), Kind::Light);
        light.pos = vec3(4.08, 1.0, 5.9);
        light.color = Color::from_rgba(255, 244, 214, 255);
        Scene { objects: vec![cam, light], active: None }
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

    /// Rough memory a copy of the scene takes (meshes and UVs; texture pixels
    /// are shared between copies).
    pub fn approx_bytes(&self) -> usize {
        self.objects
            .iter()
            .map(|o| {
                let m = o.mesh.as_ref().map_or(0, |m| m.verts.len() * 12 + m.faces.iter().map(|f| f.len() * 4 + 24).sum::<usize>() + m.edges.len() * 8);
                let t = o.texture.as_ref().map_or(0, |t| t.uv.len() * 8);
                600 + m + t
            })
            .sum()
    }

    /// Moves children along with their parents (parents first). A child that was
    /// moved by itself since the last update keeps its new place relative to the parent.
    pub fn update_parents(&mut self) {
        if !self.objects.iter().any(|o| o.parent.is_some()) {
            return;
        }
        let idx: std::collections::HashMap<String, usize> = self.objects.iter().enumerate().map(|(i, o)| (o.name.clone(), i)).collect();
        // Depth of each object in its parent chain (a loop counts as no parent).
        let depth = |mut i: usize| -> usize {
            let mut d = 0;
            while let Some(p) = self.objects[i].parent.as_ref().and_then(|p| idx.get(p)) {
                d += 1;
                i = *p;
                if d > 64 {
                    return usize::MAX;
                }
            }
            d
        };
        let mut order: Vec<(usize, usize)> = (0..self.objects.len()).filter(|&i| self.objects[i].parent.is_some()).map(|i| (depth(i), i)).collect();
        order.sort();
        for (d, i) in order {
            let pi = match self.objects[i].parent.as_ref().and_then(|p| idx.get(p)) {
                Some(&p) if d != usize::MAX && p != i => p,
                _ => {
                    // Parent gone (deleted) or a loop: keep the world place.
                    let o = &mut self.objects[i];
                    o.parent = None;
                    o.local = None;
                    o.synced = None;
                    continue;
                }
            };
            let pw = self.objects[pi].matrix();
            let o = &mut self.objects[i];
            if o.sim.is_some() {
                continue;
            }
            let moved = o.synced != Some(o.trs()) || o.local.is_none();
            if moved {
                let l = pw.inverse() * o.matrix();
                let (s, r, t) = l.to_scale_rotation_translation();
                o.local = Some([t, euler_deg(r), s]);
            } else if let Some([lp, lr, ls]) = o.local {
                let r = lr * (PI / 180.0);
                let lm = Mat4::from_scale_rotation_translation(ls, Quat::from_euler(EulerRot::ZYX, r.z, r.y, r.x), lp);
                let (s, r, t) = (pw * lm).to_scale_rotation_translation();
                o.pos = t;
                o.rot = euler_deg(r);
                o.scale = s;
            }
            o.synced = Some(o.trs());
        }
    }

    /// Parents `child` to `parent` keeping its world place (None: unparent).
    pub fn set_parent(&mut self, child: usize, parent: Option<usize>) -> Result<(), String> {
        if let Some(p) = parent {
            // No loops: the parent may not be the child or one of its children.
            let mut q = Some(p);
            let mut n = 0;
            while let Some(i) = q {
                if i == child {
                    return Err(format!("\"{}\" can't be parented to its own child", self.objects[child].name));
                }
                q = self.objects[i].parent.as_ref().and_then(|nm| self.find(nm));
                n += 1;
                if n > 64 {
                    break;
                }
            }
            let pn = self.objects[p].name.clone();
            let o = &mut self.objects[child];
            o.parent = Some(pn);
            o.local = None;
            o.synced = None;
        } else {
            let o = &mut self.objects[child];
            o.parent = None;
            o.local = None;
            o.synced = None;
        }
        self.update_parents();
        Ok(())
    }

    /// Children of `i` (direct only).
    pub fn children(&self, i: usize) -> Vec<usize> {
        let n = &self.objects[i].name;
        (0..self.objects.len()).filter(|&c| self.objects[c].parent.as_deref() == Some(n.as_str())).collect()
    }

    /// After renaming an object: keep its children attached.
    pub fn renamed(&mut self, old: &str, new: &str) {
        for o in &mut self.objects {
            if o.parent.as_deref() == Some(old) {
                o.parent = Some(new.to_string());
            }
        }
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

/// A rotation as Blender-style Euler XYZ degrees.
pub fn euler_deg(q: Quat) -> Vec3 {
    let (z, y, x) = q.to_euler(EulerRot::ZYX);
    vec3(x, y, z) * (180.0 / PI)
}
