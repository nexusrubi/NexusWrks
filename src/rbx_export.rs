//! Roblox export: the scene (or an R6 rig, or its animation) as a Roblox model file
//! that Studio opens with "Insert from File": binary .rbxm, XML .rbxmx, or a place
//! (.rbxl/.rbxlx). Cubes, spheres and cylinders become Parts; any other mesh is
//! rebuilt from thin WedgeParts (two per triangle) so it needs no uploaded MeshId.
//! R6 rigs become real characters (Humanoid + Motor6Ds), with their animation as a
//! KeyframeSequence in AnimSaves. Sizes: 1 metre = 1 stud; Roblox is Y up.

use crate::app::App;
use crate::scene::{Interp, Kind, Object};
use macroquad::prelude::*;

// ------------------------------------------------------------------ instance tree

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub enum PV {
    Str(String),
    Content(String),
    Bool(bool),
    Int(i32),
    Float(f32),
    Token(u32),
    Ref(Option<usize>),
    V3([f32; 3]),
    /// Position, then the rotation matrix row by row.
    CF([f32; 3], [f32; 9]),
    Color3([f32; 3]),
    C3u8([f32; 3]),
    // UI types (ScreenGui exports from the UI Creator).
    /// Scale, offset.
    UDim(f32, i32),
    /// X scale, X offset, Y scale, Y offset.
    UDim2(f32, i32, f32, i32),
    V2([f32; 2]),
    /// Family (rbxasset://fonts/families/...json), weight (100..900), style (0 normal, 1 italic).
    Font(String, u16, u8),
    /// Keypoints: time, r, g, b, envelope.
    ColorSeq(Vec<[f32; 5]>),
    /// Keypoints: time, value, envelope.
    NumSeq(Vec<[f32; 3]>),
}

impl PV {
    fn tag(&self) -> u8 {
        match self {
            PV::Str(_) | PV::Content(_) => 0x01,
            PV::Bool(_) => 0x02,
            PV::Int(_) => 0x03,
            PV::Float(_) => 0x04,
            PV::Color3(_) => 0x0c,
            PV::V3(_) => 0x0e,
            PV::CF(..) => 0x10,
            PV::Token(_) => 0x12,
            PV::Ref(_) => 0x13,
            PV::C3u8(_) => 0x1a,
            PV::UDim(..) => 0x06,
            PV::UDim2(..) => 0x07,
            PV::V2(_) => 0x0d,
            PV::NumSeq(_) => 0x15,
            PV::ColorSeq(_) => 0x16,
            PV::Font(..) => 0x20,
        }
    }
    fn default_like(&self) -> PV {
        match self {
            PV::Str(_) => PV::Str(String::new()),
            PV::Content(_) => PV::Content(String::new()),
            PV::Bool(_) => PV::Bool(false),
            PV::Int(_) => PV::Int(0),
            PV::Float(_) => PV::Float(0.0),
            PV::Token(_) => PV::Token(0),
            PV::Ref(_) => PV::Ref(None),
            PV::V3(_) => PV::V3([0.0; 3]),
            PV::CF(..) => PV::CF([0.0; 3], IDENT),
            PV::Color3(_) => PV::Color3([1.0; 3]),
            PV::C3u8(_) => PV::C3u8([0.64, 0.64, 0.65]),
            PV::UDim(..) => PV::UDim(0.0, 0),
            PV::UDim2(..) => PV::UDim2(0.0, 0, 0.0, 0),
            PV::V2(_) => PV::V2([0.0; 2]),
            PV::NumSeq(_) => PV::NumSeq(vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]]),
            PV::ColorSeq(_) => PV::ColorSeq(vec![[0.0, 1.0, 1.0, 1.0, 0.0], [1.0, 1.0, 1.0, 1.0, 0.0]]),
            PV::Font(..) => PV::Font("rbxasset://fonts/families/SourceSansPro.json".into(), 400, 0),
        }
    }
}

const IDENT: [f32; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];

pub struct Node {
    pub cls: &'static str,
    pub props: Vec<(&'static str, PV)>,
    pub parent: Option<usize>,
}

#[derive(Default)]
pub struct Tree {
    pub nodes: Vec<Node>,
}

impl Tree {
    pub fn add(&mut self, parent: Option<usize>, cls: &'static str, name: &str, mut props: Vec<(&'static str, PV)>) -> usize {
        props.insert(0, ("Name", PV::Str(name.to_string())));
        self.nodes.push(Node { cls, props, parent });
        self.nodes.len() - 1
    }
    fn set(&mut self, i: usize, k: &'static str, v: PV) {
        let p = &mut self.nodes[i].props;
        match p.iter_mut().find(|(n, _)| *n == k) {
            Some(e) => e.1 = v,
            None => p.push((k, v)),
        }
    }
    fn children(&self, i: Option<usize>) -> impl Iterator<Item = usize> + '_ {
        self.nodes.iter().enumerate().filter(move |(_, n)| n.parent == i).map(|(j, _)| j)
    }

    // -------------------------------------------------------------- XML
    pub fn to_rbxmx(&self) -> String {
        let mut s = String::from("<roblox xmlns:xmime=\"http://www.w3.org/2005/05/xmlmime\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xsi:noNamespaceSchemaLocation=\"http://www.roblox.com/roblox.xsd\" version=\"4\">\n<External>null</External><External>nil</External>\n");
        for r in self.children(None).collect::<Vec<_>>() {
            self.xml_item(r, &mut s);
            s.push('\n');
        }
        s.push_str("</roblox>\n");
        s
    }
    fn xml_item(&self, i: usize, s: &mut String) {
        let n = &self.nodes[i];
        s.push_str(&format!("<Item class=\"{}\" referent=\"{}\"><Properties>", n.cls, refname(i)));
        for (k, v) in &n.props {
            s.push_str(&xml_prop(k, v));
        }
        s.push_str("</Properties>");
        for c in self.children(Some(i)).collect::<Vec<_>>() {
            self.xml_item(c, s);
        }
        s.push_str("</Item>");
    }

    // -------------------------------------------------------------- binary
    pub fn to_rbxm(&self) -> Vec<u8> {
        let mut classes: Vec<&'static str> = self.nodes.iter().map(|n| n.cls).collect();
        classes.sort();
        classes.dedup();
        let by_class: Vec<Vec<usize>> = classes.iter().map(|c| (0..self.nodes.len()).filter(|&i| self.nodes[i].cls == *c).collect()).collect();
        let mut out = Vec::new();
        out.extend_from_slice(b"<roblox!");
        out.extend_from_slice(&[0x89, 0xff, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0]);
        out.extend_from_slice(&(classes.len() as i32).to_le_bytes());
        out.extend_from_slice(&(self.nodes.len() as i32).to_le_bytes());
        out.extend_from_slice(&[0; 8]);
        {
            let mut m = Vec::new();
            u32w(&mut m, 1);
            strw(&mut m, "ExplicitAutoJoints");
            strw(&mut m, "true");
            chunk(&mut out, b"META", &m, true);
        }
        for (id, insts) in by_class.iter().enumerate() {
            let service = classes[id] == "Workspace";
            let mut b = Vec::new();
            u32w(&mut b, id as u32);
            strw(&mut b, classes[id]);
            b.push(service as u8);
            u32w(&mut b, insts.len() as u32);
            b.extend(refs_i(&insts.iter().map(|&i| i as i32).collect::<Vec<_>>()));
            if service {
                b.extend(insts.iter().map(|_| 1u8));
            }
            chunk(&mut out, b"INST", &b, true);
        }
        for (id, insts) in by_class.iter().enumerate() {
            let mut names: Vec<(&'static str, PV)> = Vec::new();
            for &i in insts {
                for (k, v) in &self.nodes[i].props {
                    if !names.iter().any(|(n, _)| n == k) {
                        names.push((k, v.default_like()));
                    }
                }
            }
            for (k, def) in names {
                let vals: Vec<PV> = insts.iter().map(|&i| self.nodes[i].props.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone()).unwrap_or_else(|| def.clone())).collect();
                let mut b = Vec::new();
                u32w(&mut b, id as u32);
                strw(&mut b, k);
                b.push(def.tag());
                write_values(&mut b, &vals);
                chunk(&mut out, b"PROP", &b, true);
            }
        }
        {
            let mut b = vec![0u8];
            u32w(&mut b, self.nodes.len() as u32);
            b.extend(refs_i(&(0..self.nodes.len() as i32).collect::<Vec<_>>()));
            b.extend(refs_i(&self.nodes.iter().map(|n| n.parent.map_or(-1, |p| p as i32)).collect::<Vec<_>>()));
            chunk(&mut out, b"PRNT", &b, true);
        }
        chunk(&mut out, b"END\0", b"</roblox>", false);
        out
    }
}

fn refname(i: usize) -> String {
    format!("RBX{:08X}", i)
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn num(v: f32) -> String {
    if v.abs() < 1e-9 || !v.is_finite() {
        return "0".into();
    }
    let s = format!("{:.6}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    s.to_string()
}

fn u8c(c: f32) -> u8 {
    (c.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn xml_prop(name: &str, v: &PV) -> String {
    let n = esc(name);
    match v {
        PV::Str(s) => format!("<string name=\"{n}\">{}</string>", esc(s)),
        PV::Content(s) if s.is_empty() => format!("<Content name=\"{n}\"><null></null></Content>"),
        PV::Content(s) => format!("<Content name=\"{n}\"><url>{}</url></Content>", esc(s)),
        PV::Bool(b) => format!("<bool name=\"{n}\">{b}</bool>"),
        PV::Int(i) => format!("<int name=\"{n}\">{i}</int>"),
        PV::Float(f) => format!("<float name=\"{n}\">{}</float>", num(*f)),
        PV::Token(t) => format!("<token name=\"{n}\">{t}</token>"),
        PV::Ref(r) => format!("<Ref name=\"{n}\">{}</Ref>", r.map_or("null".into(), refname)),
        PV::V3(a) => format!("<Vector3 name=\"{n}\"><X>{}</X><Y>{}</Y><Z>{}</Z></Vector3>", num(a[0]), num(a[1]), num(a[2])),
        PV::CF(p, r) => {
            let mut s = format!("<CoordinateFrame name=\"{n}\"><X>{}</X><Y>{}</Y><Z>{}</Z>", num(p[0]), num(p[1]), num(p[2]));
            for (k, tag) in ["R00", "R01", "R02", "R10", "R11", "R12", "R20", "R21", "R22"].iter().enumerate() {
                s.push_str(&format!("<{tag}>{}</{tag}>", num(r[k])));
            }
            s + "</CoordinateFrame>"
        }
        PV::Color3(c) => format!("<Color3 name=\"{n}\"><R>{}</R><G>{}</G><B>{}</B></Color3>", num(c[0]), num(c[1]), num(c[2])),
        PV::C3u8(c) => format!("<Color3uint8 name=\"{n}\">{}</Color3uint8>", 0xff00_0000u32 | (u8c(c[0]) as u32) << 16 | (u8c(c[1]) as u32) << 8 | u8c(c[2]) as u32),
        PV::UDim(s, o) => format!("<UDim name=\"{n}\"><S>{}</S><O>{o}</O></UDim>", num(*s)),
        PV::UDim2(xs, xo, ys, yo) => format!("<UDim2 name=\"{n}\"><XS>{}</XS><XO>{xo}</XO><YS>{}</YS><YO>{yo}</YO></UDim2>", num(*xs), num(*ys)),
        PV::V2(v) => format!("<Vector2 name=\"{n}\"><X>{}</X><Y>{}</Y></Vector2>", num(v[0]), num(v[1])),
        PV::Font(f, w, st) => format!("<Font name=\"{n}\"><Family><url>{}</url></Family><Weight>{w}</Weight><Style>{}</Style></Font>", esc(f), if *st == 1 { "Italic" } else { "Normal" }),
        PV::ColorSeq(k) => format!("<ColorSequence name=\"{n}\">{}</ColorSequence>", k.iter().map(|p| p.iter().map(|v| num(*v)).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join(" ")),
        PV::NumSeq(k) => format!("<NumberSequence name=\"{n}\">{}</NumberSequence>", k.iter().map(|p| p.iter().map(|v| num(*v)).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join(" ")),
    }
}

fn u32w(b: &mut Vec<u8>, v: u32) {
    b.extend_from_slice(&v.to_le_bytes());
}
fn strw(b: &mut Vec<u8>, s: &str) {
    u32w(b, s.len() as u32);
    b.extend_from_slice(s.as_bytes());
}
fn interleave(words: &[u32]) -> Vec<u8> {
    let n = words.len();
    let mut out = vec![0u8; n * 4];
    for (i, v) in words.iter().enumerate() {
        out[i] = (v >> 24) as u8;
        out[n + i] = (v >> 16) as u8;
        out[2 * n + i] = (v >> 8) as u8;
        out[3 * n + i] = *v as u8;
    }
    out
}
fn rbx_float(f: f32) -> u32 {
    f.to_bits().rotate_left(1)
}
fn zig(x: i32) -> u32 {
    ((x << 1) ^ (x >> 31)) as u32
}
fn refs_i(refs: &[i32]) -> Vec<u8> {
    let mut prev = 0;
    interleave(
        &refs
            .iter()
            .map(|&r| {
                let d = r - prev;
                prev = r;
                zig(d)
            })
            .collect::<Vec<_>>(),
    )
}
fn floats_i(fs: impl Iterator<Item = f32>) -> Vec<u8> {
    interleave(&fs.map(rbx_float).collect::<Vec<_>>())
}

/// LZ4 block of literals only: valid for every LZ4 decoder.
fn lz4_literal(data: &[u8]) -> Vec<u8> {
    let n = data.len();
    let mut out = vec![(n.min(15) as u8) << 4];
    if n >= 15 {
        let mut r = n - 15;
        while r >= 255 {
            out.push(255);
            r -= 255;
        }
        out.push(r as u8);
    }
    out.extend_from_slice(data);
    out
}

fn chunk(out: &mut Vec<u8>, tag: &[u8; 4], data: &[u8], compress: bool) {
    out.extend_from_slice(tag);
    if compress {
        let c = lz4_literal(data);
        u32w(out, c.len() as u32);
        u32w(out, data.len() as u32);
        u32w(out, 0);
        out.extend(c);
    } else {
        u32w(out, 0);
        u32w(out, data.len() as u32);
        u32w(out, 0);
        out.extend_from_slice(data);
    }
}

fn write_values(b: &mut Vec<u8>, vals: &[PV]) {
    match &vals[0] {
        PV::Str(_) | PV::Content(_) => {
            for v in vals {
                if let PV::Str(s) | PV::Content(s) = v {
                    strw(b, s);
                }
            }
        }
        PV::Bool(_) => b.extend(vals.iter().map(|v| matches!(v, PV::Bool(true)) as u8)),
        PV::Int(_) => b.extend(interleave(&vals.iter().map(|v| if let PV::Int(i) = v { zig(*i) } else { 0 }).collect::<Vec<_>>())),
        PV::Float(_) => b.extend(floats_i(vals.iter().map(|v| if let PV::Float(f) = v { *f } else { 0.0 }))),
        PV::Token(_) => b.extend(interleave(&vals.iter().map(|v| if let PV::Token(t) = v { *t } else { 0 }).collect::<Vec<_>>())),
        PV::Ref(_) => b.extend(refs_i(&vals.iter().map(|v| if let PV::Ref(Some(r)) = v { *r as i32 } else { -1 }).collect::<Vec<_>>())),
        PV::V3(_) | PV::Color3(_) => {
            for k in 0..3 {
                b.extend(floats_i(vals.iter().map(|v| match v {
                    PV::V3(a) | PV::Color3(a) => a[k],
                    _ => 0.0,
                })));
            }
        }
        PV::C3u8(_) => {
            for k in 0..3 {
                b.extend(vals.iter().map(|v| if let PV::C3u8(c) = v { u8c(c[k]) } else { 0 }));
            }
        }
        PV::UDim(..) => {
            b.extend(floats_i(vals.iter().map(|v| if let PV::UDim(s, _) = v { *s } else { 0.0 })));
            b.extend(interleave(&vals.iter().map(|v| if let PV::UDim(_, o) = v { zig(*o) } else { 0 }).collect::<Vec<_>>()));
        }
        PV::UDim2(..) => {
            // X scales, Y scales, X offsets, Y offsets.
            b.extend(floats_i(vals.iter().map(|v| if let PV::UDim2(xs, ..) = v { *xs } else { 0.0 })));
            b.extend(floats_i(vals.iter().map(|v| if let PV::UDim2(_, _, ys, _) = v { *ys } else { 0.0 })));
            b.extend(interleave(&vals.iter().map(|v| if let PV::UDim2(_, xo, ..) = v { zig(*xo) } else { 0 }).collect::<Vec<_>>()));
            b.extend(interleave(&vals.iter().map(|v| if let PV::UDim2(.., yo) = v { zig(*yo) } else { 0 }).collect::<Vec<_>>()));
        }
        PV::V2(_) => {
            for k in 0..2 {
                b.extend(floats_i(vals.iter().map(|v| if let PV::V2(a) = v { a[k] } else { 0.0 })));
            }
        }
        PV::NumSeq(_) | PV::ColorSeq(_) => {
            for v in vals {
                let pts: Vec<&[f32]> = match v {
                    PV::NumSeq(k) => k.iter().map(|p| &p[..]).collect(),
                    PV::ColorSeq(k) => k.iter().map(|p| &p[..]).collect(),
                    _ => Vec::new(),
                };
                u32w(b, pts.len() as u32);
                for p in pts {
                    for x in p {
                        b.extend_from_slice(&x.to_le_bytes());
                    }
                }
            }
        }
        PV::Font(..) => {
            for v in vals {
                if let PV::Font(f, w, st) = v {
                    strw(b, f);
                    b.extend_from_slice(&w.to_le_bytes());
                    b.push(*st);
                    strw(b, "");
                }
            }
        }
        PV::CF(..) => {
            for v in vals {
                if let PV::CF(_, r) = v {
                    b.push(0);
                    for x in r {
                        b.extend_from_slice(&x.to_le_bytes());
                    }
                }
            }
            for k in 0..3 {
                b.extend(floats_i(vals.iter().map(|v| if let PV::CF(p, _) = v { p[k] } else { 0.0 })));
            }
        }
    }
}

// ------------------------------------------------------------------ maths

/// NexusWorks (Z up) to Roblox (Y up): (x, y, z) -> (x, z, -y).
fn to_rb(v: Vec3) -> Vec3 {
    vec3(v.x, v.z, -v.y)
}
fn conv_q(q: Quat) -> Quat {
    let c = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
    (c * q * c.inverse()).normalize()
}
/// Rigid CFrame value.
fn cf(pos: Vec3, rot: Mat3) -> PV {
    // Mat3 is column-major: row r, column c = col(c)[r].
    let mut r = [0.0; 9];
    for row in 0..3 {
        for col in 0..3 {
            r[row * 3 + col] = rot.col(col)[row];
        }
    }
    PV::CF(pos.to_array(), r)
}
fn cf_m(m: Mat4) -> PV {
    cf(m.w_axis.truncate(), Mat3::from_mat4(m))
}
fn rgb(c: Color) -> [f32; 3] {
    [c.r, c.g, c.b]
}

const MATERIAL_PLASTIC: u32 = 256;
const MATERIAL_SMOOTH: u32 = 272;
const MATERIAL_NEON: u32 = 288;
const MATERIAL_METAL: u32 = 1088;
const MATERIAL_GLASS: u32 = 1568;

struct Look {
    color: [f32; 3],
    material: u32,
    transparency: f32,
    reflectance: f32,
    anchored: bool,
    collide: bool,
}

fn look_of(o: &Object) -> Look {
    let transparency = (1.0 - o.color.a).clamp(0.0, 1.0);
    let material = if o.emission > 0.5 {
        MATERIAL_NEON
    } else if transparency > 0.1 {
        MATERIAL_GLASS
    } else if o.metallic > 0.6 {
        MATERIAL_METAL
    } else if o.roughness < 0.3 {
        MATERIAL_SMOOTH
    } else {
        MATERIAL_PLASTIC
    };
    let (anchored, collide) = match &o.physics {
        Some(p) => (p.anchored, true),
        None => (true, true),
    };
    Look { color: rgb(o.color), material, transparency, reflectance: if o.metallic > 0.8 { 0.2 } else { 0.0 }, anchored, collide }
}

fn part(t: &mut Tree, parent: usize, cls: &'static str, name: &str, cframe: PV, size: Vec3, look: &Look, shape: Option<u32>) -> usize {
    let s = size.abs().max(Vec3::splat(0.001));
    let mut props = vec![
        ("CFrame", cframe),
        ("size", PV::V3(s.to_array())),
        ("Color3uint8", PV::C3u8(look.color)),
        ("Material", PV::Token(look.material)),
        ("Transparency", PV::Float(look.transparency)),
        ("Reflectance", PV::Float(look.reflectance)),
        ("Anchored", PV::Bool(look.anchored)),
        ("CanCollide", PV::Bool(look.collide)),
        ("TopSurface", PV::Token(0)),
        ("BottomSurface", PV::Token(0)),
    ];
    if cls == "Part" {
        props.push(("shape", PV::Token(shape.unwrap_or(1))));
    }
    t.add(Some(parent), cls, name, props)
}

const MAX_TRIS: usize = 10_000;
/// Triangles shared by every non-block mesh in one export, so Studio stays smooth.
const SCENE_TRIS: usize = 5_000;

/// A flat rectangle face as one thin Part (instead of four wedges).
fn rect_part(f: [Vec3; 4]) -> Option<(PV, Vec3)> {
    let [a, b, c, d] = f;
    let (e1, e2) = (b - a, d - a);
    let (l1, l2) = (e1.length(), e2.length());
    if l1 < 1e-4 || l2 < 1e-4 {
        return None;
    }
    if (c - (a + e1 + e2)).length() > 1e-3 * l1.max(l2) || e1.dot(e2).abs() > 1e-3 * l1 * l2 {
        return None;
    }
    let x = e1 / l1;
    let z = e2 / l2;
    let y = z.cross(x);
    Some((cf((a + c) * 0.5, Mat3::from_cols(x, y, z)), vec3(l1, THICK, l2)))
}
const THICK: f32 = 0.001;

/// Classic two-wedge triangle (the longest edge split at the foot of the opposite corner).
fn triangle_wedges(mut a: Vec3, mut b: Vec3, mut c: Vec3) -> Vec<(PV, Vec3)> {
    let (ab, ac, bc) = (b - a, c - a, c - b);
    let (abd, acd, bcd) = (ab.length_squared(), ac.length_squared(), bc.length_squared());
    if abd >= acd && abd > bcd {
        std::mem::swap(&mut c, &mut a);
    } else if acd > bcd && acd > abd {
        std::mem::swap(&mut a, &mut b);
    }
    let (ab, ac, bc) = (b - a, c - a, c - b);
    let right = ac.cross(ab);
    if right.length_squared() < 1e-12 {
        return Vec::new();
    }
    let right = right.normalize();
    let up = bc.cross(right).normalize();
    let back = bc.normalize();
    let height = ab.dot(up).abs();
    if height < 1e-5 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let l0 = ab.dot(back).abs();
    let l1 = ac.dot(back).abs();
    if l0 > 1e-5 {
        out.push((cf((a + b) * 0.5, Mat3::from_cols(right, up, back)), vec3(THICK, height, l0)));
    }
    if l1 > 1e-5 {
        out.push((cf((a + c) * 0.5, Mat3::from_cols(-right, up, -back)), vec3(THICK, height, l1)));
    }
    out
}

/// R6 joint data in rig space (Roblox axes): Motor6D name, C0 position and rotation rows.
fn r6_c0(part: &str) -> (&'static str, [f32; 3], [f32; 9]) {
    let torso = [-1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0];
    let right = [0.0, 0.0, 1.0, 0.0, 1.0, 0.0, -1.0, 0.0, 0.0];
    let left = [0.0, 0.0, -1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0];
    match part {
        "Torso" => ("RootJoint", [0.0, 0.0, 0.0], torso),
        "Head" => ("Neck", [0.0, 1.0, 0.0], torso),
        "Right Arm" => ("Right Shoulder", [1.0, 0.5, 0.0], right),
        "Left Arm" => ("Left Shoulder", [-1.0, 0.5, 0.0], left),
        "Right Leg" => ("Right Hip", [1.0, -1.0, 0.0], right),
        _ => ("Left Hip", [-1.0, -1.0, 0.0], left),
    }
}
fn rows_to_mat3(r: [f32; 9]) -> Mat3 {
    Mat3::from_cols(vec3(r[0], r[3], r[6]), vec3(r[1], r[4], r[7]), vec3(r[2], r[5], r[8]))
}
fn c0_mat(part: &str) -> Mat4 {
    let (_, p, r) = r6_c0(part);
    Mat4::from_cols(rows_to_mat3(r).x_axis.extend(0.0), rows_to_mat3(r).y_axis.extend(0.0), rows_to_mat3(r).z_axis.extend(0.0), Vec3::from_array(p).extend(1.0))
}
fn ease_tokens(i: Interp) -> (u32, u32) {
    match i {
        Interp::Linear => (0, 0),
        Interp::Constant => (1, 0),
        Interp::Elastic => (2, 1),
        Interp::Bounce => (4, 1),
        Interp::EaseIn => (3, 0),
        Interp::EaseOut => (3, 1),
        _ => (3, 2),
    }
}

/// What to export.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum What {
    Scene,
    Rig,
    Animation,
}

pub struct Export {
    pub bytes: Vec<u8>,
    pub ext: &'static str,
    pub parts: usize,
    pub notes: Vec<String>,
}

impl App {
    /// Names of the R6 rigs in the scene (root empties made by the `rig` action).
    pub fn r6_rigs(&self) -> Vec<String> {
        self.scene
            .objects
            .iter()
            .filter(|o| o.kind == Kind::Empty && o.parent.is_none())
            .filter(|o| ["Torso", "LowerTorso"].iter().any(|p| self.scene.find(&format!("{}/{p}", o.name)).is_some_and(|t| self.scene.objects[t].parent.as_deref() == Some(o.name.as_str()))))
            .map(|o| o.name.clone())
            .collect()
    }

    /// Builds the Roblox file. `format`: rbxm (default), rbxmx, rbxl, rbxlx, lua (animation script).
    pub fn roblox_export(&mut self, what: What, rig: Option<&str>, format: &str, model_name: &str) -> Result<Export, String> {
        let rigs = self.r6_rigs();
        let pick_rig = |rig: Option<&str>| -> Result<String, String> {
            match rig {
                Some(r) => rigs.iter().find(|n| n.as_str() == r).cloned().ok_or_else(|| format!("no R6 rig named \"{r}\" (rigs: {})", if rigs.is_empty() { "none — make one with the rig action".into() } else { rigs.join(", ") })),
                None => rigs.first().cloned().ok_or_else(|| "no R6 rig in the scene — make one with the rig action (operation create)".into()),
            }
        };
        let mut notes = Vec::new();
        let mut t = Tree::default();
        let fmt = format.to_ascii_lowercase();
        if fmt == "lua" {
            let r = pick_rig(rig)?;
            let s = self.r6_lua(&r)?;
            return Ok(Export { bytes: s.into_bytes(), ext: "lua", parts: 0, notes: vec!["Paste it into the Roblox Studio command bar: it adds the KeyframeSequence to ServerStorage.".into()] });
        }
        match what {
            What::Animation => {
                let r = pick_rig(rig)?;
                self.r6_keyframes(&mut t, None, &r)?;
            }
            What::Rig => {
                let r = pick_rig(rig)?;
                self.r6_model(&mut t, None, &r, false);
            }
            What::Scene => {
                let root = t.add(None, "Model", model_name, vec![]);
                self.scene_parts(&mut t, root, &rigs, &mut notes);
                if t.nodes.len() == 1 {
                    return Err("Nothing to export: the scene has no visible objects.".into());
                }
            }
        }
        let place = fmt.starts_with("rbxl");
        if place {
            let ws = t.add(None, "Workspace", "Workspace", vec![]);
            for i in 0..t.nodes.len() - 1 {
                if t.nodes[i].parent.is_none() {
                    t.nodes[i].parent = Some(ws);
                }
            }
            // Workspace first.
            let n = t.nodes.len() - 1;
            t.nodes.swap(0, n);
            for node in &mut t.nodes {
                node.parent = node.parent.map(|p| if p == n { 0 } else if p == 0 { n } else { p });
            }
            for node in &mut t.nodes {
                for (_, v) in &mut node.props {
                    if let PV::Ref(Some(r)) = v {
                        *r = if *r == n { 0 } else if *r == 0 { n } else { *r };
                    }
                }
            }
        }
        let parts = t.nodes.iter().filter(|n| matches!(n.cls, "Part" | "WedgePart" | "CornerWedgePart" | "SpawnLocation" | "Seat" | "VehicleSeat" | "TrussPart")).count();
        let xml = fmt.ends_with('x');
        let (bytes, ext) = match (place, xml) {
            (false, false) => (t.to_rbxm(), "rbxm"),
            (false, true) => (t.to_rbxmx().into_bytes(), "rbxmx"),
            (true, false) => (t.to_rbxm(), "rbxl"),
            (true, true) => (t.to_rbxmx().into_bytes(), "rbxlx"),
        };
        Ok(Export { bytes, ext, parts, notes })
    }

    fn scene_parts(&mut self, t: &mut Tree, root: usize, rigs: &[String], notes: &mut Vec<String>) {
        // Builds ("House/Kitchen/Fridge/Body") become nested Models.
        let mut groups: std::collections::HashMap<String, usize> = Default::default();
        let mut group_of = |t: &mut Tree, name: &str| -> usize {
            let segs: Vec<&str> = name.split('/').collect();
            let mut parent = root;
            let mut path = String::new();
            for s in &segs[..segs.len().saturating_sub(1)] {
                if !path.is_empty() {
                    path.push('/');
                }
                path.push_str(s);
                parent = *groups.entry(path.clone()).or_insert_with(|| t.add(Some(parent), "Model", s, vec![]));
            }
            parent
        };
        for r in rigs {
            if self.scene.find(r).is_some_and(|i| self.scene.objects[i].visible) {
                self.r6_model(t, Some(root), r, true);
            }
        }
        let mut capped = 0;
        // Share a triangle budget across the scene's meshes, by size.
        let tri_count = |o: &Object| o.mesh.as_ref().map_or(0, |m| m.faces.iter().map(|f| f.len().saturating_sub(2)).sum::<usize>());
        let total: usize = self.scene.objects.iter().filter(|o| o.visible).map(|o| tri_count(o)).sum();
        let mut shrunk = 0;
        for o in &self.scene.objects {
            if !o.visible || rigs.iter().any(|r| o.name == *r || o.name.starts_with(&format!("{r}/"))) {
                continue;
            }
            let leaf = o.name.rsplit('/').next().unwrap_or(&o.name).to_string();
            let m = o.matrix();
            let (s, q, p) = m.to_scale_rotation_translation();
            let rot = Mat3::from_quat(conv_q(q));
            let pos = to_rb(p);
            // Local size axes in Roblox order: x, z(NW), y(NW).
            let srb = vec3(s.x, s.z, s.y);
            if let Some(c) = &o.sfx {
                let parent = group_of(t, &o.name);
                let look = Look { color: [1.0, 0.8, 0.3], material: MATERIAL_PLASTIC, transparency: 1.0, reflectance: 0.0, anchored: true, collide: false };
                let pi = part(t, parent, "Part", &leaf, cf(pos, rot), Vec3::splat(0.5), &look, None);
                t.add(Some(pi), "Sound", &c.preset, vec![("SoundId", PV::Content(String::new())), ("Volume", PV::Float(c.volume.min(10.0))), ("PlaybackSpeed", PV::Float(c.pitch)), ("Looped", PV::Bool(c.looped))]);
                continue;
            }
            match o.kind {
                Kind::Camera | Kind::Empty | Kind::Armature => continue,
                Kind::Light => {
                    let parent = group_of(t, &o.name);
                    let look = Look { color: rgb(o.color), material: MATERIAL_PLASTIC, transparency: 1.0, reflectance: 0.0, anchored: true, collide: false };
                    let pi = part(t, parent, "Part", &leaf, cf(pos, rot), Vec3::splat(0.5), &look, None);
                    t.add(Some(pi), "PointLight", "Light", vec![("Color", PV::Color3(rgb(o.color))), ("Brightness", PV::Float((o.energy / 400.0).clamp(0.2, 10.0))), ("Range", PV::Float((o.energy.sqrt() * 0.6).clamp(8.0, 60.0))), ("Shadows", PV::Bool(true))]);
                    continue;
                }
                _ => {}
            }
            let Some(mesh) = &o.mesh else { continue };
            let look = look_of(o);
            let parent = group_of(t, &o.name);
            let plain = !o.modifiers.iter().any(|m| m.enabled) && o.skin.is_none() && o.kind.primitive().is_some_and(|p| p.verts.len() == mesh.verts.len() && p.verts.iter().zip(&mesh.verts).all(|(a, b)| a.distance(*b) < 1e-4));
            let uniform_xy = (s.x - s.y).abs() < 1e-3 * s.x.abs().max(1e-3);
            let mods_off = !o.modifiers.iter().any(|m| m.enabled) && o.skin.is_none();
            if o.kind == Kind::Mesh && mods_off {
                for (corner, cls) in [(false, "WedgePart"), (true, "CornerWedgePart")] {
                    if crate::model_import::is_wedge(mesh, corner) {
                        part(t, parent, cls, &leaf, cf(pos, rot), srb * 2.0, &look, None);
                    }
                }
                if crate::model_import::is_wedge(mesh, false) || crate::model_import::is_wedge(mesh, true) {
                    continue;
                }
            }
            if o.kind == Kind::Cube && plain {
                // Roblox-only part types, picked by name ("SpawnLocation", "Seat", "Truss").
                let l = leaf.to_ascii_lowercase();
                let cls = if l.starts_with("spawn") { Some("SpawnLocation") } else if l.starts_with("vehicleseat") { Some("VehicleSeat") } else if l.starts_with("seat") { Some("Seat") } else if l.starts_with("truss") { Some("TrussPart") } else { None };
                if let Some(cls) = cls {
                    part(t, parent, cls, &leaf, cf(pos, rot), srb * 2.0, &look, None);
                    continue;
                }
            }
            match o.kind {
                Kind::Cube if plain => {
                    part(t, parent, "Part", &leaf, cf(pos, rot), srb * 2.0, &look, Some(1));
                    continue;
                }
                Kind::Plane | Kind::Grid if plain => {
                    part(t, parent, "Part", &leaf, cf(pos, rot), vec3(srb.x * 2.0, 0.05, srb.z * 2.0), &look, Some(1));
                    continue;
                }
                Kind::UvSphere | Kind::IcoSphere if plain => {
                    let d = srb * 2.0;
                    if d.max_element() - d.min_element() > 1e-4 {
                        let pi = part(t, parent, "Part", &leaf, cf(pos, rot), d, &look, Some(1));
                        t.add(Some(pi), "SpecialMesh", "Mesh", vec![("MeshType", PV::Token(3)), ("Scale", PV::V3([1.0; 3]))]);
                    } else {
                        part(t, parent, "Part", &leaf, cf(pos, rot), d, &look, Some(0));
                    }
                    continue;
                }
                Kind::Cylinder if plain && uniform_xy => {
                    // Roblox cylinders run along their X axis.
                    let r = rot * Mat3::from_rotation_z(std::f32::consts::FRAC_PI_2);
                    part(t, parent, "Part", &leaf, cf(pos, r), vec3(srb.y * 2.0, srb.x * 2.0, srb.x * 2.0), &look, Some(2));
                    continue;
                }
                _ => {}
            }
            // Any other shape: two thin wedges per triangle.
            let mut md = crate::mesh::apply_modifiers(mesh, &o.modifiers);
            let tris = |md: &crate::mesh::MeshData| md.faces.iter().map(|f| f.len().saturating_sub(2)).sum::<usize>();
            let cap = if total > SCENE_TRIS { (SCENE_TRIS * tri_count(o) / total.max(1)).clamp(150, MAX_TRIS) } else { MAX_TRIS };
            let before = tris(&md);
            let mut ratio = 0.8;
            while tris(&md) > cap && ratio > 0.05 {
                md = crate::mesh::decimate(&md, ratio);
                ratio *= 0.7;
            }
            if tris(&md) < before {
                shrunk += 1;
            }
            if tris(&md) > cap {
                capped += 1;
            }
            let model = t.add(Some(parent), "Model", &leaf, vec![]);
            let world: Vec<Vec3> = md.verts.iter().map(|v| to_rb(m.transform_point3(*v))).collect();
            let mut n = 0;
            'faces: for f in &md.faces {
                if f.len() == 4 {
                    if let Some((w, size)) = rect_part([world[f[0] as usize], world[f[1] as usize], world[f[2] as usize], world[f[3] as usize]]) {
                        part(t, model, "Part", "Face", w, size, &look, Some(1));
                        n += 2;
                        continue;
                    }
                }
                for k in 1..f.len().saturating_sub(1) {
                    if n >= cap {
                        break 'faces;
                    }
                    n += 1;
                    let (a, b, c) = (world[f[0] as usize], world[f[k] as usize], world[f[k + 1] as usize]);
                    for (w, size) in triangle_wedges(a, b, c) {
                        part(t, model, "WedgePart", "Tri", w, size, &look, None);
                    }
                }
            }
        }
        if shrunk > 0 {
            notes.push(format!("{shrunk} detailed mesh(es) were simplified so the model stays light in Studio. For full detail use Roblox Mesh (OBJ) export."));
        }
        if capped > 0 {
            notes.push(format!("{capped} very dense mesh(es) were cut to {MAX_TRIS} triangles; decimate them first for a cleaner result."));
        }
    }

    /// Things that may go wrong in Roblox Studio, each with what to do about it.
    pub fn roblox_check(&self) -> Vec<String> {
        let mut out = Vec::new();
        let (mut parts, mut dense, mut huge, mut tiny, mut long_names) = (0usize, Vec::new(), Vec::new(), 0usize, 0usize);
        let mut dense_tris = 0usize;
        for (i, o) in self.scene.objects.iter().enumerate() {
            if !o.visible || matches!(o.kind, Kind::Camera | Kind::Empty | Kind::Armature) {
                continue;
            }
            let Some(m) = &o.mesh else { continue };
            let tris = m.tri_count();
            let simple = matches!(o.kind, Kind::Cube | Kind::Plane | Kind::UvSphere | Kind::IcoSphere | Kind::Cylinder) || crate::model_import::is_wedge(m, false) || crate::model_import::is_wedge(m, true);
            if simple {
                parts += 1;
            } else {
                dense_tris += tris;
            }
            if !simple && tris > 2000 {
                dense.push((o.name.clone(), tris));
            }
            if let Some((a, b)) = self.world_bounds(i) {
                let d = b - a;
                if d.max_element() > 2048.0 {
                    huge.push(o.name.clone());
                }
                if d.max_element() < 0.05 {
                    tiny += 1;
                }
            }
            if o.name.rsplit('/').next().unwrap_or("").chars().count() > 100 {
                long_names += 1;
            }
        }
        // The exporter shares SCENE_TRIS triangles (two wedges each) between detailed meshes.
        parts += 2 * dense_tris.min(SCENE_TRIS + 150 * dense.len());
        if parts > 10_000 {
            out.push(format!("About {parts} parts: Studio and phones will lag. Use Join into One Mesh + Roblox Mesh (.obj) for detailed models, or simplify (Decimate)."));
        } else if parts > 3_000 {
            out.push(format!("About {parts} parts: fine for a map, heavy for a model. Detailed shapes export lighter as a Roblox Mesh (.obj)."));
        }
        for (n, t) in dense.iter().take(5) {
            out.push(format!("\"{n}\" has {t} triangles: it becomes many wedges. Export it as a Roblox Mesh (.obj, up to 20k triangles) instead."));
        }
        for n in huge.iter().take(5) {
            out.push(format!("\"{n}\" is over 2048 studs: Roblox parts can't be that big. Scale it down or split it."));
        }
        if tiny > 0 {
            out.push(format!("{tiny} object(s) are smaller than 0.05 studs: they may vanish in Studio."));
        }
        if long_names > 0 {
            out.push(format!("{long_names} name(s) are over 100 characters: Roblox cuts them."));
        }
        let rigs = self.r6_rigs();
        if !rigs.is_empty() {
            out.push(format!("Rigs ready for Roblox: {} (they export with Humanoid, Motor6Ds and animation).", rigs.join(", ")));
        }
        if out.is_empty() || (out.len() == 1 && !rigs.is_empty()) {
            out.insert(0, format!("Looks good for Roblox ({parts} parts). Export with Export to Roblox (.rbxm)."));
        }
        out
    }

    /// Joint `local` transforms of a rig's parts at the current frame: (offset d, rotation) in rig space.
    fn r6_motor_pose(&self, rig: &str) -> Vec<(&'static str, Mat4)> {
        let r15 = self.rig_is_r15(rig);
        crate::r6::parts(r15)
            .iter()
            .filter_map(|&p| {
                let j = self.scene.find(&format!("{rig}/{p}"))?;
                let o = &self.scene.objects[j];
                let [lp, lr, _] = o.local.unwrap_or([o.pos, o.rot, Vec3::ONE]);
                let q_nw = Quat::from_euler(EulerRot::ZYX, lr.z.to_radians(), lr.y.to_radians(), lr.x.to_radians());
                if r15 {
                    // R15 joints have no turn in C0, so the pose is the joint's own turn and shift.
                    let d = to_rb(lp) - Vec3::from_array(crate::r6::pivot15(p));
                    return Some((p, Mat4::from_rotation_translation(conv_q(q_nw), d)));
                }
                let d = to_rb(lp) - Vec3::from_array(crate::r6::pivot(p));
                let dm = Mat4::from_rotation_translation(conv_q(q_nw), d);
                let rc0 = Mat4::from_mat3(Mat3::from_mat4(c0_mat(p)));
                Some((p, rc0.inverse() * dm * rc0))
            })
            .collect()
    }

    /// R6 character Model (Humanoid + Motor6Ds), optionally placed where the rig stands.
    fn r6_model(&mut self, t: &mut Tree, parent: Option<usize>, rig: &str, world: bool) -> usize {
        if self.rig_is_r15(rig) {
            return self.r15_model(t, parent, rig, world);
        }
        let place = if world {
            let o = &self.scene.objects[self.scene.find(rig).unwrap()];
            let (_, q, p) = o.matrix().to_scale_rotation_translation();
            Mat4::from_rotation_translation(conv_q(q), to_rb(p))
        } else {
            Mat4::IDENTITY
        };
        let mut local: std::collections::HashMap<&str, Mat4> = Default::default();
        local.insert("HumanoidRootPart", Mat4::from_translation(vec3(0.0, 3.0, 0.0)));
        for p in crate::r6::PARTS {
            let (pivot, offset, parent) = (crate::r6::pivot(p), crate::r6::offset(p), crate::r6::parent(p));
            let mut v = Vec3::from_array(pivot) + Vec3::from_array(offset);
            if let Some(pp) = parent {
                v += Vec3::from_array(crate::r6::pivot(pp));
            }
            local.insert(p, Mat4::from_translation(v));
        }
        let model = t.add(parent, "Model", rig, vec![]);
        let hidden = Look { color: [0.64, 0.64, 0.65], material: MATERIAL_PLASTIC, transparency: 1.0, reflectance: 0.0, anchored: true, collide: false };
        let mut ids: std::collections::HashMap<&str, usize> = Default::default();
        ids.insert("HumanoidRootPart", part(t, model, "Part", "HumanoidRootPart", cf_m(place * local["HumanoidRootPart"]), vec3(2.0, 2.0, 1.0), &hidden, None));
        for p in crate::r6::PARTS {
            let color = self.scene.find(&format!("{rig}/{p} Mesh")).map(|i| rgb(self.scene.objects[i].color)).unwrap_or([0.6; 3]);
            let look = Look { color, material: MATERIAL_SMOOTH, transparency: 0.0, reflectance: 0.0, anchored: false, collide: p == "Torso" || p == "Head" };
            ids.insert(p, part(t, model, "Part", p, cf_m(place * local[p]), Vec3::from_array(crate::r6::size(p)), &look, None));
        }
        let motor = |t: &mut Tree, on: usize, name: &str, p0: &str, p1: &str, c0: Mat4| {
            let c1 = local[p1].inverse() * local[p0] * c0;
            t.add(Some(on), "Motor6D", name, vec![("C0", cf_m(c0)), ("C1", cf_m(c1)), ("Part0", PV::Ref(Some(ids[p0]))), ("Part1", PV::Ref(Some(ids[p1])))]);
        };
        motor(t, ids["HumanoidRootPart"], "RootJoint", "HumanoidRootPart", "Torso", c0_mat("Torso"));
        for p in crate::r6::PARTS.iter().filter(|p| **p != "Torso") {
            motor(t, ids["Torso"], r6_c0(p).0, "Torso", p, c0_mat(p));
        }
        t.add(Some(ids["Head"]), "SpecialMesh", "Mesh", vec![("MeshType", PV::Token(0)), ("Scale", PV::V3([1.25; 3]))]);
        t.add(Some(ids["Head"]), "Decal", "face", vec![("Texture", PV::Content("rbxasset://textures/face.png".into())), ("Face", PV::Token(5))]);
        let hum = t.add(Some(model), "Humanoid", "Humanoid", vec![("RigType", PV::Token(0))]);
        t.add(Some(hum), "Animator", "Animator", vec![]);
        t.set(model, "PrimaryPart", PV::Ref(Some(ids["HumanoidRootPart"])));
        if self.r6_frames(rig).len() > 0 {
            let saves = t.add(Some(model), "ObjectValue", "AnimSaves", vec![("Value", PV::Ref(None))]);
            let _ = self.r6_keyframes(t, Some(saves), rig);
        }
        model
    }

    /// R15 character Model: 15 parts, Motor6Ds in the child parts (Root, Waist, Neck,
    /// shoulders, elbows, wrists, hips, knees, ankles) and an R15 Humanoid.
    fn r15_model(&mut self, t: &mut Tree, parent: Option<usize>, rig: &str, world: bool) -> usize {
        use crate::r6::{offset15, parent15, pivot15, size15, R15_PARTS};
        let place = if world {
            let o = &self.scene.objects[self.scene.find(rig).unwrap()];
            let (_, q, p) = o.matrix().to_scale_rotation_translation();
            Mat4::from_rotation_translation(conv_q(q), to_rb(p))
        } else {
            Mat4::IDENTITY
        };
        let mut joint: std::collections::HashMap<&str, Vec3> = Default::default();
        let mut center: std::collections::HashMap<&str, Vec3> = Default::default();
        let hrp = vec3(0.0, 2.6, 0.0);
        center.insert("HumanoidRootPart", hrp);
        for p in R15_PARTS {
            let j = Vec3::from_array(pivot15(p)) + parent15(p).map(|pp| joint[pp]).unwrap_or(Vec3::ZERO);
            joint.insert(p, j);
            center.insert(p, j + Vec3::from_array(offset15(p)));
        }
        let model = t.add(parent, "Model", rig, vec![]);
        let hidden = Look { color: [0.64, 0.64, 0.65], material: MATERIAL_PLASTIC, transparency: 1.0, reflectance: 0.0, anchored: true, collide: false };
        let mut ids: std::collections::HashMap<&str, usize> = Default::default();
        ids.insert("HumanoidRootPart", part(t, model, "Part", "HumanoidRootPart", cf_m(place * Mat4::from_translation(hrp)), vec3(2.0, 2.0, 1.0), &hidden, None));
        for p in R15_PARTS {
            let color = self.scene.find(&format!("{rig}/{p} Mesh")).map(|i| rgb(self.scene.objects[i].color)).unwrap_or([0.6; 3]);
            let look = Look { color, material: MATERIAL_SMOOTH, transparency: 0.0, reflectance: 0.0, anchored: false, collide: matches!(p, "UpperTorso" | "LowerTorso" | "Head") };
            ids.insert(p, part(t, model, "Part", p, cf_m(place * Mat4::from_translation(center[p])), Vec3::from_array(size15(p)), &look, None));
        }
        for p in R15_PARTS {
            let p0 = parent15(p).unwrap_or("HumanoidRootPart");
            let c0 = Mat4::from_translation(joint[p] - center[p0]);
            let c1 = Mat4::from_translation(joint[p] - center[p]);
            t.add(Some(ids[p]), "Motor6D", crate::r6::r15_motor(p), vec![("C0", cf_m(c0)), ("C1", cf_m(c1)), ("Part0", PV::Ref(Some(ids[p0]))), ("Part1", PV::Ref(Some(ids[p])))]);
        }
        t.add(Some(ids["Head"]), "SpecialMesh", "Mesh", vec![("MeshType", PV::Token(0)), ("Scale", PV::V3([1.25; 3]))]);
        t.add(Some(ids["Head"]), "Decal", "face", vec![("Texture", PV::Content("rbxasset://textures/face.png".into())), ("Face", PV::Token(5))]);
        let hum = t.add(Some(model), "Humanoid", "Humanoid", vec![("RigType", PV::Token(1)), ("HipHeight", PV::Float(hrp.y - 1.0))]);
        t.add(Some(hum), "Animator", "Animator", vec![]);
        t.set(model, "PrimaryPart", PV::Ref(Some(ids["HumanoidRootPart"])));
        if !self.r6_frames(rig).is_empty() {
            let saves = t.add(Some(model), "ObjectValue", "AnimSaves", vec![("Value", PV::Ref(None))]);
            let _ = self.r6_keyframes(t, Some(saves), rig);
        }
        model
    }

    fn r6_frames(&self, rig: &str) -> Vec<i32> {
        let mut f: Vec<i32> = crate::r6::parts(self.rig_is_r15(rig)).iter().filter_map(|p| self.scene.find(&format!("{rig}/{p}"))).flat_map(|j| self.scene.objects[j].keys.iter().map(|k| k.frame)).collect();
        f.sort();
        f.dedup();
        f
    }

    /// Samples the rig at each keyed frame: (time s, [(part, Motor6D transform, easing)]).
    fn r6_sample(&mut self, rig: &str) -> Result<Vec<(f32, Vec<(&'static str, Mat4, (u32, u32))>)>, String> {
        let frames = self.r6_frames(rig);
        if frames.is_empty() {
            return Err(format!("\"{rig}\" has no keyframes yet: pose it with a frame, or use rig operation preset."));
        }
        let keep = self.frame;
        let mut out = Vec::new();
        for &f in &frames {
            self.frame = f;
            self.frame_f = f as f32;
            self.evaluate_all();
            let pose = self.r6_motor_pose(rig);
            let row = pose
                .into_iter()
                .map(|(p, m)| {
                    let ease = self.scene.find(&format!("{rig}/{p}")).and_then(|j| self.scene.objects[j].keys.iter().find(|k| k.frame == f)).map(|k| ease_tokens(k.interp)).unwrap_or((3, 2));
                    (p, m, ease)
                })
                .collect();
            out.push(((f - frames[0]) as f32 / self.fps, row));
        }
        self.frame = keep;
        self.frame_f = keep as f32;
        self.evaluate_all();
        Ok(out)
    }

    fn r6_keyframes(&mut self, t: &mut Tree, parent: Option<usize>, rig: &str) -> Result<usize, String> {
        let frames = self.r6_sample(rig)?;
        let seq = t.add(parent, "KeyframeSequence", &format!("{rig} Animation"), vec![("Loop", PV::Bool(true)), ("Priority", PV::Token(2))]);
        for (time, poses) in frames {
            let kf = t.add(Some(seq), "Keyframe", "Keyframe", vec![("Time", PV::Float(time))]);
            let pose = |t: &mut Tree, at: usize, name: &str, m: Mat4, (style, dir): (u32, u32)| t.add(Some(at), "Pose", name, vec![("CFrame", cf_m(m)), ("EasingDirection", PV::Token(dir)), ("EasingStyle", PV::Token(style)), ("Weight", PV::Float(1.0))]);
            let root = pose(t, kf, "HumanoidRootPart", Mat4::IDENTITY, (0, 0));
            if self.rig_is_r15(rig) {
                // Poses nest like the parts: HumanoidRootPart > LowerTorso > UpperTorso > ...
                let mut at: std::collections::HashMap<&str, usize> = Default::default();
                for p in crate::r6::R15_PARTS {
                    let (m, e) = poses.iter().find(|q| q.0 == p).map(|q| (q.1, q.2)).unwrap_or((Mat4::IDENTITY, (3, 2)));
                    let under = crate::r6::parent15(p).map(|pp| at[pp]).unwrap_or(root);
                    at.insert(p, pose(t, under, p, m, e));
                }
                continue;
            }
            let torso = poses.iter().find(|p| p.0 == "Torso").map(|p| (p.1, p.2)).unwrap_or((Mat4::IDENTITY, (3, 2)));
            let ti = pose(t, root, "Torso", torso.0, torso.1);
            for (p, m, e) in poses.iter().filter(|p| p.0 != "Torso") {
                pose(t, ti, p, *m, *e);
            }
        }
        Ok(seq)
    }

    fn r6_lua(&mut self, rig: &str) -> Result<String, String> {
        let frames = self.r6_sample(rig)?;
        let r15 = self.rig_is_r15(rig);
        let cfl = |m: Mat4| {
            let PV::CF(p, r) = cf_m(m) else { unreachable!() };
            let v: Vec<String> = p.iter().chain(r.iter()).map(|x| num(*x)).collect();
            format!("CFrame.new({})", v.join(", "))
        };
        let styles = ["Linear", "Constant", "Elastic", "Cubic", "Bounce"];
        let dirs = ["In", "Out", "InOut"];
        let mut l = vec![
            "-- Made in NexusWorks. Paste into the Roblox Studio command bar and press Enter.".to_string(),
            "local seq = Instance.new(\"KeyframeSequence\")".into(),
            format!("seq.Name = {:?}", format!("{rig} Animation")),
            "seq.Loop = true".into(),
            "seq.Priority = Enum.AnimationPriority.Action".into(),
            "local function pose(parent, name, cf, style, dir) local p = Instance.new(\"Pose\") p.Name = name p.CFrame = cf p.EasingStyle = style p.EasingDirection = dir p.Weight = 1 p.Parent = parent return p end".into(),
        ];
        for (time, poses) in frames {
            l.push(format!("do local k = Instance.new(\"Keyframe\") k.Time = {} k.Parent = seq", num(time)));
            l.push("  local root = pose(k, \"HumanoidRootPart\", CFrame.new(), Enum.PoseEasingStyle.Linear, Enum.PoseEasingDirection.In)".into());
            if r15 {
                for p in crate::r6::R15_PARTS {
                    let (m, (st, d)) = poses.iter().find(|q| q.0 == p).map(|q| (q.1, q.2)).unwrap_or((Mat4::IDENTITY, (3, 2)));
                    let under = crate::r6::parent15(p).unwrap_or("root");
                    l.push(format!("  local {p} = pose({under}, {:?}, {}, Enum.PoseEasingStyle.{}, Enum.PoseEasingDirection.{})", p, cfl(m), styles[st as usize], dirs[d as usize]));
                }
                l.push("end".into());
                continue;
            }
            for (p, m, (s, d)) in &poses {
                let at = if *p == "Torso" { "root" } else { "torso" };
                let lhs = if *p == "Torso" { "  local torso = " } else { "  " };
                if *p == "Torso" {
                    l.push(format!("{lhs}pose({at}, {:?}, {}, Enum.PoseEasingStyle.{}, Enum.PoseEasingDirection.{})", p, cfl(*m), styles[*s as usize], dirs[*d as usize]));
                }
            }
            for (p, m, (s, d)) in poses.iter().filter(|p| p.0 != "Torso") {
                l.push(format!("  pose(torso, {:?}, {}, Enum.PoseEasingStyle.{}, Enum.PoseEasingDirection.{})", p, cfl(*m), styles[*s as usize], dirs[*d as usize]));
            }
            l.push("end".into());
        }
        l.push("seq.Parent = game:GetService(\"ServerStorage\")".into());
        l.push("print(\"NexusWorks: KeyframeSequence '\" .. seq.Name .. \"' added to ServerStorage.\")".into());
        Ok(l.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wedges_cover_a_triangle() {
        let w = triangle_wedges(vec3(0.0, 0.0, 0.0), vec3(2.0, 0.0, 0.0), vec3(0.0, 0.0, 2.0));
        assert_eq!(w.len(), 2);
        for (_, s) in w {
            assert!(s.y > 0.0 && s.z > 0.0);
        }
    }

    #[test]
    fn binary_and_xml_files_are_well_formed() {
        let mut t = Tree::default();
        let m = t.add(None, "Model", "M", vec![]);
        let look = Look { color: [1.0, 0.0, 0.0], material: MATERIAL_PLASTIC, transparency: 0.0, reflectance: 0.0, anchored: true, collide: true };
        let a = part(&mut t, m, "Part", "A", cf(Vec3::ZERO, Mat3::IDENTITY), Vec3::ONE, &look, Some(1));
        let b = part(&mut t, m, "WedgePart", "B", cf(Vec3::ONE, Mat3::IDENTITY), Vec3::ONE, &look, None);
        t.add(Some(a), "Motor6D", "J", vec![("Part0", PV::Ref(Some(a))), ("Part1", PV::Ref(Some(b)))]);
        let bin = t.to_rbxm();
        assert!(bin.starts_with(b"<roblox!"));
        assert!(bin.ends_with(b"</roblox>"));
        let xml = t.to_rbxmx();
        assert!(xml.contains("<Item class=\"WedgePart\""));
        assert_eq!(xml.matches("<Item ").count(), xml.matches("</Item>").count());
    }
}
