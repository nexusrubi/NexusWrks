//! The Animator: a character animation editor for R6 rigs, like Roblox Studio's
//! Animation Editor and Blender's pose mode in one.
//!
//! * Pose by touch: tap a body part to pick it, drag it and the limb swings after
//!   your finger. Rotation rings around the picked joint turn it on one axis,
//!   and Move mode slides it (the torso moves the whole body: jumps, crouches).
//! * Every change keys itself at the playhead (auto key), so there is no "insert
//!   keyframe" step: pose, move the playhead, pose again, press play.
//! * A track per body part shows its keys: tap to pick, drag to retime, change
//!   their easing, copy / paste / mirror whole poses, start from a preset.
//! * Onion skin shows the poses before and after the playhead as outlines.
//! * A reference video plays in step with the timeline, over or behind the 3D
//!   view, to trace real motion (see `videoref.rs`); AIs can watch its frames.

use crate::app::{hit, App, MenuId, RenderView};
use crate::gfx::*;
use crate::r6::PARTS;
use crate::scene::{Interp, Kind};
use macroquad::prelude::*;

#[derive(Clone, Copy, PartialEq)]
pub enum PoseMode {
    Rotate,
    Move,
}

#[derive(Clone, Copy, PartialEq)]
pub enum VideoView {
    /// See-through, over the 3D view: trace the motion.
    Over,
    /// As the 3D view's background, the character in front.
    Behind,
    /// A small player in the corner.
    Corner,
}

impl VideoView {
    pub fn label(self) -> &'static str {
        match self {
            VideoView::Over => "Over the view (trace)",
            VideoView::Behind => "Behind the character",
            VideoView::Corner => "Small, in the corner",
        }
    }
}

pub struct PoseDrag {
    joint: usize,
    /// Ring drag: the world axis it turns around. None: swing / move.
    ring: Option<Vec3>,
    pivot: Vec3,
    start_world: Quat,
    parent_rot: Quat,
    start_local: [Vec3; 3],
    start_ptr: Vec2,
    start_vec: Option<Vec3>,
    moved: bool,
}

pub struct TrackDrag {
    start_x: f32,
    ppf: f32,
    keys: Vec<(u64, i32)>,
    applied: i32,
    scrub: bool,
}

pub struct Animator {
    pub rig: String,
    pub part: Option<&'static str>,
    pub mode: PoseMode,
    /// Selected keys: (joint uid, frame).
    pub sel: Vec<(u64, i32)>,
    pub clip: Option<Vec<(&'static str, [Vec3; 3])>>,
    pub onion: bool,
    pub pdrag: Option<PoseDrag>,
    pub tdrag: Option<TrackDrag>,
    pub video: Option<crate::videoref::VideoRef>,
    pub video_view: VideoView,
    pub video_alpha: f32,
    /// Videos found in the documents folder, for the Video menu.
    pub video_files: Vec<String>,
    pub track_scroll: f32,
}

/// Preset names, in menu order.
pub const PRESET_NAMES: [&str; 9] = ["Idle", "Walk", "Run", "Jump", "Wave", "Dance", "Sit", "Punch", "T-Pose"];

/// Easing names people know (Bezier = smooth in and out).
pub fn ease_name(i: Interp) -> &'static str {
    match i {
        Interp::Bezier => "Smooth",
        Interp::Linear => "Linear",
        Interp::Constant => "Snap (hold)",
        Interp::EaseIn => "Ease In",
        Interp::EaseOut => "Ease Out",
        Interp::Back => "Back",
        Interp::Bounce => "Bounce",
        Interp::Elastic => "Elastic",
    }
}

fn part_color(p: &str) -> Color {
    match p {
        "Head" => hex(0xf5cd30),
        "Torso" => hex(0x0d69ac),
        "Right Arm" | "Left Arm" => hex(0xf5a623),
        _ => hex(0x8fbf3f),
    }
}

/// Object rotation in degrees (Zalinius' XYZ euler) to a quaternion.
fn q_deg(r: Vec3) -> Quat {
    let r = r * (std::f32::consts::PI / 180.0);
    Quat::from_euler(EulerRot::ZYX, r.z, r.y, r.x)
}

fn deg_of(q: Quat) -> Vec3 {
    let (z, y, x) = q.to_euler(EulerRot::ZYX);
    vec3(x, y, z) * (180.0 / std::f32::consts::PI)
}

/// Mirrors a part's local pose left-right (across the character's YZ plane).
fn mirror_pose(l: [Vec3; 3]) -> [Vec3; 3] {
    [vec3(-l[0].x, l[0].y, l[0].z), vec3(l[1].x, -l[1].y, -l[1].z), l[2]]
}

fn mirror_part(p: &'static str) -> &'static str {
    match p {
        "Right Arm" => "Left Arm",
        "Left Arm" => "Right Arm",
        "Right Leg" => "Left Leg",
        "Left Leg" => "Right Leg",
        o => o,
    }
}

fn seg_dist(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

impl App {
    // ------------------------------------------------------------------ rig lookup

    /// Names of the R6 rigs in the scene.
    pub fn rig_names(&self) -> Vec<String> {
        self.scene.objects.iter().filter(|o| o.kind == Kind::Empty).filter_map(|o| o.name.strip_suffix("/Torso").map(String::from)).collect()
    }

    /// The rig an object belongs to, by name ("Rig/Right Arm Mesh" -> "Rig").
    fn rig_of(&self, i: usize) -> Option<String> {
        let n = &self.scene.objects.get(i)?.name;
        let (rig, _) = n.split_once('/')?;
        self.scene.find(&format!("{rig}/Torso")).map(|_| rig.to_string()).or_else(|| self.scene.find(&format!("{n}/Torso")).map(|_| n.clone()))
    }

    /// The joint object of `part` in the open rig.
    pub fn anim_joint(&self, part: &str) -> Option<usize> {
        let a = self.animator.as_ref()?;
        self.scene.find(&format!("{}/{part}", a.rig))
    }

    /// The body part an object belongs to in the open rig.
    fn anim_part_of(&self, i: usize) -> Option<&'static str> {
        let a = self.animator.as_ref()?;
        let n = &self.scene.objects.get(i)?.name;
        let rest = n.strip_prefix(&a.rig)?.strip_prefix('/')?;
        PARTS.iter().copied().find(|p| rest == *p || rest.strip_prefix(*p).is_some_and(|r| r.starts_with(' ')))
    }

    // ------------------------------------------------------------------ open / close

    pub fn open_animator(&mut self) {
        let rigs = self.rig_names();
        let from_sel = self.scene.active.and_then(|i| self.rig_of(i));
        let rig = match from_sel.or_else(|| rigs.first().cloned()) {
            Some(r) => r,
            None => {
                // No character yet: add one in front of the camera.
                let at = vec3(self.view.target.x, self.view.target.y, 0.0);
                match self.mcp_r6(&serde_json::json!({"operation": "create", "location": [at.x, at.y, 0.0]}), true) {
                    Ok(v) => v.get("rig").and_then(|r| r.as_str()).unwrap_or("R6 Rig").to_string(),
                    Err(e) => {
                        self.toast(format!("Couldn't add a character: {e}"));
                        return;
                    }
                }
            }
        };
        let keyed = PARTS.iter().any(|p| self.scene.find(&format!("{rig}/{p}")).is_some_and(|i| !self.scene.objects[i].keys.is_empty()));
        if !keyed && self.frame_end - self.frame_start + 1 > 60 {
            // A Roblox animation is usually a couple of seconds.
            self.frame_end = self.frame_start + 59;
        }
        if !(self.frame_start..=self.frame_end).contains(&self.frame) {
            self.set_frame(self.frame_start);
        }
        // Frame the character.
        if let Some(t) = self.scene.find(&format!("{rig}/Torso")) {
            let p = self.scene.objects[t].pos;
            self.view.target = p + vec3(0.0, 0.0, 0.2);
            self.view.dist = self.view.dist.clamp(9.0, 12.0);
            self.view.cam_view = false;
        }
        self.scene.deselect_all();
        self.edit = None;
        let video = self.animator.take().and_then(|a| a.video);
        self.animator = Some(Animator {
            rig,
            part: None,
            mode: PoseMode::Rotate,
            sel: Vec::new(),
            clip: None,
            onion: true,
            pdrag: None,
            tdrag: None,
            video,
            video_view: VideoView::Over,
            video_alpha: 0.5,
            video_files: Vec::new(),
            track_scroll: 0.0,
        });
        self.playing = false;
        self.toast("Animator: drag a body part to pose it. Poses key themselves at the playhead.");
    }

    pub fn close_animator(&mut self) {
        self.animator = None;
        self.playing = false;
    }

    // ------------------------------------------------------------------ posing

    fn anim_set_local(&mut self, i: usize, l: [Vec3; 3]) {
        let o = &mut self.scene.objects[i];
        o.local = Some(l);
        o.synced = Some(o.trs());
    }

    fn anim_local(&self, i: usize) -> [Vec3; 3] {
        let o = &self.scene.objects[i];
        o.local.unwrap_or([o.pos, o.rot, o.scale])
    }

    fn parent_rot(&self, i: usize) -> Quat {
        self.scene.objects[i].parent.as_ref().and_then(|p| self.scene.find(p)).map(|p| self.scene.objects[p].matrix().to_scale_rotation_translation().1).unwrap_or(Quat::IDENTITY)
    }

    /// Keys a joint at the playhead (auto key).
    fn anim_key(&mut self, i: usize) {
        let f = self.frame;
        self.scene.objects[i].insert_key(f);
        if f > self.frame_end {
            self.frame_end = f;
        }
    }

    /// The rotation rings of the picked joint: (world axis, colour).
    fn anim_rings(&self) -> Option<(usize, Vec3, [Vec3; 3])> {
        let a = self.animator.as_ref()?;
        if a.mode != PoseMode::Rotate {
            return None;
        }
        let j = self.anim_joint(a.part?)?;
        let o = &self.scene.objects[j];
        let q = o.matrix().to_scale_rotation_translation().1;
        Some((j, o.pos, [q * Vec3::X, q * Vec3::Y, q * Vec3::Z]))
    }

    fn ring_radius(&self, rv: &RenderView, pivot: Vec3) -> f32 {
        rv.wpp(pivot) * (62.0 * self.s()).min(self.lay.viewport.h * 0.13)
    }

    fn pose_ring_points(&self, rv: &RenderView, pivot: Vec3, axis: Vec3) -> Vec<Option<Vec2>> {
        let r = self.ring_radius(rv, pivot);
        let u = axis.any_orthonormal_vector();
        let v = axis.cross(u);
        (0..=64).map(|k| {
            let t = k as f32 / 64.0 * std::f32::consts::TAU;
            rv.project(pivot + (u * t.cos() + v * t.sin()) * r)
        }).collect()
    }

    fn ring_hit(&self, rv: &RenderView, p: Vec2) -> Option<Vec3> {
        let (_, pivot, axes) = self.anim_rings()?;
        let tol = if self.ptr.touch { 18.0 } else { 9.0 } * self.s();
        let mut best: Option<(f32, Vec3)> = None;
        for ax in axes {
            let pts = self.pose_ring_points(rv, pivot, ax);
            for w in pts.windows(2) {
                if let (Some(a), Some(b)) = (w[0], w[1]) {
                    let d = seg_dist(p, a, b);
                    if d < tol && best.map_or(true, |(bd, _)| d < bd) {
                        best = Some((d, ax));
                    }
                }
            }
        }
        best.map(|b| b.1)
    }

    /// A press in the 3D view with the Animator open. True: it started a pose drag.
    pub fn anim_press(&mut self, rv: &RenderView, p: Vec2) -> bool {
        if self.animator.is_none() || self.playing {
            return false;
        }
        let ring = self.ring_hit(rv, p);
        let part = if ring.is_some() { self.animator.as_ref().and_then(|a| a.part) } else { self.pick_rig_part(rv, p) };
        let Some(part) = part else { return false };
        let Some(j) = self.anim_joint(part) else { return false };
        if let Some(a) = &mut self.animator {
            if a.part != Some(part) {
                a.part = Some(part);
                a.sel.clear();
            }
        }
        let o = &self.scene.objects[j];
        let pivot = o.pos;
        let start_world = o.matrix().to_scale_rotation_translation().1;
        let start_vec = ring.and_then(|ax| {
            let (ro, rd) = rv.ray(p);
            let den = rd.dot(ax);
            (den.abs() > 1e-3).then(|| ro + rd * ((pivot - ro).dot(ax) / den) - pivot)
        });
        let d = PoseDrag {
            joint: j,
            ring,
            pivot,
            start_world,
            parent_rot: self.parent_rot(j),
            start_local: self.anim_local(j),
            start_ptr: p,
            start_vec,
            moved: false,
        };
        if let Some(a) = &mut self.animator {
            a.pdrag = Some(d);
        }
        true
    }

    /// The rig part under the pointer (picking through any object in front).
    fn pick_rig_part(&self, rv: &RenderView, p: Vec2) -> Option<&'static str> {
        let i = self.pick(rv, p)?;
        self.anim_part_of(i)
    }

    pub fn anim_drag_update(&mut self) {
        let rv = self.main_render_view();
        let p = self.ptr.pos;
        let s = self.s();
        let Some(a) = self.animator.as_mut() else { return };
        let mode = a.mode;
        let Some(d) = a.pdrag.as_mut() else { return };
        if !d.moved {
            if p.distance(d.start_ptr) < 4.0 * s {
                return;
            }
            d.moved = true;
            self.push_undo();
        }
        let Some(a) = self.animator.as_ref() else { return };
        let Some(d) = a.pdrag.as_ref() else { return };
        let fine = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
        let snap = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
        let mut local = d.start_local;
        let screen_angle = |pivot: Vec3| -> f32 {
            let Some(c) = rv.project(pivot) else { return 0.0 };
            let (a0, a1) = (d.start_ptr - c, p - c);
            if a0.length() < 6.0 * s || a1.length() < 6.0 * s {
                return 0.0;
            }
            let mut da = a1.y.atan2(a1.x) - a0.y.atan2(a0.x);
            da = (da + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
            da
        };
        if mode == PoseMode::Move && d.ring.is_none() {
            let w = rv.wpp(d.pivot) * if fine { 0.25 } else { 1.0 };
            let dp = p - d.start_ptr;
            let world = (rv.right * dp.x - rv.up * dp.y) * w;
            local[0] = d.start_local[0] + d.parent_rot.inverse() * world;
        } else {
            let (axis, mut ang) = match d.ring {
                Some(ax) => {
                    let ang = match d.start_vec {
                        Some(v0) if ax.dot(rv.fwd).abs() > 0.2 => {
                            let (ro, rd) = rv.ray(p);
                            let den = rd.dot(ax);
                            if den.abs() > 1e-3 {
                                let v1 = ro + rd * ((d.pivot - ro).dot(ax) / den) - d.pivot;
                                ax.dot(v0.cross(v1)).atan2(v0.dot(v1))
                            } else {
                                0.0
                            }
                        }
                        // Ring seen edge-on: drag across it.
                        _ => {
                            let dp = p - d.start_ptr;
                            (dp.x - dp.y) * 0.012
                        }
                    };
                    (ax, ang)
                }
                // Swing: the limb follows the pointer around its joint.
                None => (rv.fwd, screen_angle(d.pivot)),
            };
            if fine {
                ang *= 0.3;
            }
            if snap {
                let st = 15f32.to_radians();
                ang = (ang / st).round() * st;
            }
            let world = Quat::from_axis_angle(axis.normalize_or_zero(), ang) * d.start_world;
            local[1] = deg_of(d.parent_rot.inverse() * world);
        }
        let j = d.joint;
        self.anim_set_local(j, local);
        self.scene.update_parents();
    }

    pub fn anim_drag_end(&mut self) {
        let Some(d) = self.animator.as_mut().and_then(|a| a.pdrag.take()) else { return };
        if d.moved {
            // A part's first key after the start also keeps its old pose at the start,
            // so it moves from there instead of jumping.
            let first = self.rig_key_frames().first().copied().unwrap_or(self.frame_start).min(self.frame_start);
            if self.scene.objects[d.joint].keys.is_empty() && self.frame > first {
                let now = self.anim_local(d.joint);
                self.anim_set_local(d.joint, d.start_local);
                self.scene.objects[d.joint].insert_key(first);
                self.anim_set_local(d.joint, now);
            }
            self.anim_key(d.joint);
            self.scene.update_parents();
        }
    }

    /// A tap in the 3D view (no drag) with the Animator open.
    pub fn anim_tap(&mut self, rv: &RenderView, p: Vec2) {
        let part = self.pick_rig_part(rv, p);
        if let Some(a) = &mut self.animator {
            a.part = part;
            a.sel.clear();
        }
    }

    // ------------------------------------------------------------------ pose tools

    fn anim_targets(&self) -> Vec<(&'static str, usize)> {
        let part = self.animator.as_ref().and_then(|a| a.part);
        PARTS.iter().copied().filter(|p| part.map_or(true, |q| q == *p)).filter_map(|p| self.anim_joint(p).map(|j| (p, j))).collect()
    }

    fn all_joints(&self) -> Vec<(&'static str, usize)> {
        PARTS.iter().copied().filter_map(|p| self.anim_joint(p).map(|j| (p, j))).collect()
    }

    pub fn anim_key_now(&mut self) {
        self.push_undo();
        let t = self.anim_targets();
        for (_, j) in &t {
            self.anim_key(*j);
        }
        self.toast(format!("Keyed {} at frame {}", if t.len() == 1 { t[0].0 } else { "the whole pose" }, self.frame));
    }

    pub fn anim_delete(&mut self) {
        let Some(a) = self.animator.as_ref() else { return };
        let sel = a.sel.clone();
        self.push_undo();
        let mut n = 0;
        if sel.is_empty() {
            let f = self.frame;
            for (_, j) in self.anim_targets() {
                let o = &mut self.scene.objects[j];
                let before = o.keys.len();
                o.keys.retain(|k| k.frame != f);
                n += before - o.keys.len();
            }
        } else {
            for (uid, f) in sel {
                if let Some(o) = self.scene.objects.iter_mut().find(|o| o.uid == uid) {
                    let before = o.keys.len();
                    o.keys.retain(|k| k.frame != f);
                    n += before - o.keys.len();
                }
            }
        }
        if let Some(a) = &mut self.animator {
            a.sel.clear();
        }
        self.evaluate_all();
        self.toast(if n == 0 { "No keys here to delete".to_string() } else { format!("Deleted {n} key{}", if n == 1 { "" } else { "s" }) });
    }

    pub fn anim_copy(&mut self) {
        let pose: Vec<(&'static str, [Vec3; 3])> = self.all_joints().into_iter().map(|(p, j)| (p, self.anim_local(j))).collect();
        if let Some(a) = &mut self.animator {
            a.clip = Some(pose);
        }
        self.toast("Pose copied: move the playhead and Paste");
    }

    /// Pastes the copied pose (mirrored: swapped left and right) and keys it.
    pub fn anim_paste(&mut self, mirrored: bool) {
        let Some(clip) = self.animator.as_ref().and_then(|a| a.clip.clone()) else {
            self.toast("Copy a pose first");
            return;
        };
        self.push_undo();
        for (p, l) in clip {
            let (p, l) = if mirrored { (mirror_part(p), mirror_pose(l)) } else { (p, l) };
            if let Some(j) = self.anim_joint(p) {
                self.anim_set_local(j, l);
                self.anim_key(j);
            }
        }
        self.scene.update_parents();
    }

    /// Flips the current pose left-right and keys it.
    pub fn anim_mirror(&mut self) {
        let pose: Vec<(&'static str, [Vec3; 3])> = self.all_joints().into_iter().map(|(p, j)| (p, self.anim_local(j))).collect();
        self.push_undo();
        for (p, l) in pose {
            if let Some(j) = self.anim_joint(mirror_part(p)) {
                self.anim_set_local(j, mirror_pose(l));
                self.anim_key(j);
            }
        }
        self.scene.update_parents();
        self.toast("Mirrored the pose (left and right swapped)");
    }

    /// Puts the picked part (or everything) back to its rest pose and keys it.
    pub fn anim_reset(&mut self) {
        self.push_undo();
        for (p, j) in self.anim_targets() {
            let rest = crate::r6::rest_local(p);
            self.anim_set_local(j, [rest, Vec3::ZERO, Vec3::ONE]);
            self.anim_key(j);
        }
        self.scene.update_parents();
    }

    pub fn anim_preset(&mut self, k: usize) {
        let Some(rig) = self.animator.as_ref().map(|a| a.rig.clone()) else { return };
        let name = PRESET_NAMES[k.min(PRESET_NAMES.len() - 1)];
        let at = self.frame.max(self.frame_start);
        match self.mcp_r6(&serde_json::json!({"operation": "preset", "rig": rig, "preset": name, "frame": at}), true) {
            Ok(_) => {
                self.set_frame(at);
                self.evaluate_all();
                self.toast(format!("{name} added from frame {at}: press Play, then change any pose you like"));
            }
            Err(e) => self.toast(e),
        }
    }

    pub fn anim_set_ease(&mut self, ip: Interp) {
        let Some(a) = self.animator.as_ref() else { return };
        let sel = a.sel.clone();
        self.push_undo();
        let mut n = 0;
        let f = self.frame;
        let targets: Vec<(u64, Option<i32>)> = if sel.is_empty() {
            self.anim_targets().into_iter().map(|(_, j)| (self.scene.objects[j].uid, Some(f))).collect()
        } else {
            sel.into_iter().map(|(u, f)| (u, Some(f))).collect()
        };
        for (uid, f) in targets {
            if let Some(o) = self.scene.objects.iter_mut().find(|o| o.uid == uid) {
                for k in o.keys.iter_mut().filter(|k| Some(k.frame) == f) {
                    k.interp = ip;
                    n += 1;
                }
            }
        }
        self.evaluate_all();
        self.toast(if n == 0 { "Pick a key first (or put the playhead on one)".to_string() } else { format!("Easing: {} on {n} key{}", ease_name(ip), if n == 1 { "" } else { "s" }) });
    }

    /// Frames that hold keys of the open rig, sorted.
    fn rig_key_frames(&self) -> Vec<i32> {
        let mut v: Vec<i32> = self.all_joints().iter().flat_map(|(_, j)| self.scene.objects[*j].keys.iter().map(|k| k.frame)).collect();
        v.sort();
        v.dedup();
        v
    }

    pub fn anim_jump_key(&mut self, next: bool) {
        let ks = self.rig_key_frames();
        let f = self.frame;
        let t = if next { ks.iter().copied().find(|&k| k > f) } else { ks.iter().rev().copied().find(|&k| k < f) };
        if let Some(t) = t {
            self.set_frame(t);
        }
    }

    // ------------------------------------------------------------------ world at a frame (onion skin)

    fn world_at(&self, i: usize, f: f32, depth: u8) -> Mat4 {
        let o = &self.scene.objects[i];
        let trs = |l: [Vec3; 3]| Mat4::from_scale_rotation_translation(l[2], q_deg(l[1]), l[0]);
        let sampled = o.sample(f).map(|(p, r, s)| [p, r, s]);
        match o.parent.as_ref().and_then(|p| self.scene.find(p)) {
            Some(pi) if depth < 16 && pi != i => {
                let l = sampled.or(o.local).unwrap_or([Vec3::ZERO, Vec3::ZERO, Vec3::ONE]);
                self.world_at(pi, f, depth + 1) * trs(l)
            }
            _ => trs(sampled.unwrap_or([o.pos, o.rot, o.scale])),
        }
    }

    fn local_bounds(&self, i: usize) -> (Vec3, Vec3) {
        let o = &self.scene.objects[i];
        match &o.mesh {
            Some(m) if !m.verts.is_empty() => {
                let mut lo = Vec3::splat(f32::MAX);
                let mut hi = Vec3::splat(f32::MIN);
                for v in &m.verts {
                    lo = lo.min(*v);
                    hi = hi.max(*v);
                }
                (lo, hi)
            }
            _ => (Vec3::splat(-1.0), Vec3::ONE),
        }
    }

    fn draw_box(&self, rv: &RenderView, m: Mat4, lo: Vec3, hi: Vec3, col: Color, t: f32) {
        let c = |x: bool, y: bool, z: bool| rv.project(m.transform_point3(vec3(if x { hi.x } else { lo.x }, if y { hi.y } else { lo.y }, if z { hi.z } else { lo.z })));
        let pts = [c(false, false, false), c(true, false, false), c(true, true, false), c(false, true, false), c(false, false, true), c(true, false, true), c(true, true, true), c(false, true, true)];
        for (a, b) in [(0, 1), (1, 2), (2, 3), (3, 0), (4, 5), (5, 6), (6, 7), (7, 4), (0, 4), (1, 5), (2, 6), (3, 7)] {
            if let (Some(p), Some(q)) = (pts[a], pts[b]) {
                draw_line(p.x, p.y, q.x, q.y, t, col);
            }
        }
    }

    /// The meshes of the open rig: (part, mesh object index).
    fn rig_meshes(&self) -> Vec<(&'static str, usize)> {
        let Some(a) = self.animator.as_ref() else { return Vec::new() };
        let pre = format!("{}/", a.rig);
        self.scene.objects.iter().enumerate().filter(|(_, o)| o.name.starts_with(&pre) && o.kind != Kind::Empty).filter_map(|(i, _)| self.anim_part_of(i).map(|p| (p, i))).collect()
    }

    // ------------------------------------------------------------------ 3D view overlay

    /// Drawn over the 3D view: onion skins, the picked part, rotation rings, hints.
    pub fn draw_anim_overlay(&mut self, rv: &RenderView) {
        let Some(a) = self.animator.as_ref() else { return };
        let s = self.s();
        let part = a.part;
        let onion = a.onion && !self.playing;
        let meshes = self.rig_meshes();
        if onion {
            let ks = self.rig_key_frames();
            let f = self.frame;
            let prev = ks.iter().rev().copied().find(|&k| k < f);
            let next = ks.iter().copied().find(|&k| k > f);
            for (fr, col) in [(prev, Color::new(1.0, 0.55, 0.2, 0.55)), (next, Color::new(0.25, 0.85, 0.75, 0.55))] {
                if let Some(fr) = fr {
                    for (_, i) in &meshes {
                        let m = self.world_at(*i, fr as f32, 0);
                        let (lo, hi) = self.local_bounds(*i);
                        self.draw_box(rv, m, lo, hi, col, 1.5 * s);
                    }
                }
            }
        }
        // The picked part glows.
        if let Some(p) = part {
            for (q, i) in &meshes {
                if *q == p {
                    let m = self.scene.objects[*i].matrix();
                    let (lo, hi) = self.local_bounds(*i);
                    self.draw_box(rv, m, lo, hi, Color::new(1.0, 1.0, 1.0, 0.95), 2.2 * s);
                }
            }
        } else if !self.playing {
            // Faint outlines so it's clear the parts can be grabbed.
            for (q, i) in &meshes {
                let m = self.scene.objects[*i].matrix();
                let (lo, hi) = self.local_bounds(*i);
                self.draw_box(rv, m, lo, hi, with_alpha(part_color(q), 0.45), 1.2 * s);
            }
        }
        // Rotation rings.
        if !self.playing {
            if let Some((_, pivot, axes)) = self.anim_rings() {
                let dragging = self.animator.as_ref().and_then(|a| a.pdrag.as_ref()).and_then(|d| d.ring);
                let hov = if self.ptr.touch { None } else { self.ring_hit(rv, self.ptr.pos) };
                for (k, ax) in axes.iter().enumerate() {
                    let col = [Theme::x(), Theme::y(), Theme::z()][k];
                    let on = dragging.map_or(false, |d| d.dot(*ax) > 0.999) || hov.map_or(false, |d| d.dot(*ax) > 0.999);
                    if dragging.is_some() && !on {
                        continue;
                    }
                    let pts = self.pose_ring_points(rv, pivot, *ax);
                    let t = if on { 4.0 } else { 2.6 } * s;
                    for w in pts.windows(2) {
                        if let (Some(p), Some(q)) = (w[0], w[1]) {
                            draw_line(p.x, p.y, q.x, q.y, t, col);
                        }
                    }
                }
                if let Some(c) = rv.project(pivot) {
                    draw_circle(c.x, c.y, 4.0 * s, WHITE);
                }
            }
        }
        // A hint line at the top of the view.
        let vp = self.lay.viewport;
        let hint = if self.playing {
            "Playing - tap Pause to keep posing".to_string()
        } else {
            match (part, self.animator.as_ref().map(|a| a.mode)) {
                (None, _) => "Tap a body part to pick it, or drag one to pose it".to_string(),
                (Some(p), Some(PoseMode::Move)) => format!("{p}: drag to move it (the Torso moves the whole body)"),
                (Some(p), _) => format!("{p}: drag the part to swing it, or a ring to turn it one way. Frame {}", self.frame),
            }
        };
        let fs = self.fs() * 0.95;
        let w = self.fonts.width(&hint, fs) + 24.0 * s;
        let r = Rect::new(vp.x + (vp.w - w) / 2.0, vp.y + vp.h - 34.0 * s, w, 26.0 * s);
        if r.w < vp.w - 20.0 * s {
            round_rect(r, 13.0 * s, Color::new(0.06, 0.07, 0.09, 0.72));
            self.fonts.draw_centered(&hint, r.center().x, r.center().y, fs, WHITE);
        }
    }

    // ------------------------------------------------------------------ the Animator panel

    /// Drawn in place of the timeline while the Animator is open.
    pub fn draw_animator(&mut self) {
        let r = self.lay.timeline;
        if r.h <= 1.0 || self.animator.is_none() {
            return;
        }
        let s = self.s();
        let fs = self.fs();
        round_rect(r, 6.0 * s, Theme::region());
        // ---- toolbar (wraps onto a second row when narrow)
        #[derive(Clone, Copy, PartialEq)]
        enum B {
            Close,
            Play,
            Prev,
            Next,
            Frame,
            Shorter,
            Longer,
            Rotate,
            Move,
            Key,
            Delete,
            Copy,
            Paste,
            Mirror,
            Reset,
            Ease,
            Presets,
            Onion,
            Video,
        }
        let a = self.animator.as_ref().unwrap();
        let ease_label = {
            let f = self.frame;
            let sel = a.sel.first().copied();
            let ip = sel.and_then(|(u, fr)| self.scene.objects.iter().find(|o| o.uid == u).and_then(|o| o.keys.iter().find(|k| k.frame == fr)).map(|k| k.interp)).or_else(|| {
                self.anim_targets().first().and_then(|(_, j)| self.scene.objects[*j].keys.iter().find(|k| k.frame == f)).map(|k| k.interp)
            });
            format!("Easing: {}", ip.map_or("-", ease_name))
        };
        let secs = (self.frame_end - self.frame_start + 1) as f32 / self.fps.max(1.0);
        let frame_label = format!("{} / {}  ({secs:.1}s)", self.frame, self.frame_end);
        let items: Vec<(B, String, Option<Icon>)> = vec![
            (B::Close, "Done".into(), None),
            (B::Prev, String::new(), Some(Icon::PrevKey)),
            (B::Play, String::new(), Some(if self.playing { Icon::Pause } else { Icon::Play })),
            (B::Next, String::new(), Some(Icon::NextKey)),
            (B::Frame, frame_label, None),
            (B::Shorter, "-".into(), None),
            (B::Longer, "+".into(), None),
            (B::Rotate, "Rotate".into(), Some(Icon::Rotate)),
            (B::Move, "Move".into(), Some(Icon::Move)),
            (B::Key, "Key".into(), Some(Icon::Key)),
            (B::Delete, "Delete".into(), Some(Icon::Trash)),
            (B::Copy, "Copy".into(), None),
            (B::Paste, "Paste".into(), None),
            (B::Mirror, "Mirror".into(), Some(Icon::Mirror)),
            (B::Reset, "Reset".into(), None),
            (B::Ease, ease_label, Some(Icon::Graph)),
            (B::Presets, "Presets".into(), Some(Icon::List)),
            (B::Onion, "Onion".into(), Some(Icon::Layers)),
            (B::Video, if a.video.is_some() { "Video ✓".into() } else { "Video".into() }, Some(Icon::Camera)),
        ];
        let bh = 28.0 * s;
        let gap = 3.0 * s;
        let pad = 6.0 * s;
        let measure = |items: &Vec<(B, String, Option<Icon>)>| -> f32 {
            items.iter().map(|(_, l, ic)| {
                let tw = if l.is_empty() { 0.0 } else { self.fonts.width(l, fs) + 12.0 * s };
                let iw = if ic.is_some() { bh * if l.is_empty() { 1.1 } else { 0.7 } } else { 0.0 };
                (tw + iw).max(bh) + gap
            }).sum()
        };
        // Too wide for one row: icons only (the hint line says what's picked).
        let mut items = items;
        if measure(&items) > r.w - 2.0 * pad {
            for (b, l, ic) in items.iter_mut() {
                if ic.is_some() && !matches!(b, B::Ease) {
                    l.clear();
                } else if *b == B::Ease {
                    *l = l.replace("Easing: ", "");
                } else if *b == B::Frame {
                    *l = format!("{} / {}", self.frame, self.frame_end);
                }
            }
        }
        let widths: Vec<f32> = items.iter().map(|(_, l, ic)| {
            let tw = if l.is_empty() { 0.0 } else { self.fonts.width(l, fs) + 12.0 * s };
            let iw = if ic.is_some() { bh * if l.is_empty() { 1.1 } else { 0.7 } } else { 0.0 };
            (tw + iw).max(bh)
        }).collect();
        let mut rows: Vec<Vec<(usize, Rect)>> = vec![Vec::new()];
        let mut x = r.x + pad;
        let mut y = r.y + pad;
        for (k, w) in widths.iter().enumerate() {
            if x + w > r.x + r.w - pad && !rows.last().unwrap().is_empty() {
                rows.push(Vec::new());
                x = r.x + pad;
                y += bh + gap;
            }
            rows.last_mut().unwrap().push((k, Rect::new(x, y, *w, bh)));
            x += w + gap;
        }
        let bar_h = y + bh + pad - r.y;
        let mut clicked: Option<(B, Rect)> = None;
        let (mode, onion, part_sel) = (a.mode, a.onion, a.part);
        for row in &rows {
            for (k, br) in row {
                let (b, label, ic) = &items[*k];
                let active = match b {
                    B::Rotate => mode == PoseMode::Rotate,
                    B::Move => mode == PoseMode::Move,
                    B::Onion => onion,
                    B::Play => self.playing,
                    B::Video => self.animator.as_ref().is_some_and(|a| a.video.is_some()),
                    _ => false,
                };
                let hov = self.hover(*br);
                let base = match b {
                    B::Close => hex(0x2f9e55),
                    B::Frame => Theme::field(),
                    _ => Theme::widget(),
                };
                round_rect(*br, 5.0 * s, if active { Theme::accent() } else if hov { lighten(base, 0.08) } else { base });
                let tc = if active || *b == B::Close { WHITE } else { Theme::text() };
                match (ic, label.is_empty()) {
                    (Some(i), true) => icon(*i, br.center(), bh * 0.55, tc),
                    (Some(i), false) => {
                        icon(*i, vec2(br.x + bh * 0.42, br.center().y), bh * 0.48, tc);
                        self.fonts.draw(label, br.x + bh * 0.72, br.center().y, fs, tc);
                    }
                    (None, _) => self.fonts.draw_centered(label, br.center().x, br.center().y, fs, tc),
                }
                if self.click(*br) {
                    clicked = Some((*b, *br));
                }
            }
        }
        if let Some((b, br)) = clicked {
            match b {
                B::Close => self.close_animator(),
                B::Play => self.playing = !self.playing,
                B::Prev => self.anim_jump_key(false),
                B::Next => self.anim_jump_key(true),
                B::Frame => self.playing = false,
                B::Shorter => {
                    let step = (self.fps / 2.0).round().max(1.0) as i32;
                    self.frame_end = (self.frame_end - step).max(self.frame_start + step);
                    if self.frame > self.frame_end {
                        self.set_frame(self.frame_end);
                    }
                }
                B::Longer => {
                    let step = (self.fps / 2.0).round().max(1.0) as i32;
                    self.frame_end += step;
                }
                B::Rotate => self.animator.as_mut().unwrap().mode = PoseMode::Rotate,
                B::Move => self.animator.as_mut().unwrap().mode = PoseMode::Move,
                B::Key => self.anim_key_now(),
                B::Delete => self.anim_delete(),
                B::Copy => self.anim_copy(),
                B::Paste => self.anim_paste(false),
                B::Mirror => self.anim_mirror(),
                B::Reset => self.anim_reset(),
                B::Ease => self.open_menu(MenuId::AnimEase, vec2(br.x, br.y)),
                B::Presets => self.open_menu(MenuId::AnimPresets, vec2(br.x, br.y)),
                B::Onion => {
                    let a = self.animator.as_mut().unwrap();
                    a.onion = !a.onion;
                }
                B::Video => {
                    let files = crate::videoref::list_videos();
                    self.animator.as_mut().unwrap().video_files = files;
                    self.open_menu(MenuId::AnimVideo, vec2(br.x, br.y));
                }
            }
            if self.animator.is_none() {
                return;
            }
        }
        // ---- tracks
        let body = Rect::new(r.x + pad, r.y + bar_h, r.w - 2.0 * pad, r.h - bar_h - pad);
        if body.h < 30.0 * s {
            return;
        }
        let name_w = (body.w * 0.26).clamp(70.0 * s, 130.0 * s);
        let ruler_h = 20.0 * s;
        let rows_n = PARTS.len() + 1;
        let row_h = ((body.h - ruler_h) / rows_n as f32).clamp(14.0 * s, if self.mobile { 22.0 } else { 30.0 } * s);
        let area = Rect::new(body.x + name_w, body.y, body.w - name_w, body.h);
        round_rect(body, 4.0 * s, Theme::panel());
        // Frame mapping.
        let (f0, f1) = (self.frame_start as f32, self.frame_end.max(self.frame_start + 1) as f32);
        let m = 10.0 * s;
        let ppf = (area.w - 2.0 * m) / (f1 - f0);
        let fx = |f: f32| area.x + m + (f - f0) * ppf;
        let xf = |x: f32| f0 + (x - area.x - m) / ppf;
        // Ruler: a tick every second, labels in seconds.
        let step = if ppf * self.fps < 40.0 * s { (self.fps * 2.0).round() as i32 } else { self.fps.round().max(1.0) as i32 };
        let sub = (step / 4).max(1);
        let mut f = self.frame_start;
        while f <= self.frame_end {
            let x = fx(f as f32);
            if x >= area.x {
                let major = (f - self.frame_start) % step == 0;
                draw_line(x, body.y + ruler_h - if major { 8.0 } else { 4.0 } * s, x, body.y + ruler_h, 1.0, Theme::text_dim());
                if major {
                    let t = (f - self.frame_start) as f32 / self.fps;
                    self.fonts.draw(&format!("{t:.0}s"), x + 3.0 * s, body.y + 8.0 * s, fs * 0.8, Theme::text_dim());
                    draw_line(x, body.y + ruler_h, x, body.y + body.h, 1.0, with_alpha(Theme::text_dim(), 0.15));
                }
            }
            f += sub;
        }
        // Rows.
        let joints = self.all_joints();
        let sel_keys = self.animator.as_ref().map(|a| a.sel.clone()).unwrap_or_default();
        let all_frames = self.rig_key_frames();
        let mut rows_r: Vec<(Option<&'static str>, Rect)> = Vec::new();
        for k in 0..rows_n {
            let y = body.y + ruler_h + k as f32 * row_h;
            let rr = Rect::new(body.x, y, body.w, row_h);
            if rr.y + rr.h > body.y + body.h + 1.0 {
                break;
            }
            let part = if k == 0 { None } else { Some(PARTS[k - 1]) };
            rows_r.push((part, rr));
            let picked = part.is_some() && part == part_sel;
            if picked {
                draw_rectangle(rr.x, rr.y, rr.w, rr.h, with_alpha(Theme::accent(), 0.18));
            } else if k % 2 == 0 {
                draw_rectangle(rr.x, rr.y, rr.w, rr.h, with_alpha(Theme::text(), 0.03));
            }
            let label = part.unwrap_or("All parts");
            let col = part.map(part_color).unwrap_or(Theme::text_dim());
            draw_rectangle(rr.x + 4.0 * s, rr.y + rr.h * 0.25, 3.0 * s, rr.h * 0.5, col);
            self.fonts.draw_fit(label, rr.x + 12.0 * s, rr.center().y, fs * if row_h < 18.0 * s { 0.82 } else { 0.92 }, name_w - 16.0 * s, if picked { Theme::text() } else { Theme::text_dim() });
            // Keys.
            let ksz = (row_h * 0.32).min(7.0 * s);
            let frames: Vec<(i32, bool, Interp)> = match part {
                None => all_frames.iter().map(|f| {
                    let sel = joints.iter().any(|(_, j)| sel_keys.contains(&(self.scene.objects[*j].uid, *f)));
                    (*f, sel, Interp::Bezier)
                }).collect(),
                Some(p) => joints.iter().find(|(q, _)| *q == p).map(|(_, j)| {
                    let o = &self.scene.objects[*j];
                    o.keys.iter().map(|k| (k.frame, sel_keys.contains(&(o.uid, k.frame)), k.interp)).collect()
                }).unwrap_or_default(),
            };
            for (f, sel, ip) in frames {
                let x = fx(f as f32);
                if x < area.x - 2.0 || x > area.x + area.w + 2.0 {
                    continue;
                }
                let c = vec2(x, rr.center().y);
                let fill = if sel { hex(0xffb340) } else if part.is_none() { Theme::text_dim() } else { Theme::text() };
                let sq = ksz * if part.is_none() { 1.15 } else { 1.0 };
                draw_poly(c.x, c.y, 4, sq, 0.0, Color::new(0.0, 0.0, 0.0, 0.5));
                draw_poly(c.x, c.y, 4, sq * 0.78, 0.0, fill);
                if ip == Interp::Linear || ip == Interp::Constant {
                    draw_poly(c.x, c.y, 4, sq * 0.3, 0.0, Color::new(0.0, 0.0, 0.0, 0.6));
                }
            }
        }
        // Playhead.
        let px = fx(self.frame_f.max(self.frame as f32).min(self.frame as f32 + 0.999));
        let px = if self.playing { fx(self.frame_f) } else { px };
        draw_line(px, body.y, px, body.y + body.h, 2.0 * s, Theme::playhead());
        let tag = format!("{}", self.frame);
        let tw = self.fonts.width(&tag, fs * 0.85) + 10.0 * s;
        let tr = Rect::new(px - tw / 2.0, body.y + 1.0 * s, tw, ruler_h - 3.0 * s);
        round_rect(tr, 4.0 * s, Theme::playhead());
        self.fonts.draw_centered(&tag, tr.center().x, tr.center().y, fs * 0.85, WHITE);
        // Video strip under the ruler: where the reference covers the timeline.
        if let Some(v) = self.animator.as_ref().and_then(|a| a.video.as_ref()) {
            let (a0, a1) = (fx(v.offset as f32), fx(v.offset as f32 + v.duration() * self.fps));
            let (a0, a1) = (a0.max(area.x), a1.min(area.x + area.w));
            if a1 > a0 {
                draw_rectangle(a0, body.y + ruler_h - 3.0 * s, a1 - a0, 3.0 * s, hex(0xe0457b));
            }
        }
        // ---- input
        self.overlay(r);
        self.anim_track_input(body, area, ruler_h, &rows_r, fx(f0), ppf, xf(area.x));
    }

    #[allow(clippy::too_many_arguments)]
    fn anim_track_input(&mut self, body: Rect, area: Rect, ruler_h: f32, rows: &[(Option<&'static str>, Rect)], x0: f32, ppf: f32, _f_at_x: f32) {
        let s = self.s();
        let f0 = self.frame_start as f32;
        let xf = |x: f32| f0 + (x - x0) / ppf;
        let p = self.ptr.pos;
        // Continue a drag.
        if let Some(mut d) = self.animator.as_mut().and_then(|a| a.tdrag.take()) {
            if self.ptr.down && !self.ptr.gesture {
                if d.scrub {
                    let f = xf(p.x).round() as i32;
                    self.set_frame(f.clamp(self.frame_start, self.frame_end));
                } else {
                    let df = ((p.x - d.start_x) / d.ppf).round() as i32;
                    if df != d.applied {
                        let delta = df - d.applied;
                        // Every moved key must land on a free frame of its track.
                        let ok = d.keys.iter().all(|(u, f)| {
                            let nf = f + df;
                            self.scene.objects.iter().find(|o| o.uid == *u).is_some_and(|o| {
                                !o.keys.iter().any(|k| k.frame == nf && !d.keys.iter().any(|(u2, f2)| u2 == u && f2 + d.applied == k.frame))
                            })
                        });
                        if ok {
                            let uids: Vec<u64> = d.keys.iter().map(|k| k.0).collect();
                            for o in self.scene.objects.iter_mut().filter(|o| uids.contains(&o.uid)) {
                                let cur: Vec<i32> = d.keys.iter().filter(|(u, _)| *u == o.uid).map(|(_, f)| f + d.applied).collect();
                                for k in o.keys.iter_mut() {
                                    if cur.contains(&k.frame) {
                                        k.frame += delta;
                                    }
                                }
                                o.keys.sort_by_key(|k| k.frame);
                            }
                            d.applied = df;
                            if let Some(a) = &mut self.animator {
                                a.sel = d.keys.iter().map(|(u, f)| (*u, f + df)).collect();
                            }
                            self.evaluate_all();
                        }
                    }
                }
                if let Some(a) = &mut self.animator {
                    a.tdrag = Some(d);
                }
            } else if !d.scrub && d.applied != 0 {
                let mx = d.keys.iter().map(|(_, f)| f + d.applied).max().unwrap_or(0);
                if mx > self.frame_end {
                    self.frame_end = mx;
                }
            }
            return;
        }
        if !self.ptr.pressed || !hit(body, p) || self.input_layer(p) != self.layer {
            return;
        }
        // Ruler: scrub.
        if p.y < body.y + ruler_h || p.x < area.x {
            if p.x >= area.x {
                self.playing = false;
                let f = xf(p.x).round() as i32;
                self.set_frame(f.clamp(self.frame_start, self.frame_end));
                if let Some(a) = &mut self.animator {
                    a.tdrag = Some(TrackDrag { start_x: p.x, ppf, keys: Vec::new(), applied: 0, scrub: true });
                }
            } else if let Some((part, _)) = rows.iter().find(|(_, rr)| hit(*rr, p)) {
                // A track's name: pick that part.
                if let Some(a) = &mut self.animator {
                    a.part = *part;
                    a.sel.clear();
                }
            }
            return;
        }
        let Some((part, rr)) = rows.iter().find(|(_, rr)| hit(*rr, p)).copied() else { return };
        let tol = if self.ptr.touch { 14.0 } else { 7.0 } * s;
        let joints = self.all_joints();
        // The key under the pointer.
        let mut hit_key: Option<i32> = None;
        let mut best = tol;
        let cand: Vec<i32> = match part {
            None => self.rig_key_frames(),
            Some(pn) => joints.iter().find(|(q, _)| *q == pn).map(|(_, j)| self.scene.objects[*j].keys.iter().map(|k| k.frame).collect()).unwrap_or_default(),
        };
        for f in cand {
            let d = (x0 + (f as f32 - f0) * ppf - p.x).abs();
            if d < best && (p.y - rr.center().y).abs() < rr.h {
                best = d;
                hit_key = Some(f);
            }
        }
        let shift = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
        match hit_key {
            Some(f) => {
                let these: Vec<(u64, i32)> = joints.iter().filter(|(q, _)| part.map_or(true, |pn| pn == *q)).filter_map(|(_, j)| {
                    let o = &self.scene.objects[*j];
                    o.keys.iter().any(|k| k.frame == f).then_some((o.uid, f))
                }).collect();
                let mut sel = self.animator.as_ref().map(|a| a.sel.clone()).unwrap_or_default();
                let already = these.iter().all(|k| sel.contains(k));
                if shift {
                    for k in &these {
                        if !sel.contains(k) {
                            sel.push(*k);
                        }
                    }
                } else if !already {
                    sel = these.clone();
                }
                self.playing = false;
                self.set_frame(f);
                self.push_undo();
                if let Some(a) = &mut self.animator {
                    if part.is_some() {
                        a.part = part;
                    }
                    a.tdrag = Some(TrackDrag { start_x: p.x, ppf, keys: sel.clone(), applied: 0, scrub: false });
                    a.sel = sel;
                }
            }
            None => {
                self.playing = false;
                let f = xf(p.x).round() as i32;
                self.set_frame(f.clamp(self.frame_start, self.frame_end));
                if let Some(a) = &mut self.animator {
                    if part.is_some() {
                        a.part = part;
                    }
                    a.sel.clear();
                    a.tdrag = Some(TrackDrag { start_x: p.x, ppf, keys: Vec::new(), applied: 0, scrub: true });
                }
            }
        }
    }

    /// Keyboard shortcuts while the Animator is open. True: the key was used.
    pub fn animator_keys(&mut self) -> bool {
        if self.animator.is_none() {
            return false;
        }
        let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl) || is_key_down(KeyCode::LeftSuper);
        let shift = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
        let k = |c| is_key_pressed(c);
        if ctrl && k(KeyCode::C) {
            self.anim_copy();
        } else if ctrl && k(KeyCode::V) {
            self.anim_paste(shift);
        } else if ctrl {
            return false;
        } else if k(KeyCode::Escape) {
            if self.animator.as_ref().is_some_and(|a| a.part.is_some()) {
                self.animator.as_mut().unwrap().part = None;
            } else {
                self.close_animator();
            }
        } else if k(KeyCode::Space) {
            self.playing = !self.playing;
        } else if k(KeyCode::Delete) || k(KeyCode::X) || k(KeyCode::Backspace) {
            self.anim_delete();
        } else if k(KeyCode::I) || k(KeyCode::K) {
            self.anim_key_now();
        } else if k(KeyCode::M) {
            self.anim_mirror();
        } else if k(KeyCode::R) {
            self.animator.as_mut().unwrap().mode = PoseMode::Rotate;
        } else if k(KeyCode::G) {
            self.animator.as_mut().unwrap().mode = PoseMode::Move;
        } else if k(KeyCode::Up) {
            self.anim_jump_key(true);
        } else if k(KeyCode::Down) {
            self.anim_jump_key(false);
        } else if k(KeyCode::Right) {
            self.set_frame((self.frame + 1).min(self.frame_end));
        } else if k(KeyCode::Left) {
            self.set_frame((self.frame - 1).max(self.frame_start));
        } else if k(KeyCode::Tab) {
            // Cycle through the parts.
            let a = self.animator.as_mut().unwrap();
            let i = a.part.and_then(|p| PARTS.iter().position(|q| *q == p)).map_or(0, |i| (i + 1) % PARTS.len());
            a.part = Some(PARTS[i]);
        } else {
            return false;
        }
        true
    }
}

/// A string that lives forever, made once per distinct text (menu labels of files).
pub fn intern(s: &str) -> &'static str {
    static SEEN: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
    let mut v = SEEN.lock().unwrap();
    if let Some(x) = v.iter().find(|x| **x == s) {
        return x;
    }
    let x: &'static str = Box::leak(s.to_string().into_boxed_str());
    v.push(x);
    x
}

impl App {
    /// Starts reading a reference video (a file in the documents folder or a link).
    pub fn start_video(&mut self, src: Option<String>) {
        let Some(src) = src else {
            self.toast("No video picked");
            return;
        };
        if self.animator.is_none() {
            self.open_animator();
        }
        match crate::videoref::load(&src) {
            Ok(j) => {
                self.video_job = Some(j);
                self.toast("Reading the video...");
            }
            Err(e) => self.toast(e),
        }
    }

    /// Checks on a video being read; shows it in the Animator when ready.
    pub fn poll_video(&mut self) {
        let Some(j) = &self.video_job else { return };
        use crate::videoref::JobState;
        match j.poll() {
            JobState::Working(_) => {}
            JobState::Cancelled => self.video_job = None,
            JobState::Failed(e) => {
                self.video_job = None;
                self.toast(format!("Video: {}", e.trim()));
            }
            JobState::Done(mut v) => {
                self.video_job = None;
                if self.animator.is_none() {
                    self.open_animator();
                }
                v.offset = self.frame_start;
                let need = self.frame_start + (v.duration() * self.fps).ceil() as i32 - 1;
                if need > self.frame_end {
                    self.frame_end = need;
                }
                let msg = format!("Video ready ({:.1}s): it plays with the timeline. Pose the character to match it, frame by frame.", v.duration());
                if let Some(a) = &mut self.animator {
                    a.video = Some(v);
                }
                self.toast(msg);
            }
        }
    }

    /// The reference video at the playhead, drawn over / behind the 3D view or in a corner.
    /// `behind`: called before the scene is drawn.
    pub fn draw_video_ref(&mut self, behind: bool) {
        let vp = self.lay.viewport;
        let fps = self.fps;
        let f = if self.playing { self.frame_f } else { self.frame as f32 };
        let s = self.s();
        let Some(a) = self.animator.as_mut() else { return };
        let (view, alpha) = (a.video_view, a.video_alpha);
        if (view == VideoView::Behind) != behind {
            return;
        }
        let Some(v) = a.video.as_mut() else { return };
        let Some(i) = v.index_at(f, fps) else { return };
        let Some(tex) = v.texture(i) else { return };
        let (tw, th) = (tex.width(), tex.height());
        let r = match view {
            VideoView::Corner => {
                let w = (vp.w * 0.32).min(300.0 * s);
                let h = w * th / tw.max(1.0);
                Rect::new(vp.x + vp.w - w - 70.0 * s, vp.y + vp.h - h - 12.0 * s, w, h)
            }
            _ => {
                // Fit inside the view, centred.
                let k = (vp.w / tw).min(vp.h / th);
                let (w, h) = (tw * k, th * k);
                Rect::new(vp.x + (vp.w - w) / 2.0, vp.y + (vp.h - h) / 2.0, w, h)
            }
        };
        let a = if view == VideoView::Over { alpha } else { 1.0 };
        if view == VideoView::Corner {
            draw_rectangle(r.x - 2.0 * s, r.y - 2.0 * s, r.w + 4.0 * s, r.h + 4.0 * s, hex(0xe0457b));
        }
        draw_texture_ex(&tex, r.x, r.y, Color::new(1.0, 1.0, 1.0, a), DrawTextureParams { dest_size: Some(vec2(r.w, r.h)), ..Default::default() });
        if view == VideoView::Corner {
            self.overlay(r);
        }
    }

    /// A character is selected: offer the Animator right there.
    pub fn draw_animate_pill(&mut self, vp: Rect) {
        if self.animator.is_some() || self.modal != crate::app::Modal::None || self.in_edit() || self.phys.is_some() {
            return;
        }
        let Some(i) = self.scene.active.filter(|i| self.scene.objects.get(*i).is_some_and(|o| o.selected)) else { return };
        if self.rig_of(i).is_none() {
            return;
        }
        let s = self.s();
        let fs = self.fs() * 1.05;
        let label = "Animate this character";
        let w = self.fonts.width(label, fs) + 54.0 * s;
        let r = Rect::new(vp.x + (vp.w - w) / 2.0, vp.y + vp.h - 52.0 * s, w, 38.0 * s);
        self.overlay(r);
        let hov = self.hover(r);
        round_rect(Rect::new(r.x, r.y + 2.0 * s, r.w, r.h), 19.0 * s, Color::new(0.0, 0.0, 0.0, 0.35));
        round_rect(r, 19.0 * s, if hov { hex(0x39b86a) } else { hex(0x2f9e55) });
        icon(Icon::Play, vec2(r.x + 22.0 * s, r.center().y), 16.0 * s, WHITE);
        self.fonts.draw(label, r.x + 38.0 * s, r.center().y, fs, WHITE);
        if self.click(r) {
            self.open_animator();
        }
    }

    /// Progress of a video being read, drawn over the 3D view.
    pub fn draw_video_progress(&mut self) {
        let Some(j) = &self.video_job else { return };
        let pct = match j.poll() {
            crate::videoref::JobState::Working(p) => p,
            _ => return,
        };
        let s = self.s();
        let vp = self.lay.viewport;
        let msg = match pct {
            Some(p) => format!("Reading the video... {p}%"),
            None => "Reading the video...".to_string(),
        };
        let fs = self.fs();
        let w = self.fonts.width(&msg, fs) + 30.0 * s;
        let r = Rect::new(vp.x + (vp.w - w) / 2.0, vp.y + vp.h / 2.0 - 18.0 * s, w, 36.0 * s);
        round_rect(r, 10.0 * s, Color::new(0.06, 0.07, 0.09, 0.85));
        if let Some(p) = pct {
            draw_rectangle(r.x + 10.0 * s, r.y + r.h - 6.0 * s, (r.w - 20.0 * s) * p as f32 / 100.0, 3.0 * s, hex(0xe0457b));
        }
        self.fonts.draw_centered(&msg, r.center().x, r.center().y - 2.0 * s, fs, WHITE);
    }
}

// ---------------------------------------------------------------------- AI (MCP) commands

impl App {
    /// `video` command: load | status | sheet | show | remove.
    pub fn mcp_video(&mut self, c: &serde_json::Value) -> Result<serde_json::Value, String> {
        use serde_json::json;
        let op = c.get("operation").or_else(|| c.get("op")).and_then(|v| v.as_str()).unwrap_or("status");
        match op {
            "load" | "open" => {
                let src = ["url", "file", "path", "src"].iter().find_map(|k| c.get(*k).and_then(|v| v.as_str())).ok_or("video load needs url (a direct video link) or file")?;
                if self.animator.is_none() {
                    self.open_animator();
                }
                let job = crate::videoref::load(src)?;
                self.video_job = Some(job);
                Ok(json!({"loading": true, "note": "Reading the video in the background (a few seconds). Call video status until loaded is true."}))
            }
            "status" | "info" => {
                let reading = self.video_job.as_ref().map(|j| match j.poll() {
                    crate::videoref::JobState::Working(p) => json!({"reading": true, "percent": p}),
                    crate::videoref::JobState::Failed(e) => json!({"failed": e.trim()}),
                    _ => json!({"reading": true}),
                });
                if self.video_job.is_some() {
                    self.poll_video();
                }
                match self.animator.as_ref().and_then(|a| a.video.as_ref()) {
                    Some(v) => {
                        let end = v.offset + (v.duration() * self.fps).ceil() as i32 - 1;
                        Ok(json!({"loaded": true, "name": v.name, "seconds": (v.duration() * 100.0).round() / 100.0, "video_fps": v.vfps, "frames": v.count, "size": [v.w, v.h],
                            "timeline": {"fps": self.fps, "starts_at_frame": v.offset, "ends_at_frame": end, "frame_of_time": format!("frame = {} + seconds * {}", v.offset, self.fps)}}))
                    }
                    None => Ok(json!({"loaded": false, "reading": reading})),
                }
            }
            "sheet" | "frames" | "watch" => {
                let v = self.animator.as_ref().and_then(|a| a.video.as_ref()).ok_or("no video loaded (video load first)")?;
                let n = c.get("count").and_then(|v| v.as_u64()).unwrap_or(9).clamp(1, 16) as usize;
                let n = n.min(v.count);
                let times: Vec<f32> = (0..n).map(|k| if n == 1 { 0.0 } else { (k * (v.count - 1) / (n - 1)) as f32 / v.vfps }).collect();
                let frames: Vec<i32> = times.iter().map(|t| v.offset + (t * self.fps).round() as i32).collect();
                self.video_sheet = Some(n);
                Ok(json!({"next_screenshot": format!("a grid of {n} numbered video frames"), "times_seconds": times.iter().map(|t| (t * 100.0).round() / 100.0).collect::<Vec<_>>(), "timeline_frames": frames, "note": "Take scene_screenshot now to see them. Tile 1 is the top-left, reading left to right."}))
            }
            "show" | "seek" => {
                let (fps, f) = {
                    let v = self.animator.as_ref().and_then(|a| a.video.as_ref()).ok_or("no video loaded (video load first)")?;
                    let f = match (c.get("time").and_then(|v| v.as_f64()), c.get("frame").and_then(|v| v.as_i64())) {
                        (Some(t), _) => v.offset + (t as f32 * self.fps).round() as i32,
                        (None, Some(f)) => f as i32,
                        _ => return Err("video show needs time (seconds) or frame".into()),
                    };
                    (self.fps, f)
                };
                self.playing = false;
                if f > self.frame_end {
                    self.frame_end = f;
                }
                self.set_frame(f);
                let t = self.animator.as_ref().and_then(|a| a.video.as_ref()).map(|v| (f - v.offset) as f32 / fps).unwrap_or(0.0);
                Ok(json!({"frame": f, "video_time": (t * 100.0).round() / 100.0, "note": "scene_screenshot shows this video frame in the top-left corner. Pose the rig to match with rig pose + frame."}))
            }
            "remove" | "clear" => {
                if let Some(a) = &mut self.animator {
                    a.video = None;
                }
                Ok(json!({"removed": true}))
            }
            o => Err(format!("video operation \"{o}\": load | status | sheet | show | remove")),
        }
    }

    /// `animator` command: open | close.
    pub fn mcp_animator(&mut self, c: &serde_json::Value) -> Result<serde_json::Value, String> {
        use serde_json::json;
        match c.get("operation").and_then(|v| v.as_str()).unwrap_or("open") {
            "open" => {
                if let Some(r) = c.get("rig").and_then(|v| v.as_str()) {
                    if let Some(i) = self.scene.find(&format!("{r}/Torso")) {
                        self.scene.active = Some(i);
                    }
                }
                self.open_animator();
                Ok(json!({"open": true, "rig": self.animator.as_ref().map(|a| a.rig.clone())}))
            }
            "close" => {
                self.close_animator();
                Ok(json!({"open": false}))
            }
            o => Err(format!("animator operation \"{o}\": open | close")),
        }
    }

    /// A screenshot for the AI: a contact sheet of the video when asked for, or the
    /// shot with the video frame at the playhead in its corner.
    pub fn video_into_shot(&mut self, shot: &mut image::RgbaImage) {
        let fps = self.fps;
        let f = self.frame as f32;
        let sheet = self.video_sheet.take();
        let Some(v) = self.animator.as_ref().and_then(|a| a.video.as_ref()) else { return };
        if let Some(n) = sheet {
            if let Some((img, _)) = crate::videoref::contact_sheet(v, n) {
                *shot = img;
            }
            return;
        }
        if let Some(img) = v.index_at(f, fps).and_then(|i| v.image(i)) {
            crate::videoref::inset(shot, &img);
        }
    }
}
