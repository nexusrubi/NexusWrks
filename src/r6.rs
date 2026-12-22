//! Roblox-style R6 and R15 character rigs. R6: six parts (Torso, Head, arms, legs) hanging
//! from joints at the standard Motor6D pivots, so poses match Roblox's.
//!
//! In the scene a rig is a root empty ("R6 Rig"), a joint empty per part
//! ("R6 Rig/Right Arm", parented to the torso joint, the torso to the root),
//! and the visible part under each joint ("R6 Rig/Right Arm Mesh"). Posing turns
//! the joints. Rig-space data below is in Roblox/RuBlender axes (studs, Y up,
//! the character faces -Z) and converted to Zalinius (Z up) when used.

use crate::app::App;
use crate::rublender::{pos_to_nw, rot_to_nw};
use crate::scene::{Interp, Kind, Object};
use macroquad::prelude::*;
use serde_json::{json, Value};

pub const PARTS: [&str; 6] = ["Torso", "Head", "Right Arm", "Left Arm", "Right Leg", "Left Leg"];

/// R15 parts, parents before children. A rig is R15 when it has a "<rig>/UpperTorso" joint.
pub const R15_PARTS: [&str; 15] = [
    "LowerTorso", "UpperTorso", "Head",
    "RightUpperArm", "RightLowerArm", "RightHand", "LeftUpperArm", "LeftLowerArm", "LeftHand",
    "RightUpperLeg", "RightLowerLeg", "RightFoot", "LeftUpperLeg", "LeftLowerLeg", "LeftFoot",
];

pub fn parts(r15: bool) -> &'static [&'static str] {
    if r15 { &R15_PARTS } else { &PARTS }
}

/// Roblox's Motor6D name for an R15 part (the joint lives in that part).
pub fn r15_motor(part: &str) -> &'static str {
    match part {
        "LowerTorso" => "Root",
        "UpperTorso" => "Waist",
        "Head" => "Neck",
        "RightUpperArm" => "RightShoulder",
        "RightLowerArm" => "RightElbow",
        "RightHand" => "RightWrist",
        "LeftUpperArm" => "LeftShoulder",
        "LeftLowerArm" => "LeftElbow",
        "LeftHand" => "LeftWrist",
        "RightUpperLeg" => "RightHip",
        "RightLowerLeg" => "RightKnee",
        "RightFoot" => "RightAnkle",
        "LeftUpperLeg" => "LeftHip",
        "LeftLowerLeg" => "LeftKnee",
        _ => "LeftAnkle",
    }
}

/// The R15 part that plays an R6 part's role in presets.
fn to_r15(p: &str) -> &'static str {
    match p {
        "Torso" => "LowerTorso",
        "Right Arm" => "RightUpperArm",
        "Left Arm" => "LeftUpperArm",
        "Right Leg" => "RightUpperLeg",
        "Left Leg" => "LeftUpperLeg",
        _ => "Head",
    }
}

/// Blocky R15 with the same 5-stud height as R6: feet on the ground, joints at the
/// shoulders, elbows, wrists, hips, knees and ankles.
fn def15(part: &str) -> Def {
    let d = |parent, size, pivot, offset, color| Def { parent, size, pivot, offset, color };
    let (skin, shirt, pants) = (0xf5cd30, 0x0d69ac, 0xa4bd47);
    let side = |n: &str| if n.starts_with("Right") { 1.0 } else { -1.0 };
    let x = side(part);
    match part {
        "LowerTorso" => d(None, [2.0, 0.4, 1.0], [0.0, 2.2, 0.0], [0.0, 0.0, 0.0], shirt),
        "UpperTorso" => d(Some("LowerTorso"), [2.0, 1.6, 1.0], [0.0, 0.2, 0.0], [0.0, 0.8, 0.0], shirt),
        "Head" => d(Some("UpperTorso"), [2.0, 1.0, 1.0], [0.0, 1.6, 0.0], [0.0, 0.5, 0.0], skin),
        "RightUpperArm" | "LeftUpperArm" => d(Some("UpperTorso"), [1.0, 0.85, 1.0], [1.5 * x, 1.2, 0.0], [0.0, -0.025, 0.0], skin),
        "RightLowerArm" => d(Some("RightUpperArm"), [1.0, 0.85, 1.0], [0.0, -0.45, 0.0], [0.0, -0.425, 0.0], skin),
        "LeftLowerArm" => d(Some("LeftUpperArm"), [1.0, 0.85, 1.0], [0.0, -0.45, 0.0], [0.0, -0.425, 0.0], skin),
        "RightHand" => d(Some("RightLowerArm"), [1.0, 0.3, 1.0], [0.0, -0.85, 0.0], [0.0, -0.15, 0.0], skin),
        "LeftHand" => d(Some("LeftLowerArm"), [1.0, 0.3, 1.0], [0.0, -0.85, 0.0], [0.0, -0.15, 0.0], skin),
        "RightUpperLeg" | "LeftUpperLeg" => d(Some("LowerTorso"), [1.0, 0.85, 1.0], [0.5 * x, -0.2, 0.0], [0.0, -0.425, 0.0], pants),
        "RightLowerLeg" => d(Some("RightUpperLeg"), [1.0, 0.85, 1.0], [0.0, -0.85, 0.0], [0.0, -0.425, 0.0], pants),
        "LeftLowerLeg" => d(Some("LeftUpperLeg"), [1.0, 0.85, 1.0], [0.0, -0.85, 0.0], [0.0, -0.425, 0.0], pants),
        "RightFoot" => d(Some("RightLowerLeg"), [1.0, 0.3, 1.0], [0.0, -0.85, 0.0], [0.0, -0.15, 0.0], pants),
        _ => d(Some("LeftLowerLeg"), [1.0, 0.3, 1.0], [0.0, -0.85, 0.0], [0.0, -0.15, 0.0], pants),
    }
}

fn def_in(r15: bool, part: &str) -> Def {
    if r15 { def15(part) } else { def(part) }
}

struct Def {
    parent: Option<&'static str>,
    size: [f32; 3],
    pivot: [f32; 3],
    offset: [f32; 3],
    color: u32,
}

fn def(part: &str) -> Def {
    let d = |parent, size, pivot, offset, color| Def { parent, size, pivot, offset, color };
    match part {
        "Torso" => d(None, [2.0, 2.0, 1.0], [0.0, 3.0, 0.0], [0.0, 0.0, 0.0], 0x0d69ac),
        "Head" => d(Some("Torso"), [2.0, 1.0, 1.0], [0.0, 1.0, 0.0], [0.0, 0.5, 0.0], 0xf5cd30),
        "Right Arm" => d(Some("Torso"), [1.0, 2.0, 1.0], [1.0, 0.5, 0.0], [0.5, -0.5, 0.0], 0xf5cd30),
        "Left Arm" => d(Some("Torso"), [1.0, 2.0, 1.0], [-1.0, 0.5, 0.0], [-0.5, -0.5, 0.0], 0xf5cd30),
        "Right Leg" => d(Some("Torso"), [1.0, 2.0, 1.0], [1.0, -1.0, 0.0], [-0.5, -1.0, 0.0], 0xa4bd47),
        _ => d(Some("Torso"), [1.0, 2.0, 1.0], [-1.0, -1.0, 0.0], [0.5, -1.0, 0.0], 0xa4bd47),
    }
}

/// The R6 body from the bundled model (assets/r6_parts.json): each part's mesh around
/// its own centre (Zalinius axes), and the head's face UVs.
fn r6_model(part: &str) -> Option<(crate::mesh::MeshData, Option<Vec<[f32; 2]>>)> {
    static DATA: std::sync::OnceLock<Option<Value>> = std::sync::OnceLock::new();
    let d = DATA.get_or_init(|| serde_json::from_str(include_str!("../assets/r6_parts.json")).ok()).as_ref()?;
    let p = d.get(part)?;
    let f = |v: &Value| v.as_f64().unwrap_or(0.0) as f32;
    let verts: Vec<Vec3> = p.get("verts")?.as_array()?.iter().filter_map(|v| v.as_array().map(|a| vec3(f(&a[0]), f(&a[1]), f(&a[2])))).collect();
    let faces: Vec<Vec<u32>> = p.get("faces")?.as_array()?.iter().filter_map(|fc| fc.as_array().map(|a| a.iter().map(|i| i.as_u64().unwrap_or(0) as u32).collect())).collect();
    if verts.is_empty() || faces.iter().any(|fc| fc.iter().any(|&i| i as usize >= verts.len())) {
        return None;
    }
    let uv = p.get("uv").and_then(|u| u.as_array()).map(|faces_uv| {
        faces_uv.iter().flat_map(|fc| fc.as_array().cloned().unwrap_or_default()).filter_map(|c| c.as_array().map(|a| [f(&a[0]), f(&a[1])])).collect::<Vec<_>>()
    });
    let corners: usize = faces.iter().map(|fc| fc.len()).sum();
    let uv = uv.filter(|u| u.len() == corners);
    Some((crate::mesh::MeshData { verts, faces, edges: Vec::new() }, uv))
}

/// The classic head: a cylinder with rounded top and bottom edges, 1.2 studs tall
/// and 1.25 wide, centred on its part (Zalinius axes: Z up).
fn head_mesh() -> crate::mesh::MeshData {
    let (r, h) = (0.625f32, 0.6f32);
    let mut prof = vec![(0.0, -h)];
    // Rounded bottom rim, straight side, rounded top rim.
    let bevel = 0.16f32;
    for k in 0..=5 {
        let a = std::f32::consts::FRAC_PI_2 * k as f32 / 5.0;
        prof.push((r - bevel + bevel * a.sin(), -h + bevel - bevel * a.cos()));
    }
    for k in 0..=5 {
        let a = std::f32::consts::FRAC_PI_2 * k as f32 / 5.0;
        prof.push((r - bevel + bevel * a.cos(), h - bevel + bevel * a.sin()));
    }
    prof.push((0.0, h));
    crate::meshgen::lathe(&prof, 28)
}

/// A smile as a thin curved tube on the head's front, in head-joint space
/// (Roblox axes turned to Zalinius ones by `nw`, like every other rig point).
fn smile_mesh() -> crate::mesh::MeshData {
    let r = 0.625f32;
    let path: Vec<Vec3> = (0..=12)
        .map(|i| {
            let x = -0.24 + 0.48 * i as f32 / 12.0;
            let y = 0.32 + 1.39 * x * x;
            let z = -(r * r - x * x).sqrt() + 0.012;
            nw([x, y, z])
        })
        .collect();
    crate::aitools::sweep(&path, &|_| 0.026, 8)
}

fn nw(v: [f32; 3]) -> Vec3 {
    pos_to_nw(Vec3::from_array(v))
}

fn rgb(c: u32) -> Color {
    Color::from_rgba((c >> 16) as u8, (c >> 8) as u8, c as u8, 255)
}

/// Canonical part name ("right_arm", "RightArm" -> "Right Arm"). On R15 rigs R6 names
/// mean the matching R15 part ("Right Arm" -> "RightUpperArm", "Torso" -> "LowerTorso").
pub fn part_name_in(r15: bool, s: &str) -> Option<&'static str> {
    let k: String = s.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase();
    let find = |list: &[&'static str]| list.iter().copied().find(|p| p.replace(' ', "").to_ascii_lowercase() == k);
    if r15 {
        find(&R15_PARTS).or_else(|| find(&PARTS).map(to_r15))
    } else {
        find(&PARTS)
    }
}

pub fn part_name(s: &str) -> Option<&'static str> {
    part_name_in(false, s)
}

pub const PRESETS: &str = "T-Pose, Idle, Walk, Run, Jump, Wave, Dance, Sit, Punch";

/// One preset key: frame, part, rotation (degrees, rig space), offset (studs), easing.
type PKey = (i32, &'static str, [f32; 3], [f32; 3], &'static str);

fn preset(name: &str) -> Option<(i32, Vec<PKey>)> {
    let n = name.to_ascii_lowercase().replace(['-', '_', ' '], "");
    let mut v: Vec<PKey> = Vec::new();
    let mut k = |f: i32, p: &'static str, r: [f32; 3], d: [f32; 3], e: &'static str| v.push((f, p, r, d, e));
    let z = [0.0; 3];
    let len = match n.as_str() {
        "tpose" => {
            for p in PARTS {
                k(1, p, z, z, "smooth");
            }
            k(1, "Right Arm", [0.0, 0.0, 90.0], z, "smooth");
            k(1, "Left Arm", [0.0, 0.0, -90.0], z, "smooth");
            1
        }
        "idle" => {
            for f in [1, 41, 81] {
                let up = f == 41;
                let u = |a: f32, b: f32| if up { a } else { b };
                k(f, "Torso", z, [0.0, u(-0.04, 0.0), 0.0], "smooth");
                k(f, "Head", [u(4.0, 0.0), u(-3.0, 3.0), 0.0], z, "smooth");
                k(f, "Right Arm", [u(3.0, -2.0), 0.0, u(5.0, 3.0)], z, "smooth");
                k(f, "Left Arm", [u(3.0, -2.0), 0.0, u(-5.0, -3.0)], z, "smooth");
                k(f, "Right Leg", z, z, "smooth");
                k(f, "Left Leg", z, z, "smooth");
            }
            80
        }
        "walk" | "run" => {
            let run = n == "run";
            let a = if run { 70.0 } else { 35.0 };
            let frames: [(i32, f32); 5] = if run { [(1, 1.0), (6, 0.0), (11, -1.0), (16, 0.0), (21, 1.0)] } else { [(1, 1.0), (9, 0.0), (17, -1.0), (25, 0.0), (33, 1.0)] };
            for (f, s) in frames {
                let leg = if run { 0.9 } else { 1.0 };
                k(f, "Right Arm", [a * s, 0.0, 0.0], z, "smooth");
                k(f, "Left Arm", [-a * s, 0.0, 0.0], z, "smooth");
                k(f, "Right Leg", [-a * leg * s, 0.0, 0.0], z, "smooth");
                k(f, "Left Leg", [a * leg * s, 0.0, 0.0], z, "smooth");
                if run {
                    k(f, "Torso", [-12.0, 8.0 * s, 0.0], [0.0, if s == 0.0 { 0.18 } else { -0.05 }, 0.0], "smooth");
                    k(f, "Head", [8.0, -6.0 * s, 0.0], z, "smooth");
                } else {
                    k(f, "Torso", [0.0, 4.0 * s, 0.0], [0.0, if s == 0.0 { 0.08 } else { 0.0 }, 0.0], "smooth");
                    k(f, "Head", [0.0, -3.0 * s, 0.0], z, "smooth");
                }
            }
            if run {
                20
            } else {
                32
            }
        }
        "jump" => {
            let mut p = |f: i32, t: [f32; 2], ra: [f32; 3], la: [f32; 3], rl: [f32; 3], ll: [f32; 3], h: [f32; 3], e: &'static str| {
                k(f, "Torso", [t[0], 0.0, 0.0], [0.0, t[1], 0.0], e);
                k(f, "Right Arm", ra, z, e);
                k(f, "Left Arm", la, z, e);
                k(f, "Right Leg", rl, z, e);
                k(f, "Left Leg", ll, z, e);
                k(f, "Head", h, z, e);
            };
            p(1, [0.0, 0.0], z, z, z, z, z, "out");
            p(8, [-15.0, -0.5], [-30.0, 0.0, 10.0], [-30.0, 0.0, -10.0], [40.0, 0.0, 0.0], [40.0, 0.0, 0.0], [10.0, 0.0, 0.0], "out");
            p(16, [5.0, 2.2], [170.0, 0.0, 10.0], [170.0, 0.0, -10.0], [-10.0, 0.0, 0.0], [20.0, 0.0, 0.0], [-10.0, 0.0, 0.0], "in");
            p(28, [0.0, 0.6], [120.0, 0.0, 25.0], [120.0, 0.0, -25.0], [30.0, 0.0, 0.0], [10.0, 0.0, 0.0], z, "in");
            p(34, [-10.0, -0.3], [-10.0, 0.0, 15.0], [-10.0, 0.0, -15.0], [25.0, 0.0, 0.0], [25.0, 0.0, 0.0], [8.0, 0.0, 0.0], "smooth");
            p(41, [0.0, 0.0], z, z, z, z, z, "smooth");
            40
        }
        "wave" => {
            for p in ["Torso", "Left Arm", "Right Leg", "Left Leg"] {
                k(1, p, z, z, "smooth");
                k(49, p, z, z, "smooth");
            }
            k(1, "Head", z, z, "smooth");
            k(25, "Head", [0.0, -15.0, 5.0], z, "smooth");
            k(49, "Head", z, z, "smooth");
            for (f, a) in [(1, 150.0), (13, 125.0), (25, 160.0), (37, 125.0), (49, 150.0)] {
                k(f, "Right Arm", [0.0, 0.0, a], z, "smooth");
            }
            48
        }
        "dance" => {
            for (f, s) in [(1, 1.0f32), (13, -1.0), (25, 1.0), (37, -1.0), (49, 1.0)] {
                let pos = s > 0.0;
                k(f, "Torso", [0.0, 20.0 * s, 6.0 * s], [0.0, if f % 24 == 13 { -0.15 } else { 0.0 }, 0.0], "smooth");
                k(f, "Right Arm", [if pos { 160.0 } else { 20.0 }, 0.0, if pos { 20.0 } else { 60.0 }], z, "smooth");
                k(f, "Left Arm", [if pos { 20.0 } else { 160.0 }, 0.0, if pos { -60.0 } else { -20.0 }], z, "smooth");
                k(f, "Right Leg", [0.0, 0.0, if pos { 15.0 } else { 0.0 }], z, "smooth");
                k(f, "Left Leg", [0.0, 0.0, if pos { 0.0 } else { -15.0 }], z, "smooth");
                k(f, "Head", [0.0, -15.0 * s, 0.0], z, "smooth");
            }
            48
        }
        "sit" => {
            k(1, "Torso", z, [0.0, -1.0, 0.0], "smooth");
            k(1, "Right Leg", [90.0, 0.0, 0.0], z, "smooth");
            k(1, "Left Leg", [90.0, 0.0, 0.0], z, "smooth");
            k(1, "Right Arm", [40.0, 0.0, 0.0], z, "smooth");
            k(1, "Left Arm", [40.0, 0.0, 0.0], z, "smooth");
            k(1, "Head", z, z, "smooth");
            1
        }
        "punch" => {
            for p in ["Head", "Left Leg", "Right Leg"] {
                k(1, p, z, z, "smooth");
                k(25, p, z, z, "smooth");
            }
            k(1, "Torso", z, z, "smooth");
            k(6, "Torso", [0.0, 25.0, 0.0], z, "smooth");
            k(10, "Torso", [0.0, -35.0, 0.0], z, "out");
            k(25, "Torso", z, z, "smooth");
            k(1, "Right Arm", z, z, "smooth");
            k(6, "Right Arm", [60.0, 0.0, 0.0], z, "smooth");
            k(10, "Right Arm", [90.0, -10.0, 0.0], z, "out");
            k(18, "Right Arm", [90.0, -10.0, 0.0], z, "smooth");
            k(25, "Right Arm", z, z, "smooth");
            k(1, "Left Arm", z, z, "smooth");
            k(6, "Left Arm", [70.0, 0.0, -10.0], z, "smooth");
            k(25, "Left Arm", z, z, "smooth");
            24
        }
        _ => return None,
    };
    Some((len, v))
}

fn ease(e: &str) -> Interp {
    match e {
        "out" => Interp::EaseOut,
        "in" => Interp::EaseIn,
        "linear" => Interp::Linear,
        _ => Interp::Bezier,
    }
}

impl App {
    /// True for R15 rigs (they have an UpperTorso joint).
    pub fn rig_is_r15(&self, rig: &str) -> bool {
        self.scene.find(&format!("{rig}/UpperTorso")).is_some()
    }

    /// The joint object of `part` in rig `rig`.
    fn r6_joint(&self, rig: &str, part: &str) -> Result<usize, String> {
        let r15 = self.rig_is_r15(rig);
        let p = part_name_in(r15, part).ok_or_else(|| format!("unknown {} part \"{part}\" (parts: {})", if r15 { "R15" } else { "R6" }, parts(r15).join(", ")))?;
        self.scene.find(&format!("{rig}/{p}")).ok_or_else(|| format!("no R6 rig \"{rig}\" (make one with rig operation create)"))
    }

    /// The rig a command means: `rig`/`name`, or the only rig in the scene.
    fn r6_rig(&self, c: &Value) -> Result<String, String> {
        if let Some(n) = c.get("rig").or_else(|| c.get("name")).and_then(|v| v.as_str()) {
            let n = n.split('/').next().unwrap_or(n);
            if self.scene.find(&format!("{n}/Torso")).is_some() || self.scene.find(&format!("{n}/LowerTorso")).is_some() {
                return Ok(n.to_string());
            }
        }
        let rigs: Vec<String> = self.scene.objects.iter().filter_map(|o| o.name.strip_suffix("/Torso").or_else(|| o.name.strip_suffix("/LowerTorso")).filter(|_| o.kind == Kind::Empty).map(String::from)).collect();
        match rigs.len() {
            0 => Err("No rig in the scene. Make one with {action:'rig', operation:'create'}".into()),
            1 => Ok(rigs[0].clone()),
            _ => Err(format!("Several rigs ({}): pass rig", rigs.join(", "))),
        }
    }

    /// Sets a joint's pose: rotation (degrees, Zalinius axes relative to the rig)
    /// and offset from its rest pivot.
    fn r6_pose(&mut self, rig: &str, part: &str, rot: Vec3, off: Vec3) -> Result<usize, String> {
        let i = self.r6_joint(rig, part)?;
        let r15 = self.rig_is_r15(rig);
        let p = part_name_in(r15, part).unwrap();
        let o = &mut self.scene.objects[i];
        o.local = Some([nw(def_in(r15, p).pivot) + off, rot, Vec3::ONE]);
        o.synced = Some(o.trs());
        Ok(i)
    }

    /// `rig` command: operation create | pose | key | preset | reset.
    pub fn mcp_r6(&mut self, c: &Value, undo: bool) -> Result<Value, String> {
        let op = c.get("operation").or_else(|| c.get("op")).and_then(|v| v.as_str()).unwrap_or("create");
        let v3 = |k: &str| c.get(k).and_then(|v| v.as_array()).filter(|a| a.len() == 3).map(|a| vec3(a[0].as_f64().unwrap_or(0.0) as f32, a[1].as_f64().unwrap_or(0.0) as f32, a[2].as_f64().unwrap_or(0.0) as f32));
        match op {
            "create" => {
                self.undo_point(undo);
                // R15 was removed: every new character is the R6 (old R15 rigs in saved files still work).
                let asked_r15 = c.get("type").or_else(|| c.get("rig_type")).and_then(|v| v.as_str()).is_some_and(|t| t.eq_ignore_ascii_case("r15"));
                let r15 = false;
                let name = self.scene.unique_name(c.get("name").and_then(|v| v.as_str()).unwrap_or(if r15 { "R15 Rig" } else { "R6 Rig" }));
                let mut root = Object::new(name.clone(), Kind::Empty);
                root.pos = v3("location").unwrap_or(Vec3::ZERO);
                // Faces -Y (towards the default view), like RuBlender's rig.
                root.rot = vec3(0.0, 0.0, 180.0 + c.get("yaw").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32);
                let root_m = root.matrix();
                self.scene.objects.push(root);
                let root_i = self.scene.objects.len() - 1;
                let mut joint_m = std::collections::HashMap::new();
                let mut created = vec![name.clone()];
                for &part in parts(r15) {
                    let d = def_in(r15, part);
                    let pm = d.parent.map(|p| joint_m[p]).unwrap_or(root_m);
                    let jm = pm * Mat4::from_translation(nw(d.pivot));
                    joint_m.insert(part, jm);
                    let jn = format!("{name}/{part}");
                    let mut j = Object::new(jn.clone(), Kind::Empty);
                    let (_, r, t) = jm.to_scale_rotation_translation();
                    j.pos = t;
                    j.rot = crate::scene::euler_deg(r);
                    self.scene.objects.push(j);
                    let ji = self.scene.objects.len() - 1;
                    let pi = match d.parent {
                        Some(p) => self.scene.find(&format!("{name}/{p}")).unwrap(),
                        None => root_i,
                    };
                    self.scene.set_parent(ji, Some(pi))?;
                    // The visible part, hanging from the joint (limbs a hair thinner: no z-fighting).
                    let size = nw(d.size).abs();
                    let model = if r15 { None } else { r6_model(part) };
                    let (kind, scale) = if model.is_some() || part == "Head" { (Kind::Mesh, Vec3::ONE) } else if part.contains("Torso") { (Kind::Cube, size / 2.0) } else { (Kind::Cube, size * vec3(0.99, 0.99, 1.0) / 2.0) };
                    let mut m = Object::new(format!("{jn} Mesh"), kind);
                    let mut face_uv = None;
                    if let Some((mesh, uv)) = model {
                        m.mesh = Some(mesh);
                        face_uv = uv;
                    } else if part == "Head" {
                        m.mesh = Some(head_mesh());
                    }
                    if let (Some(uv), Some(mesh)) = (face_uv, m.mesh.as_ref()) {
                        // The classic face, painted on the head (multiplied by the skin colour).
                        if let Ok(img) = image::load_from_memory(include_bytes!("../assets/r6_face.png")) {
                            let img = img.to_rgba8();
                            m.texture = Some(crate::scene::PaintTexture {
                                size: img.width(),
                                uv,
                                sig: crate::mesh::topo_sig(mesh),
                                pixels: std::sync::Arc::new(img.into_raw()),
                            });
                            m.tex_rev = crate::scene::next_id();
                        }
                    }
                    let mm = jm * Mat4::from_translation(nw(d.offset));
                    let (_, r, t) = mm.to_scale_rotation_translation();
                    m.pos = t;
                    m.rot = crate::scene::euler_deg(r);
                    m.scale = scale;
                    m.color = rgb(d.color);
                    m.roughness = 0.55;
                    m.smooth = part == "Head";
                    let has_face = m.texture.is_some();
                    created.push(m.name.clone());
                    self.scene.objects.push(m);
                    let mi = self.scene.objects.len() - 1;
                    self.scene.set_parent(mi, Some(ji))?;
                    created.push(jn.clone());
                    if part == "Head" && !has_face {
                        // A classic smiling face on the front of the head: two oval eyes and a curved smile.
                        let face: [(&str, [f32; 3], Vec3, Kind); 3] = [
                            ("Eye L", [-0.2, 0.62, -0.57], vec3(0.065, 0.05, 0.12), Kind::UvSphere),
                            ("Eye R", [0.2, 0.62, -0.57], vec3(0.065, 0.05, 0.12), Kind::UvSphere),
                            ("Mouth", [0.0, 0.0, 0.0], Vec3::ONE, Kind::Mesh),
                        ];
                        for (fname, at, sc, k) in face {
                            let mut f = Object::new(format!("{jn} {fname}"), k);
                            if fname == "Mouth" {
                                f.mesh = Some(smile_mesh());
                                f.smooth = true;
                            }
                            let fm = jm * Mat4::from_translation(nw(at));
                            let (_, r, t) = fm.to_scale_rotation_translation();
                            f.pos = t;
                            f.rot = crate::scene::euler_deg(r);
                            f.scale = sc;
                            f.color = rgb(0x111111);
                            self.scene.objects.push(f);
                            let fi = self.scene.objects.len() - 1;
                            self.scene.set_parent(fi, Some(ji))?;
                        }
                    }
                }
                self.scene.update_parents();
                Ok(json!({"rig": name, "type": if r15 { "R15" } else { "R6" }, "parts": parts(r15), "objects": created.len() + 3, "note": format!("{} rig made of Roblox-sized parts, facing -Y. Its joints are named '{name}/<Part>'. Pose with operation pose (bone + rotation, or bones: {{part: {{rotation, offset}}}}; rotations in degrees), add frame to keyframe it, or play a preset: {PRESETS}. Move the whole rig by moving '{name}'.{}", if r15 { "R15" } else { "R6" }, if asked_r15 { " (R15 is no longer offered: this is the R6 character)" } else { "" })}))
            }
            "pose" | "key" => {
                let rig = self.r6_rig(c)?;
                let frame = c.get("frame").and_then(|v| v.as_i64()).map(|f| f as i32).or(if op == "key" { Some(self.frame) } else { None });
                let interp = ease(c.get("ease").and_then(|v| v.as_str()).unwrap_or("smooth"));
                let mut poses: Vec<(String, Vec3, Vec3)> = Vec::new();
                if let Some(b) = c.get("bones").and_then(|v| v.as_object()) {
                    for (part, p) in b {
                        let g = |k: &str| p.get(k).and_then(|v| v.as_array()).filter(|a| a.len() == 3).map(|a| vec3(a[0].as_f64().unwrap_or(0.0) as f32, a[1].as_f64().unwrap_or(0.0) as f32, a[2].as_f64().unwrap_or(0.0) as f32));
                        poses.push((part.clone(), g("rotation").unwrap_or(Vec3::ZERO), g("offset").or_else(|| g("position")).unwrap_or(Vec3::ZERO)));
                    }
                } else {
                    let part = c.get("bone").or_else(|| c.get("part")).and_then(|v| v.as_str()).ok_or("pose needs bone (a part name) or bones {part: {rotation, offset}}")?;
                    poses.push((part.to_string(), v3("rotation").unwrap_or(Vec3::ZERO), v3("offset").unwrap_or(Vec3::ZERO)));
                }
                self.undo_point(undo);
                for (part, rot, off) in &poses {
                    let i = self.r6_pose(&rig, part, *rot, *off)?;
                    if let Some(f) = frame {
                        let o = &mut self.scene.objects[i];
                        o.insert_key(f);
                        if let Some(k) = o.keys.iter_mut().find(|k| k.frame == f) {
                            k.interp = interp;
                        }
                        if f > self.frame_end {
                            self.frame_end = f;
                        }
                    }
                }
                self.scene.update_parents();
                Ok(json!({"rig": rig, "posed": poses.iter().map(|p| p.0.clone()).collect::<Vec<_>>(), "frame": frame}))
            }
            "preset" => {
                let rig = self.r6_rig(c)?;
                let pn = c.get("preset").and_then(|v| v.as_str()).ok_or_else(|| format!("preset needs preset: {PRESETS}"))?;
                let (len, keys) = preset(pn).ok_or_else(|| format!("no preset \"{pn}\" ({PRESETS})"))?;
                let start = c.get("frame").and_then(|v| v.as_i64()).unwrap_or(1) as i32;
                self.undo_point(undo);
                let r15 = self.rig_is_r15(&rig);
                for &part in parts(r15) {
                    let i = self.r6_joint(&rig, part)?;
                    self.scene.objects[i].keys.retain(|k| k.frame < start || k.frame > start + len);
                }
                let mut keys = keys;
                if r15 {
                    keys = r15_keys(keys);
                }
                for (f, part, r, d, e) in keys {
                    let rot = rot_to_nw(Vec3::from_array(r) * (std::f32::consts::PI / 180.0));
                    let i = self.r6_pose(&rig, part, rot, nw(d))?;
                    let fr = f + start - 1;
                    let o = &mut self.scene.objects[i];
                    o.insert_key(fr);
                    if let Some(k) = o.keys.iter_mut().find(|k| k.frame == fr) {
                        k.interp = ease(e);
                    }
                }
                if start + len > self.frame_end {
                    self.frame_end = start + len;
                }
                self.evaluate_all();
                Ok(json!({"rig": rig, "preset": pn, "frames": [start, start + len], "note": "Play the timeline to see it (timeline play true)."}))
            }
            "reset" => {
                let rig = self.r6_rig(c)?;
                self.undo_point(undo);
                for &part in parts(self.rig_is_r15(&rig)) {
                    self.r6_pose(&rig, part, Vec3::ZERO, Vec3::ZERO)?;
                }
                self.scene.update_parents();
                Ok(json!({"rig": rig, "reset": true}))
            }
            o => Err(format!("rig operation \"{o}\": create | pose | key | preset | reset")),
        }
    }
}

/// R6 preset keys moved onto an R15 rig: limbs drive the upper parts, and elbows and knees
/// bend a little with them so walks and runs look natural.
fn r15_keys(keys: Vec<PKey>) -> Vec<PKey> {
    let mut out = Vec::new();
    for (f, p, r, d, e) in keys {
        let q = to_r15(p);
        out.push((f, q, r, d, e));
        let (lower, bend) = match q {
            "RightUpperArm" => ("RightLowerArm", (r[0].abs() * 0.35).min(40.0)),
            "LeftUpperArm" => ("LeftLowerArm", (r[0].abs() * 0.35).min(40.0)),
            "RightUpperLeg" => ("RightLowerLeg", -(r[0].max(0.0) * 0.6).min(70.0)),
            "LeftUpperLeg" => ("LeftLowerLeg", -(r[0].max(0.0) * 0.6).min(70.0)),
            _ => continue,
        };
        out.push((f, lower, [bend, 0.0, 0.0], [0.0; 3], e));
    }
    out
}

/// Rig-space (Roblox axes) data for exporters, R15.
pub fn pivot15(part: &str) -> [f32; 3] {
    def15(part).pivot
}
pub fn offset15(part: &str) -> [f32; 3] {
    def15(part).offset
}
pub fn size15(part: &str) -> [f32; 3] {
    def15(part).size
}
pub fn parent15(part: &str) -> Option<&'static str> {
    def15(part).parent
}

/// Rig-space (Roblox axes) data for exporters.
/// A joint's rest position under its parent (Zalinius axes).
pub fn rest_local(part: &str) -> Vec3 {
    nw(def(part).pivot)
}

pub fn pivot(part: &str) -> [f32; 3] {
    def(part).pivot
}
pub fn offset(part: &str) -> [f32; 3] {
    def(part).offset
}
pub fn size(part: &str) -> [f32; 3] {
    def(part).size
}
pub fn parent(part: &str) -> Option<&'static str> {
    def(part).parent
}
