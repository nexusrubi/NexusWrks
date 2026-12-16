//! Rigging: armatures made of bones, armature Edit Mode, Pose Mode, and meshes
//! deformed by bones (parenting with automatic weights), like Blender.
//!
//! Conventions (as in Blender): a bone points along its local +Y axis from head to tail,
//! `roll` turns it about that axis, and pose transforms are in the bone's own space.

use crate::app::*;
use crate::gfx::*;
use crate::scene::*;
use macroquad::prelude::*;
use serde::{Deserialize, Serialize};

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Bone {
    pub name: String,
    /// Rest position in armature space.
    pub head: Vec3,
    pub tail: Vec3,
    /// Degrees about the bone's axis.
    #[serde(default)]
    pub roll: f32,
    /// Index of the parent bone (always lower than this bone's index).
    #[serde(default)]
    pub parent: Option<usize>,
    /// Head stays on the parent's tail.
    #[serde(default)]
    pub connected: bool,
    /// Deforms meshes.
    #[serde(default = "yes")]
    pub deform: bool,
}

impl Bone {
    pub fn new(name: &str, head: Vec3, tail: Vec3, parent: Option<usize>, connected: bool) -> Bone {
        Bone { name: name.into(), head, tail, roll: 0.0, parent, connected, deform: true }
    }
    pub fn length(&self) -> f32 {
        (self.tail - self.head).length()
    }
}

/// A bone's pose relative to its rest position (bone space; rotation in degrees, XYZ Euler).
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct BonePose {
    pub loc: Vec3,
    pub rot: Vec3,
    pub scale: Vec3,
}

impl Default for BonePose {
    fn default() -> Self {
        BonePose { loc: Vec3::ZERO, rot: Vec3::ZERO, scale: Vec3::ONE }
    }
}

pub fn euler_quat(deg: Vec3) -> Quat {
    let r = deg * (std::f32::consts::PI / 180.0);
    Quat::from_euler(EulerRot::ZYX, r.z, r.y, r.x)
}

/// Quaternion to XYZ Euler degrees, kept continuous with `near`.
pub fn quat_euler(q: Quat, near: Vec3) -> Vec3 {
    let (z, y, x) = q.to_euler(EulerRot::ZYX);
    let mut r = [x.to_degrees(), y.to_degrees(), z.to_degrees()];
    for k in 0..3 {
        while r[k] - near[k] > 180.0 {
            r[k] -= 360.0;
        }
        while r[k] - near[k] < -180.0 {
            r[k] += 360.0;
        }
    }
    Vec3::from(r)
}

impl BonePose {
    pub fn is_rest(&self) -> bool {
        self.loc.length_squared() < 1e-12 && self.rot.length_squared() < 1e-10 && (self.scale - Vec3::ONE).length_squared() < 1e-12
    }
    pub fn matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, euler_quat(self.rot), self.loc)
    }
    pub fn lerp(&self, o: &BonePose, t: f32) -> BonePose {
        BonePose { loc: self.loc.lerp(o.loc, t), rot: self.rot.lerp(o.rot, t), scale: self.scale.lerp(o.scale, t) }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Armature {
    pub bones: Vec<Bone>,
    #[serde(default)]
    pub pose: Vec<BonePose>,
    /// Draw bones on top of meshes.
    #[serde(default = "yes")]
    pub in_front: bool,
}

impl Armature {
    pub fn single() -> Armature {
        Armature { bones: vec![Bone::new("Bone", Vec3::ZERO, vec3(0.0, 0.0, 1.0), None, false)], pose: vec![BonePose::default()], in_front: true }
    }

    /// A simple human skeleton (about 1.8 m tall, facing -Y), with Blender-style .L/.R names.
    pub fn human() -> Armature {
        let mut a = Armature { bones: Vec::new(), pose: Vec::new(), in_front: true };
        let add = |a: &mut Armature, n: &str, h: [f32; 3], t: [f32; 3], p: Option<&str>, c: bool| {
            let parent = p.and_then(|p| a.find(p));
            a.bones.push(Bone::new(n, Vec3::from(h), Vec3::from(t), parent, c));
        };
        add(&mut a, "hips", [0.0, 0.0, 0.95], [0.0, 0.0, 1.1], None, false);
        add(&mut a, "spine", [0.0, 0.0, 1.1], [0.0, 0.0, 1.3], Some("hips"), true);
        add(&mut a, "chest", [0.0, 0.0, 1.3], [0.0, 0.0, 1.48], Some("spine"), true);
        add(&mut a, "neck", [0.0, 0.0, 1.48], [0.0, 0.0, 1.58], Some("chest"), true);
        add(&mut a, "head", [0.0, 0.0, 1.58], [0.0, 0.0, 1.82], Some("neck"), true);
        for (sx, side) in [(1.0f32, "L"), (-1.0, "R")] {
            let n = |b: &str| format!("{b}.{side}");
            add(&mut a, &n("shoulder"), [0.04 * sx, 0.0, 1.45], [0.18 * sx, 0.0, 1.45], Some("chest"), false);
            add(&mut a, &n("upper_arm"), [0.18 * sx, 0.0, 1.45], [0.46 * sx, 0.0, 1.45], Some(&n("shoulder")), true);
            add(&mut a, &n("forearm"), [0.46 * sx, 0.0, 1.45], [0.72 * sx, 0.0, 1.45], Some(&n("upper_arm")), true);
            add(&mut a, &n("hand"), [0.72 * sx, 0.0, 1.45], [0.84 * sx, 0.0, 1.45], Some(&n("forearm")), true);
            add(&mut a, &n("thigh"), [0.1 * sx, 0.0, 0.95], [0.1 * sx, 0.0, 0.52], Some("hips"), false);
            add(&mut a, &n("shin"), [0.1 * sx, 0.0, 0.52], [0.1 * sx, 0.02, 0.09], Some(&n("thigh")), true);
            add(&mut a, &n("foot"), [0.1 * sx, 0.02, 0.09], [0.1 * sx, -0.14, 0.02], Some(&n("shin")), true);
        }
        a.sync_pose();
        a
    }

    pub fn find(&self, name: &str) -> Option<usize> {
        self.bones.iter().position(|b| b.name == name)
    }

    pub fn unique_bone_name(&self, base: &str) -> String {
        if self.find(base).is_none() {
            return base.to_string();
        }
        (1..).map(|i| format!("{base}.{i:03}")).find(|n| self.find(n).is_none()).unwrap()
    }

    pub fn sync_pose(&mut self) {
        self.pose.resize(self.bones.len(), BonePose::default());
    }

    /// Bone rest matrix (armature space): origin at the head, +Y along the bone.
    pub fn rest(&self, i: usize) -> Mat4 {
        let b = &self.bones[i];
        let d = (b.tail - b.head).normalize_or(Vec3::Y);
        let q = Quat::from_rotation_arc(Vec3::Y, d) * Quat::from_rotation_y(b.roll.to_radians());
        Mat4::from_rotation_translation(q, b.head)
    }

    /// Posed bone matrices (armature space).
    pub fn pose_mats(&self) -> Vec<Mat4> {
        let n = self.bones.len();
        let rests: Vec<Mat4> = (0..n).map(|i| self.rest(i)).collect();
        let mut out: Vec<Mat4> = Vec::with_capacity(n);
        for i in 0..n {
            let b = &self.bones[i];
            let mut pm = self.pose.get(i).copied().unwrap_or_default();
            if b.connected {
                pm.loc = Vec3::ZERO;
            }
            let m = match b.parent.filter(|&p| p < i) {
                Some(p) => out[p] * rests[p].inverse() * rests[i] * pm.matrix(),
                None => rests[i] * pm.matrix(),
            };
            out.push(m);
        }
        out
    }

    /// The parent's posed frame times this bone's rest offset: the space its pose acts in.
    pub fn pose_base(&self, i: usize, mats: &[Mat4]) -> Mat4 {
        match self.bones[i].parent.filter(|&p| p < i) {
            Some(p) => mats[p] * self.rest(p).inverse() * self.rest(i),
            None => self.rest(i),
        }
    }

    /// Skinning matrices: rest → posed (armature space).
    pub fn skin_mats(&self) -> Vec<Mat4> {
        self.pose_mats().iter().enumerate().map(|(i, m)| *m * self.rest(i).inverse()).collect()
    }

    /// Posed (head, tail) of every bone (armature space).
    pub fn posed_joints(&self) -> Vec<(Vec3, Vec3)> {
        self.pose_mats()
            .iter()
            .zip(&self.bones)
            .map(|(m, b)| (m.transform_point3(Vec3::ZERO), m.transform_point3(vec3(0.0, b.length(), 0.0))))
            .collect()
    }

    /// Keeps connected heads on their parents' tails.
    pub fn fix_connected(&mut self) {
        for i in 0..self.bones.len() {
            if let Some(p) = self.bones[i].parent.filter(|&p| p < i) {
                if self.bones[i].connected {
                    self.bones[i].head = self.bones[p].tail;
                }
            }
        }
    }

    pub fn is_ancestor(&self, a: usize, mut b: usize) -> bool {
        while let Some(p) = self.bones[b].parent {
            if p == a {
                return true;
            }
            if p >= b {
                return false;
            }
            b = p;
        }
        false
    }

    /// Removes bones; their children move up to the nearest surviving ancestor.
    pub fn remove_bones(&mut self, del: &[bool]) {
        let n = self.bones.len();
        let mut map = vec![None; n];
        let mut k = 0;
        for i in 0..n {
            if !del.get(i).copied().unwrap_or(false) {
                map[i] = Some(k);
                k += 1;
            }
        }
        let survivor = |mut p: Option<usize>| -> Option<usize> {
            while let Some(pi) = p {
                if map[pi].is_some() {
                    return map[pi];
                }
                p = self.bones[pi].parent;
            }
            None
        };
        let mut bones = Vec::new();
        let mut pose = Vec::new();
        for i in 0..n {
            if map[i].is_none() {
                continue;
            }
            let mut b = self.bones[i].clone();
            let direct = b.parent.map_or(false, |p| map[p].is_some());
            b.parent = survivor(b.parent);
            if !direct {
                b.connected = false;
            }
            bones.push(b);
            pose.push(self.pose.get(i).copied().unwrap_or_default());
        }
        self.bones = bones;
        self.pose = pose;
    }
}

/// A mesh bound to an armature.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Skin {
    /// Name of the armature object.
    pub armature: String,
    /// Mesh object space → armature space at bind time.
    pub bind: Mat4,
    /// Per vertex: (bone index, weight), weights sum to 1.
    pub weights: Vec<Vec<(u16, f32)>>,
}

fn seg_dist3(p: Vec3, a: Vec3, b: Vec3) -> f32 {
    let ab = b - a;
    let t = if ab.length_squared() < 1e-12 { 0.0 } else { ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0) };
    (a + ab * t - p).length()
}

/// Automatic weights from distance to each deforming bone (armature-space points, rest pose).
pub fn auto_weights(arm: &Armature, pts: &[Vec3]) -> Vec<Vec<(u16, f32)>> {
    let bones: Vec<(usize, Vec3, Vec3, f32)> = arm.bones.iter().enumerate().filter(|(_, b)| b.deform).map(|(i, b)| (i, b.head, b.tail, b.length().max(1e-4))).collect();
    pts.iter()
        .map(|p| {
            let mut ws: Vec<(u16, f32)> = bones
                .iter()
                .map(|&(i, h, t, len)| {
                    let d = seg_dist3(*p, h, t) + len * 0.04 + 1e-4;
                    (i as u16, 1.0 / (d * d * d * d))
                })
                .collect();
            ws.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
            ws.truncate(4);
            let sum: f32 = ws.iter().map(|w| w.1).sum();
            if sum <= 0.0 {
                return Vec::new();
            }
            ws.iter_mut().for_each(|w| w.1 /= sum);
            ws.retain(|w| w.1 > 0.03);
            let sum: f32 = ws.iter().map(|w| w.1).sum();
            ws.iter_mut().for_each(|w| w.1 /= sum);
            ws
        })
        .collect()
}

/// Deformed vertex positions (mesh object space).
pub fn skin_verts(verts: &[Vec3], skin: &Skin, arm: &Armature, arm_mat: Mat4, mesh_mat: Mat4) -> Vec<Vec3> {
    let k = arm.skin_mats();
    let back = mesh_mat.inverse() * arm_mat;
    let computed;
    let weights = if skin.weights.len() == verts.len() {
        &skin.weights
    } else {
        // The mesh changed since binding: weight the new vertices automatically.
        let pts: Vec<Vec3> = verts.iter().map(|v| skin.bind.transform_point3(*v)).collect();
        computed = auto_weights(arm, &pts);
        &computed
    };
    verts
        .iter()
        .zip(weights)
        .map(|(v, ws)| {
            let a = skin.bind.transform_point3(*v);
            let mut acc = Vec3::ZERO;
            let mut wsum = 0.0;
            for &(b, w) in ws {
                if let Some(m) = k.get(b as usize) {
                    acc += m.transform_point3(a) * w;
                    wsum += w;
                }
            }
            let p = if wsum < 1e-6 { a } else { acc + a * (1.0 - wsum).max(0.0) };
            back.transform_point3(p)
        })
        .collect()
}

// ---------------------------------------------------------------- app state

pub struct RigState {
    pub obj: usize,
    /// Armature Edit Mode (else Pose Mode).
    pub edit: bool,
    /// Selected heads / tails (Edit Mode). In Pose Mode a bone is selected when its tail is.
    pub head: Vec<bool>,
    pub tail: Vec<bool>,
    pub active: Option<usize>,
    /// Edit Mode was entered from Pose Mode (Tab returns there).
    pub from_pose: bool,
}

impl RigState {
    pub fn bone_selected(&self, i: usize) -> bool {
        if self.edit {
            self.head.get(i).copied().unwrap_or(false) && self.tail.get(i).copied().unwrap_or(false)
        } else {
            self.tail.get(i).copied().unwrap_or(false)
        }
    }
    pub fn any(&self) -> bool {
        self.head.iter().chain(&self.tail).any(|s| *s)
    }
    fn resize(&mut self, n: usize) {
        self.head.resize(n, false);
        self.tail.resize(n, false);
        if self.active.map_or(false, |a| a >= n) {
            self.active = None;
        }
    }
    pub fn select_bone(&mut self, i: usize, v: bool) {
        if i < self.head.len() {
            self.head[i] = v;
            self.tail[i] = v;
        }
    }
}

/// Transform start data for bones (see `TDrag`).
#[derive(Clone)]
pub struct RigDrag {
    /// Pose Mode: (bone, starting pose, world rotation of the bone's pose space).
    pub pose: Vec<(usize, BonePose, Quat)>,
}

/// What a gizmo drag does, for bone transforms.
pub enum Delta {
    Move(Vec3),
    Rotate(Quat),
    Scale(Option<usize>, f32),
}

impl App {
    pub fn in_rig(&self) -> bool {
        self.rig.is_some()
    }
    pub fn in_rig_edit(&self) -> bool {
        self.rig.as_ref().map_or(false, |r| r.edit)
    }
    pub fn in_pose(&self) -> bool {
        self.rig.as_ref().map_or(false, |r| !r.edit)
    }

    pub fn rig_arm(&self) -> Option<(&Object, &Armature, &RigState)> {
        let r = self.rig.as_ref()?;
        let o = self.scene.objects.get(r.obj)?;
        Some((o, o.armature.as_ref()?, r))
    }

    /// Enters armature Edit (`edit`) or Pose Mode on object `i`.
    pub fn enter_rig(&mut self, i: usize, edit: bool) -> Result<(), String> {
        let o = self.scene.objects.get(i).ok_or("No object")?;
        let a = o.armature.as_ref().ok_or("Select an armature")?;
        let n = a.bones.len();
        // Keep the bone selection when switching between Edit and Pose Mode.
        let (head, tail, active, was_pose) = match self.rig.take() {
            Some(r) if r.obj == i => (r.head, r.tail, r.active, !r.edit),
            _ => (vec![false; n], vec![false; n], None, false),
        };
        self.scene.deselect_all();
        self.scene.objects[i].selected = true;
        self.scene.active = Some(i);
        let mut st = RigState { obj: i, edit, head, tail, active, from_pose: edit && was_pose };
        st.resize(n);
        if !edit {
            for k in 0..n {
                let v = st.tail[k] || st.head[k];
                st.select_bone(k, v);
            }
        }
        self.rig = Some(st);
        if let Some(a) = self.scene.objects[i].armature.as_mut() {
            a.sync_pose();
        }
        self.prop_tab = PropTab::Bone;
        Ok(())
    }

    pub fn validate_rig(&mut self) {
        let Some(r) = &mut self.rig else { return };
        match self.scene.objects.get(r.obj).and_then(|o| o.armature.as_ref()) {
            Some(a) => r.resize(a.bones.len()),
            None => self.rig = None,
        }
    }

    pub fn arm_mut(&mut self) -> Option<&mut Armature> {
        let i = self.rig.as_ref()?.obj;
        self.scene.objects.get_mut(i)?.armature.as_mut()
    }

    fn touch_rig(&mut self) {
        if let Some(r) = &self.rig {
            if let Some(o) = self.scene.objects.get_mut(r.obj) {
                o.touch();
            }
        }
    }

    // ------------------------------------------------------------------ world-space bones

    /// World-space (head, tail) of each bone: rest in Edit Mode, posed otherwise.
    pub fn bone_joints_world(&self, o: &Object, edit: bool) -> Vec<(Vec3, Vec3)> {
        let Some(a) = o.armature.as_ref() else { return Vec::new() };
        let m = o.matrix();
        let j = if edit { a.bones.iter().map(|b| (b.head, b.tail)).collect() } else { a.posed_joints() };
        j.into_iter().map(|(h, t)| (m.transform_point3(h), m.transform_point3(t))).collect()
    }

    /// Screen-space hit on a bone of object `o` (distance to the segment).
    pub fn bone_hit(&self, rv: &RenderView, o: &Object, p: Vec2, edit: bool, tol: f32) -> Option<usize> {
        let j = self.bone_joints_world(o, edit);
        let mut best: Option<(f32, usize)> = None;
        for (i, (h, t)) in j.iter().enumerate() {
            if let (Some(a), Some(b)) = (rv.project(*h), rv.project(*t)) {
                let d = crate::app::seg_dist(p, a, b);
                if d < tol && best.map_or(true, |x| d < x.0) {
                    best = Some((d, i));
                }
            }
        }
        best.map(|b| b.1)
    }

    /// Click selection in armature Edit / Pose Mode.
    pub fn rig_pick(&mut self, rv: &RenderView, p: Vec2, shift: bool) {
        let Some((o, a, r)) = self.rig_arm() else { return };
        let tol = if self.ptr.touch { 18.0 } else { 9.0 } * self.s();
        let edit = r.edit;
        // Joints first in Edit Mode.
        let mut joint: Option<(usize, bool)> = None;
        if edit {
            let j = self.bone_joints_world(o, true);
            let mut best = tol;
            for (i, (h, t)) in j.iter().enumerate() {
                for (pt, is_tail) in [(*h, false), (*t, true)] {
                    if let Some(sp) = rv.project(pt) {
                        let d = (sp - p).length();
                        if d < best {
                            best = d;
                            joint = Some((i, is_tail));
                        }
                    }
                }
            }
        }
        let bone = if joint.is_none() { self.bone_hit(rv, o, p, edit, tol) } else { None };
        let n = a.bones.len();
        let bones = a.bones.clone();
        let r = self.rig.as_mut().unwrap();
        if !shift {
            r.head.iter_mut().for_each(|s| *s = false);
            r.tail.iter_mut().for_each(|s| *s = false);
        }
        match (joint, bone) {
            (Some((i, is_tail)), _) => {
                let cur = if is_tail { r.tail[i] } else { r.head[i] };
                let v = !(shift && cur);
                // A joint shared by connected bones selects both ends.
                let pos = if is_tail { bones[i].tail } else { bones[i].head };
                for k in 0..n {
                    if (bones[k].head - pos).length() < 1e-5 && (k == i || bones[k].connected || is_tail) {
                        r.head[k] = v;
                    }
                    if (bones[k].tail - pos).length() < 1e-5 && (k == i || !is_tail) {
                        r.tail[k] = v;
                    }
                }
                if is_tail {
                    r.tail[i] = v;
                } else {
                    r.head[i] = v;
                }
                r.active = Some(i);
            }
            (None, Some(i)) => {
                let v = !(shift && r.bone_selected(i) && r.active == Some(i));
                r.select_bone(i, v);
                if edit && v {
                    // The parent's tail is the same point for connected bones.
                    if let Some(pi) = bones[i].parent.filter(|_| bones[i].connected) {
                        r.tail[pi] = true;
                    }
                }
                r.active = if v { Some(i) } else { r.active.filter(|&a| a != i) };
            }
            (None, None) => {}
        }
    }

    pub fn rig_select_all(&mut self, a: Action) {
        let Some(r) = &mut self.rig else { return };
        let any = r.any();
        for k in 0..r.head.len() {
            let v = match a {
                Action::SelAll => !any,
                Action::SelNone => false,
                _ => !r.bone_selected(k),
            };
            r.select_bone(k, v);
        }
    }

    /// Gizmo position: median of the selected joints (Edit) or the active / selected bones' heads (Pose).
    pub fn rig_gizmo(&self) -> Option<Vec3> {
        let (o, _a, r) = self.rig_arm()?;
        let j = self.bone_joints_world(o, r.edit);
        let mut sum = Vec3::ZERO;
        let mut n = 0.0;
        for (i, (h, t)) in j.iter().enumerate() {
            if r.edit {
                if r.head[i] {
                    sum += *h;
                    n += 1.0;
                }
                if r.tail[i] {
                    sum += *t;
                    n += 1.0;
                }
            } else if r.bone_selected(i) {
                if r.active == Some(i) {
                    return Some(*h);
                }
                sum += *h;
                n += 1.0;
            }
        }
        (n > 0.0).then(|| sum / n)
    }

    /// Edit Mode transform starts: virtual vertex ids (bone * 2 + tail) with world positions.
    pub fn rig_edit_starts(&self) -> (Vec<(usize, Vec3)>, Mat4) {
        let Some((o, _a, r)) = self.rig_arm() else { return (Vec::new(), Mat4::IDENTITY) };
        let j = self.bone_joints_world(o, true);
        let mut v = Vec::new();
        for (i, (h, t)) in j.iter().enumerate() {
            if r.head[i] {
                v.push((i * 2, *h));
            }
            if r.tail[i] {
                v.push((i * 2 + 1, *t));
            }
        }
        (v, o.matrix().inverse())
    }

    /// Applies an Edit Mode joint transform (armature-space positions).
    pub fn rig_edit_apply(&mut self, pts: &[(usize, Vec3)]) {
        let Some(a) = self.arm_mut() else { return };
        for &(id, p) in pts {
            let (i, tail) = (id / 2, id % 2 == 1);
            if let Some(b) = a.bones.get_mut(i) {
                if tail {
                    b.tail = p;
                } else {
                    b.head = p;
                }
            }
        }
        // A moved connected head drags its parent's tail along.
        for &(id, _) in pts {
            let i = id / 2;
            if id % 2 == 0 && a.bones.get(i).map_or(false, |b| b.connected) {
                if let Some(p) = a.bones[i].parent {
                    a.bones[p].tail = a.bones[i].head;
                }
            }
        }
        a.fix_connected();
        self.touch_rig();
    }

    /// Pose Mode transform starts.
    pub fn rig_pose_starts(&self) -> RigDrag {
        let Some((o, a, r)) = self.rig_arm() else { return RigDrag { pose: Vec::new() } };
        let mats = a.pose_mats();
        let (_, orot, _) = o.matrix().to_scale_rotation_translation();
        let sel: Vec<usize> = (0..a.bones.len()).filter(|&i| r.bone_selected(i)).collect();
        // Skip bones whose ancestor is also selected (they follow it).
        let roots: Vec<usize> = sel.iter().copied().filter(|&i| !sel.iter().any(|&j| j != i && a.is_ancestor(j, i))).collect();
        RigDrag {
            pose: roots
                .into_iter()
                .map(|i| {
                    let (_, brot, _) = a.pose_base(i, &mats).to_scale_rotation_translation();
                    (i, a.pose.get(i).copied().unwrap_or_default(), orot * brot)
                })
                .collect(),
        }
    }

    /// Applies a Pose Mode gizmo drag.
    pub fn rig_pose_apply(&mut self, rd: &RigDrag, d: &Delta) {
        let Some(a) = self.arm_mut() else { return };
        for &(i, p0, base) in &rd.pose {
            let connected = a.bones[i].connected;
            let mut p = p0;
            match d {
                Delta::Move(w) => {
                    if connected {
                        continue;
                    }
                    p.loc = p0.loc + base.inverse() * *w;
                }
                Delta::Rotate(q) => {
                    let r0 = euler_quat(p0.rot);
                    let local = base.inverse() * *q * base * r0;
                    p.rot = quat_euler(local.normalize(), p0.rot);
                }
                Delta::Scale(axis, f) => match axis {
                    None => p.scale = p0.scale * *f,
                    Some(ax) => {
                        // World axis → the bone's closest local axis.
                        let w = [Vec3::X, Vec3::Y, Vec3::Z][*ax];
                        let rq = base * euler_quat(p0.rot);
                        let l = rq.inverse() * w;
                        let k = if l.x.abs() >= l.y.abs() && l.x.abs() >= l.z.abs() { 0 } else if l.y.abs() >= l.z.abs() { 1 } else { 2 };
                        p.scale[k] = p0.scale[k] * *f;
                    }
                },
            }
            if let Some(slot) = a.pose.get_mut(i) {
                *slot = p;
            }
        }
        self.touch_rig();
    }

    // ------------------------------------------------------------------ operators

    pub fn rig_extrude(&mut self) {
        let Some((_, a, r)) = self.rig_arm() else { return };
        let tails: Vec<usize> = (0..a.bones.len()).filter(|&i| r.tail[i]).collect();
        if tails.is_empty() {
            return self.toast("Select a bone tip (tail) to extrude from");
        }
        self.push_undo();
        let a = self.arm_mut().unwrap();
        let mut new = Vec::new();
        for i in tails {
            let b = a.bones[i].clone();
            let dir = b.tail - b.head;
            let base = b.name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.').to_string();
            let name = a.unique_bone_name(if base.is_empty() { "Bone" } else { &base });
            a.bones.push(Bone::new(&name, b.tail, b.tail + dir.normalize_or(Vec3::Z) * (dir.length() * 0.6).max(0.1), Some(i), true));
            new.push(a.bones.len() - 1);
        }
        a.sync_pose();
        let n = a.bones.len();
        let r = self.rig.as_mut().unwrap();
        r.resize(n);
        r.head.iter_mut().for_each(|s| *s = false);
        r.tail.iter_mut().for_each(|s| *s = false);
        for &k in &new {
            r.tail[k] = true;
        }
        r.active = new.last().copied();
        self.tool = Tool::Move;
        self.touch_rig();
        self.toast(format!("Extruded {} bone(s) - drag the gizmo", new.len()));
    }

    pub fn rig_add_bone(&mut self) {
        if self.rig.is_none() {
            return;
        }
        self.push_undo();
        let a = self.arm_mut().unwrap();
        let name = a.unique_bone_name("Bone");
        a.bones.push(Bone::new(&name, Vec3::ZERO, vec3(0.0, 0.0, 1.0), None, false));
        a.sync_pose();
        let n = a.bones.len();
        let r = self.rig.as_mut().unwrap();
        r.resize(n);
        r.head.iter_mut().for_each(|s| *s = false);
        r.tail.iter_mut().for_each(|s| *s = false);
        r.select_bone(n - 1, true);
        r.active = Some(n - 1);
        self.touch_rig();
    }

    /// Deletes the selected bones without an undo step or messages (MCP).
    pub fn rig_delete_quiet(&mut self) {
        let Some((_, a, r)) = self.rig_arm() else { return };
        let del: Vec<bool> = (0..a.bones.len()).map(|i| r.bone_selected(i)).collect();
        let a = self.arm_mut().unwrap();
        a.remove_bones(&del);
        self.remap_skins_after_delete(&del);
        self.touch_rig();
    }

    pub fn rig_delete(&mut self) {
        let Some((_, a, r)) = self.rig_arm() else { return };
        let del: Vec<bool> = (0..a.bones.len()).map(|i| r.bone_selected(i)).collect();
        let n = del.iter().filter(|d| **d).count();
        if n == 0 {
            return self.toast("Select whole bones to delete");
        }
        if n == a.bones.len() {
            return self.toast("An armature needs at least one bone");
        }
        self.push_undo();
        let a = self.arm_mut().unwrap();
        a.remove_bones(&del);
        let left = a.bones.len();
        self.remap_skins_after_delete(&del);
        let r = self.rig.as_mut().unwrap();
        r.head = vec![false; left];
        r.tail = vec![false; left];
        r.active = None;
        self.touch_rig();
        self.toast(format!("Deleted {n} bone(s)"));
    }

    /// Skinned meshes of the edited armature: drop weights of deleted bones and renumber.
    fn remap_skins_after_delete(&mut self, del: &[bool]) {
        let Some(r) = &self.rig else { return };
        let name = self.scene.objects[r.obj].name.clone();
        let mut map = Vec::new();
        let mut k = 0u16;
        for d in del {
            map.push(if *d { None } else { Some(k) });
            if !*d {
                k += 1;
            }
        }
        for o in &mut self.scene.objects {
            if let Some(s) = o.skin.as_mut().filter(|s| s.armature == name) {
                for ws in &mut s.weights {
                    ws.retain_mut(|w| match map.get(w.0 as usize).copied().flatten() {
                        Some(nb) => {
                            w.0 = nb;
                            true
                        }
                        None => false,
                    });
                    let sum: f32 = ws.iter().map(|w| w.1).sum();
                    if sum > 0.0 {
                        ws.iter_mut().for_each(|w| w.1 /= sum);
                    }
                }
                o.touch();
            }
        }
    }

    pub fn rig_clear_pose(&mut self, what: u8) {
        let Some((_, a, r)) = self.rig_arm() else { return };
        let sel: Vec<usize> = (0..a.bones.len()).filter(|&i| r.bone_selected(i)).collect();
        let ids = if sel.is_empty() { (0..a.bones.len()).collect() } else { sel };
        self.push_undo();
        let a = self.arm_mut().unwrap();
        for i in ids {
            let p = &mut a.pose[i];
            match what {
                0 => p.loc = Vec3::ZERO,
                1 => p.rot = Vec3::ZERO,
                2 => p.scale = Vec3::ONE,
                _ => *p = BonePose::default(),
            }
        }
        self.touch_rig();
    }

    /// Parents the selected meshes to the active armature with automatic weights.
    pub fn parent_to_armature(&mut self, meshes: &[usize], arm: usize) -> Result<usize, String> {
        let ao = self.scene.objects.get(arm).ok_or("No armature")?;
        let a = ao.armature.as_ref().ok_or("The active object must be an armature (select the mesh, then Shift-click the armature)")?;
        if meshes.is_empty() {
            return Err("Select the mesh(es) too".into());
        }
        // Bind in the armature's current pose, as Blender does with its rest pose: apply the rest pose.
        let a = a.clone();
        let am = ao.matrix();
        let ainv = am.inverse();
        let aname = ao.name.clone();
        let mut n = 0;
        for &mi in meshes {
            let o = &self.scene.objects[mi];
            let Some(m) = o.mesh.as_ref() else { continue };
            let bind = ainv * o.matrix();
            let pts: Vec<Vec3> = m.verts.iter().map(|v| bind.transform_point3(*v)).collect();
            let weights = auto_weights(&a, &pts);
            let o = &mut self.scene.objects[mi];
            o.skin = Some(Skin { armature: aname.clone(), bind, weights });
            o.touch();
            n += 1;
        }
        if n == 0 {
            return Err("No mesh selected".into());
        }
        Ok(n)
    }

    pub fn ui_parent(&mut self) {
        let Some(ai) = self.scene.active else { return self.toast("Select a mesh, then Shift-click the armature") };
        let meshes: Vec<usize> = (0..self.scene.objects.len()).filter(|&i| i != ai && self.scene.objects[i].selected && self.scene.objects[i].mesh.is_some()).collect();
        if self.scene.objects[ai].armature.is_none() {
            return self.toast("The active object must be an armature (select the mesh, then Shift-click the armature)");
        }
        self.push_undo();
        match self.parent_to_armature(&meshes, ai) {
            Ok(n) => self.toast(format!("Parented {n} mesh(es) with automatic weights - pose it in Pose Mode")),
            Err(e) => {
                self.undo.pop();
                self.toast(e)
            }
        }
    }

    pub fn clear_parent(&mut self) {
        let ids: Vec<usize> = (0..self.scene.objects.len()).filter(|&i| self.scene.objects[i].selected && (self.scene.objects[i].skin.is_some() || self.scene.objects[i].parent.is_some())).collect();
        if ids.is_empty() {
            return self.toast("No parented object selected");
        }
        self.push_undo();
        self.scene.update_parents();
        for i in ids {
            let o = &mut self.scene.objects[i];
            o.skin = None;
            o.touch();
            let _ = self.scene.set_parent(i, None);
        }
        self.toast("Parent cleared");
    }

    /// The armature deforming `o` and its matrix, if any.
    pub fn skin_source<'a>(&'a self, o: &'a Object) -> Option<(&'a Skin, &'a Object)> {
        let s = o.skin.as_ref()?;
        let ao = self.scene.objects.iter().find(|x| x.name == s.armature && x.armature.is_some())?;
        Some((s, ao))
    }

    /// Renames an object and keeps skins that point at it.
    pub fn fix_skin_names(&mut self, old: &str, new: &str) {
        for o in &mut self.scene.objects {
            if let Some(s) = o.skin.as_mut() {
                if s.armature == old {
                    s.armature = new.to_string();
                }
            }
        }
    }

    // ------------------------------------------------------------------ drawing

    /// Octahedral bones. `mode`: 0 object, 1 edit, 2 pose.
    pub fn draw_bones(&self, batch: &mut Batch, rv: &RenderView, idx: usize, o: &Object) {
        let Some(a) = o.armature.as_ref() else { return };
        let (mode, rs) = match &self.rig {
            Some(r) if r.obj == idx => (if r.edit { 1 } else { 2 }, Some(r)),
            _ => (0, None),
        };
        let m = o.matrix();
        let mats: Vec<Mat4> = if mode == 1 { (0..a.bones.len()).map(|i| a.rest(i)).collect() } else { a.pose_mats() };
        let obj_sel = o.selected && mode == 0;
        let is_active = self.scene.active == Some(idx);
        let light = -rv.fwd;
        for (i, b) in a.bones.iter().enumerate() {
            let len = b.length();
            if len < 1e-6 {
                continue;
            }
            let bm = m * mats[i];
            let w = len * 0.1;
            let pt = |x: f32, y: f32, z: f32| bm.transform_point3(vec3(x, y, z));
            let h = pt(0.0, 0.0, 0.0);
            let t = pt(0.0, len, 0.0);
            let ring = [pt(w, w, 0.0), pt(0.0, w, w), pt(-w, w, 0.0), pt(0.0, w, -w)];
            let sel = rs.map_or(false, |r| r.bone_selected(i));
            let act = rs.map_or(false, |r| r.active == Some(i));
            let base = match mode {
                2 if act => hex(0x8fd0ff),
                2 if sel => hex(0x4f9ae0),
                2 => hex(0x7d8ca3),
                1 if act => hex(0xffcf8a),
                1 if sel => hex(0xf09c4a),
                _ => if Theme::dark() { hex(0xa0a0a0) } else { hex(0x8a8a8a) },
            };
            let mut faces = Vec::new();
            for k in 0..4 {
                let (r0, r1) = (ring[k], ring[(k + 1) % 4]);
                faces.push([h, r1, r0]);
                faces.push([t, r0, r1]);
            }
            for f in faces {
                let n = (f[1] - f[0]).cross(f[2] - f[0]).normalize_or_zero();
                // Bones drawn in front skip back faces themselves.
                let c = (f[0] + f[1] + f[2]) / 3.0;
                let facing = n.dot(-rv.view_dir_at(c)) > 0.0;
                if a.in_front && !facing {
                    continue;
                }
                let l = 0.55 + 0.45 * n.dot(light).abs();
                batch.tri(f[0], f[1], f[2], Color::new(base.r * l, base.g * l, base.b * l, 1.0));
            }
            let mut edges = Vec::new();
            for k in 0..4 {
                edges.push((h, ring[k]));
                edges.push((ring[k], t));
                edges.push((ring[k], ring[(k + 1) % 4]));
            }
            let outline = if obj_sel {
                if is_active { Theme::active() } else { Theme::sel() }
            } else if mode == 2 && sel {
                hex(0x2a6fd0)
            } else if mode == 1 && sel {
                hex(0xb8641c)
            } else {
                hex(0x101010)
            };
            self.ribbons(batch, rv, &edges, if obj_sel || sel { 1.6 } else { 1.0 }, outline);
            // Relationship line to an unconnected parent.
            if let Some(p) = b.parent.filter(|&p| p < i && !b.connected) {
                let pt_tail = (m * mats[p]).transform_point3(vec3(0.0, a.bones[p].length(), 0.0));
                self.ribbons(batch, rv, &[(pt_tail, h)], 0.8, Color::new(0.0, 0.0, 0.0, 0.5));
            }
        }
    }

    /// Joint dots in armature Edit Mode (screen space).
    pub fn draw_rig_2d(&self, rv: &RenderView) {
        let Some((o, _a, r)) = self.rig_arm() else { return };
        if !r.edit {
            return;
        }
        let s = self.s();
        for (i, (h, t)) in self.bone_joints_world(o, true).iter().enumerate() {
            for (p, sel) in [(*h, r.head[i]), (*t, r.tail[i])] {
                if let Some(sp) = rv.project(p) {
                    draw_circle(sp.x, sp.y, 4.0 * s, BLACK);
                    draw_circle(sp.x, sp.y, 3.0 * s, if sel { hex(0xffa040) } else { hex(0x404040) });
                }
            }
        }
    }

    // ------------------------------------------------------------------ properties

    /// Properties → Bone tab.
    pub fn props_bone(&mut self, x: f32, y: &mut f32, w: f32) {
        let s = self.s();
        let rh = self.row_h();
        let fs = self.fs();
        let Some((_, a, r)) = self.rig_arm().or_else(|| None) else {
            self.fonts.draw_fit("Enter Edit or Pose Mode on an armature", x + 8.0 * s, *y + rh / 2.0, fs, w - 16.0 * s, Theme::text_dim());
            *y += rh;
            return;
        };
        let edit = r.edit;
        let Some(bi) = r.active.filter(|&b| b < a.bones.len()) else {
            self.fonts.draw_fit("Click a bone to select it", x + 8.0 * s, *y + rh / 2.0, fs, w - 16.0 * s, Theme::text_dim());
            *y += rh;
            return;
        };
        let b = a.bones[bi].clone();
        let pose = a.pose.get(bi).copied().unwrap_or_default();
        let parent_name = b.parent.map(|p| a.bones[p].name.clone());
        // Name box (tap to rename)
        let nr = Rect::new(x, *y, w, rh);
        round_rect(nr, 4.0 * s, Theme::field());
        icon(Icon::Bone, vec2(nr.x + 12.0 * s, nr.center().y), 12.0 * s, Theme::active());
        self.fonts.draw_fit(&b.name, nr.x + 26.0 * s, nr.center().y, fs, nr.w - 32.0 * s, Theme::text());
        if self.click(nr) {
            self.begin_text(crate::files::TextPurpose::RenameBone, b.name.clone());
        }
        *y += rh + 8.0 * s;
        let lw = self.label_w(w);
        let fx = x + lw;
        let fw = w - lw;
        self.fonts.draw_right("Parent", fx - 8.0 * s, *y + rh / 2.0, fs, Theme::text_dim());
        self.fonts.draw_fit(parent_name.as_deref().unwrap_or("(none)"), fx + 6.0 * s, *y + rh / 2.0, fs, fw - 8.0 * s, Theme::text());
        *y += rh + 2.0 * s;
        if b.parent.is_some() {
            if self.checkbox(Rect::new(fx, *y, fw, rh), "Connected", b.connected) {
                self.push_undo();
                let a = self.arm_mut().unwrap();
                a.bones[bi].connected = !b.connected;
                a.fix_connected();
                self.touch_rig();
            }
            *y += rh + 2.0 * s;
        }
        if self.checkbox(Rect::new(fx, *y, fw, rh), "Deform", b.deform) {
            self.push_undo();
            self.arm_mut().unwrap().bones[bi].deform = !b.deform;
            self.touch_rig();
        }
        *y += rh + 8.0 * s;
        let groups: Vec<(&str, usize)> = if edit { vec![("Head", 0), ("Tail", 1)] } else { vec![("Location", 2), ("Rotation", 3), ("Scale", 4)] };
        for (gname, g) in groups {
            for (k, axis) in ["X", "Y", "Z"].iter().enumerate() {
                let v = match g {
                    0 => b.head[k],
                    1 => b.tail[k],
                    2 => pose.loc[k],
                    3 => pose.rot[k],
                    _ => pose.scale[k],
                };
                if k == 0 {
                    self.fonts.draw_right(gname, fx - 8.0 * s, *y + rh / 2.0, fs, Theme::text_dim());
                }
                let rr = Rect::new(fx, *y, fw, rh);
                let id = format!("bone.{bi}.{g}.{k}");
                let res = match g {
                    3 => self.field(&id, rr, axis, v, 0.5, 5.0, 1, "°", -1e5, 1e5, None),
                    4 => self.field(&id, rr, axis, v, 0.005, 0.1, 3, "", -1e4, 1e4, None),
                    _ => self.field(&id, rr, axis, v, 0.01, 0.05, 3, "m", -1e5, 1e5, None),
                };
                if let Some(nv) = res {
                    let a = self.arm_mut().unwrap();
                    match g {
                        0 => a.bones[bi].head[k] = nv,
                        1 => a.bones[bi].tail[k] = nv,
                        2 => a.pose[bi].loc[k] = nv,
                        3 => a.pose[bi].rot[k] = nv,
                        _ => a.pose[bi].scale[k] = nv,
                    }
                    if g <= 1 {
                        if g == 0 && a.bones[bi].connected {
                            if let Some(p) = a.bones[bi].parent {
                                a.bones[p].tail = a.bones[bi].head;
                            }
                        }
                        a.fix_connected();
                    }
                    self.touch_rig();
                }
                *y += rh + 2.0 * s;
            }
            *y += 6.0 * s;
        }
        if edit {
            self.fonts.draw_right("Roll", fx - 8.0 * s, *y + rh / 2.0, fs, Theme::text_dim());
            if let Some(nv) = self.field(&format!("bone.{bi}.roll"), Rect::new(fx, *y, fw, rh), "", b.roll, 0.5, 5.0, 1, "°", -360.0, 360.0, None) {
                self.arm_mut().unwrap().bones[bi].roll = nv;
                self.touch_rig();
            }
            *y += rh + 8.0 * s;
        } else {
            let bw = (w - 8.0 * s) / 2.0;
            if self.button(Rect::new(x, *y, bw, rh), "Clear Pose", false) {
                self.rig_clear_pose(3);
            }
            if self.button(Rect::new(x + bw + 8.0 * s, *y, bw, rh), "Insert Keyframe", false) {
                self.act(Action::InsertKey);
            }
            *y += rh + 8.0 * s;
        }
    }

    /// Properties → Data tab of an armature: bone list.
    pub fn props_armature(&mut self, ai: usize, x: f32, y: &mut f32, w: f32) {
        let s = self.s();
        let rh = self.row_h();
        let fs = self.fs();
        let Some(a) = self.scene.objects[ai].armature.clone() else { return };
        if self.checkbox(Rect::new(x, *y, w, rh), "Show bones in front", a.in_front) {
            self.scene.objects[ai].armature.as_mut().unwrap().in_front = !a.in_front;
        }
        *y += rh + 6.0 * s;
        let skinned = self.scene.objects.iter().filter(|o| o.skin.as_ref().map_or(false, |sk| sk.armature == self.scene.objects[ai].name)).count();
        self.fonts.draw_fit(&format!("{} bones · {} mesh(es) bound", a.bones.len(), skinned), x + 8.0 * s, *y + rh / 2.0, fs * 0.9, w - 16.0 * s, Theme::text_dim());
        *y += rh;
        let in_this = self.rig.as_ref().map_or(false, |r| r.obj == ai);
        // Depth for indentation.
        let depth = |mut i: usize| {
            let mut d = 0;
            while let Some(p) = a.bones[i].parent {
                if p >= i || d > 20 {
                    break;
                }
                d += 1;
                i = p;
            }
            d
        };
        for (i, b) in a.bones.iter().enumerate() {
            let r = Rect::new(x, *y, w, rh * 0.9);
            let sel = in_this && self.rig.as_ref().map_or(false, |r| r.bone_selected(i));
            if sel {
                round_rect(r, 3.0 * s, with_alpha(Theme::accent(), 0.4));
            } else if self.hover(r) {
                draw_rectangle(r.x, r.y, r.w, r.h, Theme::row_hover());
            }
            let ix = x + 10.0 * s + depth(i) as f32 * 12.0 * s;
            icon(Icon::Bone, vec2(ix + 6.0 * s, r.center().y), 11.0 * s, Theme::text_dim());
            self.fonts.draw_fit(&b.name, ix + 18.0 * s, r.center().y, fs * 0.92, r.x + r.w - ix - 20.0 * s, Theme::text());
            if self.click(r) {
                if !in_this {
                    let _ = self.enter_rig(ai, false);
                }
                if let Some(rs) = &mut self.rig {
                    rs.head.iter_mut().for_each(|v| *v = false);
                    rs.tail.iter_mut().for_each(|v| *v = false);
                    rs.select_bone(i, true);
                    rs.active = Some(i);
                }
                self.prop_tab = PropTab::Bone;
            }
            *y += rh * 0.9;
        }
        *y += 8.0 * s;
        if !in_this {
            let bw = (w - 8.0 * s) / 2.0;
            if self.button(Rect::new(x, *y, bw, rh), "Edit Bones", false) {
                self.act(Action::SetMode(crate::sculpt::Mode::Edit));
            }
            if self.button(Rect::new(x + bw + 8.0 * s, *y, bw, rh), "Pose", false) {
                self.act(Action::SetMode(crate::sculpt::Mode::Pose));
            }
            *y += rh + 6.0 * s;
        }
    }

    pub fn rename_bone(&mut self, new: &str) -> Result<String, String> {
        let n = new.trim();
        if n.is_empty() {
            return Err("Empty name".into());
        }
        let (bi, cur) = {
            let (_, a, r) = self.rig_arm().ok_or("No armature in Edit / Pose Mode")?;
            let bi = r.active.ok_or("No active bone")?;
            (bi, a.bones[bi].name.clone())
        };
        if cur == n {
            return Ok(cur);
        }
        self.push_undo();
        let a = self.arm_mut().unwrap();
        let n = a.unique_bone_name(n);
        a.bones[bi].name = n.clone();
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rest_points_along_bone() {
        let mut a = Armature::single();
        a.bones[0].tail = vec3(1.0, 0.0, 0.0);
        let m = a.rest(0);
        assert!((m.transform_point3(vec3(0.0, 1.0, 0.0)) - vec3(1.0, 0.0, 0.0)).length() < 1e-5);
        let j = a.posed_joints();
        assert!((j[0].1 - vec3(1.0, 0.0, 0.0)).length() < 1e-5);
    }

    #[test]
    fn pose_rotates_children_and_skin() {
        let mut a = Armature { bones: vec![Bone::new("a", Vec3::ZERO, vec3(0.0, 0.0, 1.0), None, false), Bone::new("b", vec3(0.0, 0.0, 1.0), vec3(0.0, 0.0, 2.0), Some(0), true)], pose: Vec::new(), in_front: true };
        a.sync_pose();
        // Rest pose: skin matrices are identity.
        for k in a.skin_mats() {
            assert!(k.abs_diff_eq(Mat4::IDENTITY, 1e-5));
        }
        // Bend the root 90° about its local X: the chain now points along -Y or +Y.
        a.pose[0].rot = vec3(90.0, 0.0, 0.0);
        let j = a.posed_joints();
        assert!((j[1].1.z).abs() < 1e-4, "{:?}", j);
        assert!((j[1].1.length() - 2.0).abs() < 1e-4);
        // A vertex fully weighted to the child follows it.
        let skin = Skin { armature: "x".into(), bind: Mat4::IDENTITY, weights: vec![vec![(1, 1.0)]] };
        let v = skin_verts(&[vec3(0.0, 0.0, 2.0)], &skin, &a, Mat4::IDENTITY, Mat4::IDENTITY);
        assert!((v[0] - j[1].1).length() < 1e-4);
    }

    #[test]
    fn weights_and_delete() {
        let a = Armature::human();
        let w = auto_weights(&a, &[vec3(0.6, 0.0, 1.45), vec3(0.1, 0.0, 0.3)]);
        let hand = a.find("forearm.L").unwrap() as u16;
        assert_eq!(w[0][0].0, hand);
        assert!((w[0].iter().map(|x| x.1).sum::<f32>() - 1.0).abs() < 1e-4);
        let mut b = a.clone();
        let mut del = vec![false; b.bones.len()];
        del[b.find("spine").unwrap()] = true;
        b.remove_bones(&del);
        let chest = b.find("chest").unwrap();
        assert_eq!(b.bones[chest].parent, b.find("hips"));
        assert!(!b.bones[chest].connected);
        for (i, bone) in b.bones.iter().enumerate() {
            assert!(bone.parent.map_or(true, |p| p < i));
        }
    }
}
