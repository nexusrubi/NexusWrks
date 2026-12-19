//! Importing models: Roblox .rbxm (binary) and .rbxmx (XML) files, glTF .glb / .gltf and
//! .obj files. Exporting .glb. Roblox parts become blocks, balls, cylinders and wedges
//! named after the Models they sit in ("House/Door/Frame"), so they stay grouped.

use crate::app::App;
use crate::mesh::MeshData;
use crate::scene::{Kind, Object, PaintTexture};
use macroquad::prelude::*;
use std::collections::HashMap;
use std::sync::Arc;

pub const MODEL_EXTS: [&str; 5] = ["rbxm", "rbxmx", "glb", "gltf", "obj"];

/// Model files in the documents and export folders, newest first.
pub fn list_models() -> Vec<String> {
    let mut v: Vec<(std::time::SystemTime, String)> = Vec::new();
    let mut dirs = vec![crate::files::docs_dir()];
    let e = crate::files::export_dir();
    if e != dirs[0] {
        dirs.push(e);
    }
    if cfg!(target_os = "android") {
        dirs.push("/storage/emulated/0/Download".into());
    }
    for d in dirs {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
            if MODEL_EXTS.contains(&ext.as_str()) {
                v.push((e.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH), e.path().display().to_string()));
            }
        }
    }
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v.dedup_by(|a, b| a.1 == b.1);
    v.into_iter().map(|x| x.1).take(80).collect()
}

// ------------------------------------------------------------------ Roblox instances

#[derive(Clone, Debug)]
enum Val {
    Str(String),
    F(f32),
    V3([f32; 3]),
    Cf([f32; 3], [f32; 9]),
    C3([f32; 3]),
    Tok(u32),
    Bool(bool),
}

#[derive(Default, Debug)]
struct Inst {
    class: String,
    props: HashMap<String, Val>,
    parent: Option<usize>,
}

impl Inst {
    fn get(&self, names: &[&str]) -> Option<&Val> {
        names.iter().find_map(|n| self.props.get(*n))
    }
    fn name(&self) -> String {
        match self.props.get("Name") {
            Some(Val::Str(s)) if !s.is_empty() => s.clone(),
            _ => self.class.clone(),
        }
    }
}

struct Rd<'a> {
    b: &'a [u8],
    o: usize,
}

impl<'a> Rd<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        if self.o + n > self.b.len() {
            return Err("the file ends too early (is it a whole .rbxm?)".into());
        }
        let s = &self.b[self.o..self.o + n];
        self.o += n;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn string(&mut self) -> Result<String, String> {
        let n = self.u32()? as usize;
        Ok(String::from_utf8_lossy(self.take(n)?).into_owned())
    }
    /// `n` big-endian 4-byte values stored byte plane by byte plane.
    fn words(&mut self, n: usize) -> Result<Vec<u32>, String> {
        let b = self.take(n * 4)?;
        Ok((0..n).map(|i| u32::from_be_bytes([b[i], b[n + i], b[2 * n + i], b[3 * n + i]])).collect())
    }
    fn floats(&mut self, n: usize) -> Result<Vec<f32>, String> {
        Ok(self.words(n)?.into_iter().map(|u| f32::from_bits((u >> 1) | (u << 31))).collect())
    }
    fn refs(&mut self, n: usize) -> Result<Vec<i32>, String> {
        let mut acc = 0i32;
        Ok(self
            .words(n)?
            .into_iter()
            .map(|u| {
                acc = acc.wrapping_add(((u >> 1) as i32) ^ -((u & 1) as i32));
                acc
            })
            .collect())
    }
}

/// Rotation rows for Roblox's 24 axis-aligned "basic" CFrame ids.
fn basic_rotation(id: u8) -> [f32; 9] {
    let n = |i: u8| -> [f32; 3] {
        match i {
            0 => [1.0, 0.0, 0.0],
            1 => [0.0, 1.0, 0.0],
            2 => [0.0, 0.0, 1.0],
            3 => [-1.0, 0.0, 0.0],
            4 => [0.0, -1.0, 0.0],
            _ => [0.0, 0.0, -1.0],
        }
    };
    let k = id.saturating_sub(1);
    let r0 = Vec3::from_array(n(k / 6));
    let r1 = Vec3::from_array(n(k % 6));
    let r2 = r0.cross(r1);
    [r0.x, r0.y, r0.z, r1.x, r1.y, r1.z, r2.x, r2.y, r2.z]
}

fn decompress(comp: &[u8], size: usize) -> Result<Vec<u8>, String> {
    if comp.starts_with(&[0x28, 0xB5, 0x2F, 0xFD]) {
        use std::io::Read;
        let mut src = comp;
        let mut d = ruzstd::streaming_decoder::StreamingDecoder::new(&mut src).map_err(|e| format!("zstd: {e}"))?;
        let mut out = Vec::with_capacity(size);
        d.read_to_end(&mut out).map_err(|e| format!("zstd: {e}"))?;
        Ok(out)
    } else {
        lz4_flex::block::decompress(comp, size).map_err(|e| format!("lz4: {e}"))
    }
}

fn parse_rbxm(bytes: &[u8]) -> Result<Vec<Inst>, String> {
    if !bytes.starts_with(b"<roblox!") {
        return Err("not a binary Roblox file".into());
    }
    let mut r = Rd { b: bytes, o: 14 };
    let _version = r.take(2)?;
    let _classes = r.u32()?;
    let count = r.u32()? as usize;
    r.take(8)?;
    if count > 2_000_000 {
        return Err("too many instances".into());
    }
    let mut insts: Vec<Inst> = (0..count).map(|_| Inst::default()).collect();
    let mut class_refs: HashMap<u32, Vec<i32>> = HashMap::new();
    loop {
        if r.o + 16 > bytes.len() {
            break;
        }
        let tag: [u8; 4] = r.take(4)?.try_into().unwrap();
        let comp = r.u32()? as usize;
        let size = r.u32()? as usize;
        r.take(4)?;
        let data = if comp == 0 { r.take(size)?.to_vec() } else { decompress(r.take(comp)?, size)? };
        let mut c = Rd { b: &data, o: 0 };
        match &tag {
            b"INST" => {
                let id = c.u32()?;
                let class = c.string()?;
                let _service = c.u8()?;
                let n = c.u32()? as usize;
                let refs = c.refs(n)?;
                for &rf in &refs {
                    if let Some(i) = insts.get_mut(rf as usize) {
                        i.class = class.clone();
                    }
                }
                class_refs.insert(id, refs);
            }
            b"PROP" => {
                let id = c.u32()?;
                let name = c.string()?;
                let ty = c.u8()?;
                let Some(refs) = class_refs.get(&id) else { continue };
                let n = refs.len();
                let vals: Option<Vec<Val>> = (|| -> Result<Option<Vec<Val>>, String> {
                    Ok(Some(match ty {
                        0x01 => (0..n).map(|_| c.string().map(Val::Str)).collect::<Result<_, _>>()?,
                        0x02 => (0..n).map(|_| c.u8().map(|b| Val::Bool(b != 0))).collect::<Result<_, _>>()?,
                        0x04 => c.floats(n)?.into_iter().map(Val::F).collect(),
                        0x0C => {
                            let (x, y, z) = (c.floats(n)?, c.floats(n)?, c.floats(n)?);
                            (0..n).map(|i| Val::C3([x[i], y[i], z[i]])).collect()
                        }
                        0x0E => {
                            let (x, y, z) = (c.floats(n)?, c.floats(n)?, c.floats(n)?);
                            (0..n).map(|i| Val::V3([x[i], y[i], z[i]])).collect()
                        }
                        0x10 => {
                            let mut rots = Vec::with_capacity(n);
                            for _ in 0..n {
                                let idb = c.u8()?;
                                if idb == 0 {
                                    let mut m = [0.0f32; 9];
                                    for v in &mut m {
                                        *v = f32::from_le_bytes(c.take(4)?.try_into().unwrap());
                                    }
                                    rots.push(m);
                                } else {
                                    rots.push(basic_rotation(idb));
                                }
                            }
                            let (x, y, z) = (c.floats(n)?, c.floats(n)?, c.floats(n)?);
                            (0..n).map(|i| Val::Cf([x[i], y[i], z[i]], rots[i])).collect()
                        }
                        0x12 => c.words(n)?.into_iter().map(Val::Tok).collect(),
                        0x1A => {
                            let rgb = c.take(n * 3)?;
                            (0..n).map(|i| Val::C3([rgb[i] as f32 / 255.0, rgb[n + i] as f32 / 255.0, rgb[2 * n + i] as f32 / 255.0])).collect()
                        }
                        _ => return Ok(None),
                    }))
                })()
                .unwrap_or(None);
                if let Some(vals) = vals {
                    for (rf, v) in refs.iter().zip(vals) {
                        if let Some(i) = insts.get_mut(*rf as usize) {
                            i.props.insert(name.clone(), v);
                        }
                    }
                }
            }
            b"PRNT" => {
                let _v = c.u8()?;
                let n = c.u32()? as usize;
                let kids = c.refs(n)?;
                let pars = c.refs(n)?;
                for (k, p) in kids.into_iter().zip(pars) {
                    if let Some(i) = insts.get_mut(k as usize) {
                        i.parent = (p >= 0 && (p as usize) < count).then_some(p as usize);
                    }
                }
            }
            b"END\0" => break,
            _ => {}
        }
    }
    Ok(insts)
}

// ------------------------------------------------------------------ .rbxmx (XML)

fn xml_unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

fn attr(tag: &str, key: &str) -> Option<String> {
    let k = format!("{key}=\"");
    let i = tag.find(&k)? + k.len();
    let j = tag[i..].find('"')? + i;
    Some(xml_unescape(&tag[i..j]))
}

fn parse_rbxmx(text: &str) -> Result<Vec<Inst>, String> {
    if !text.contains("<roblox") {
        return Err("not a Roblox XML file".into());
    }
    let mut insts: Vec<Inst> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    // The property being read: (type tag, name, child values).
    let mut prop: Option<(String, String, HashMap<String, String>, String)> = None;
    let mut child: Option<String> = None;
    let mut i = 0;
    let b = text.as_bytes();
    while i < b.len() {
        if b[i] != b'<' {
            let j = text[i..].find('<').map(|j| j + i).unwrap_or(b.len());
            let t = xml_unescape(&text[i..j]);
            if let Some((_, _, kids, own)) = prop.as_mut() {
                match &child {
                    Some(c) => kids.entry(c.clone()).or_default().push_str(&t),
                    None => own.push_str(&t),
                }
            }
            i = j;
            continue;
        }
        if text[i..].starts_with("<![CDATA[") {
            let j = text[i..].find("]]>").map(|j| j + i + 3).unwrap_or(b.len());
            if let Some((_, _, _, own)) = prop.as_mut() {
                own.push_str(&text[i + 9..j.saturating_sub(3).max(i + 9)]);
            }
            i = j;
            continue;
        }
        if text[i..].starts_with("<!--") {
            i = text[i..].find("-->").map(|j| j + i + 3).unwrap_or(b.len());
            continue;
        }
        let j = text[i..].find('>').map(|j| j + i).ok_or("broken XML")?;
        let tag = &text[i + 1..j];
        i = j + 1;
        if tag.starts_with('?') || tag.starts_with('!') {
            continue;
        }
        let closing = tag.starts_with('/');
        let selfclose = tag.ends_with('/');
        let name = tag.trim_start_matches('/').split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or("");
        if closing {
            match name {
                "Item" => {
                    stack.pop();
                }
                _ if child.as_deref() == Some(name) => child = None,
                _ if prop.as_ref().is_some_and(|p| p.0 == name) => {
                    let (ty, pname, kids, own) = prop.take().unwrap();
                    if let Some(&cur) = stack.last() {
                        if let Some(v) = xml_value(&ty, &kids, own.trim()) {
                            insts[cur].props.insert(pname, v);
                        }
                    }
                }
                _ => {}
            }
            continue;
        }
        match name {
            "Item" => {
                insts.push(Inst { class: attr(tag, "class").unwrap_or_default(), props: HashMap::new(), parent: stack.last().copied() });
                if !selfclose {
                    stack.push(insts.len() - 1);
                }
            }
            "roblox" | "Properties" | "External" | "Meta" | "SharedStrings" | "SharedString" => {}
            _ => {
                if prop.is_none() {
                    if !selfclose {
                        prop = Some((name.to_string(), attr(tag, "name").unwrap_or_default(), HashMap::new(), String::new()));
                    }
                } else if !selfclose {
                    child = Some(name.to_string());
                }
            }
        }
    }
    Ok(insts)
}

fn xml_value(ty: &str, k: &HashMap<String, String>, own: &str) -> Option<Val> {
    let f = |n: &str| k.get(n).and_then(|s| s.trim().parse::<f32>().ok()).unwrap_or(0.0);
    Some(match ty {
        "string" => Val::Str(own.to_string()),
        "bool" => Val::Bool(own == "true"),
        "float" | "double" => Val::F(own.parse().ok()?),
        "token" | "int" => Val::Tok(own.parse().ok()?),
        "Vector3" => Val::V3([f("X"), f("Y"), f("Z")]),
        "CoordinateFrame" | "CFrame" => Val::Cf([f("X"), f("Y"), f("Z")], [f("R00"), f("R01"), f("R02"), f("R10"), f("R11"), f("R12"), f("R20"), f("R21"), f("R22")]),
        "Color3" if k.contains_key("R") => Val::C3([f("R"), f("G"), f("B")]),
        "Color3" | "Color3uint8" => {
            let u: u32 = own.parse().ok()?;
            Val::C3([((u >> 16) & 255) as f32 / 255.0, ((u >> 8) & 255) as f32 / 255.0, (u & 255) as f32 / 255.0])
        }
        _ => return None,
    })
}

// ------------------------------------------------------------------ Roblox -> scene

/// Roblox (Y up, studs) to NexusWorks (Z up).
fn rb_to_nw(v: Vec3) -> Vec3 {
    vec3(v.x, -v.z, v.y)
}

const PART_CLASSES: [&str; 10] = ["Part", "WedgePart", "CornerWedgePart", "TrussPart", "SpawnLocation", "Seat", "VehicleSeat", "MeshPart", "UnionOperation", "SkateboardPlatform"];

/// A wedge in Roblox's unit box: full bottom and back (+Z), sloping down to the front.
fn wedge_mesh(corner: bool) -> MeshData {
    let p = |x: f32, y: f32, z: f32| vec3(x, y, z) * 0.5;
    if corner {
        let verts = vec![p(-1.0, -1.0, -1.0), p(1.0, -1.0, -1.0), p(1.0, -1.0, 1.0), p(-1.0, -1.0, 1.0), p(1.0, 1.0, -1.0)];
        let faces = vec![vec![0, 1, 2, 3], vec![1, 0, 4], vec![2, 1, 4], vec![3, 2, 4], vec![0, 3, 4]];
        MeshData { verts, faces, edges: vec![] }
    } else {
        let verts = vec![p(-1.0, -1.0, -1.0), p(1.0, -1.0, -1.0), p(1.0, -1.0, 1.0), p(-1.0, -1.0, 1.0), p(-1.0, 1.0, 1.0), p(1.0, 1.0, 1.0)];
        let faces = vec![vec![0, 1, 2, 3], vec![3, 2, 5, 4], vec![0, 3, 4], vec![1, 5, 2], vec![0, 4, 5, 1]];
        MeshData { verts, faces, edges: vec![] }
    }
}

/// Turns Roblox axes into NexusWorks axes: (x, y, z) -> (x, -z, y).
fn rb_basis() -> Mat3 {
    Mat3::from_cols(vec3(1.0, 0.0, 0.0), vec3(0.0, 0.0, 1.0), vec3(0.0, -1.0, 0.0))
}

/// A Roblox wedge (or corner wedge) as a NexusWorks mesh spanning -1..1 like the cube, so
/// object scale = half its size, and it exports back as a real WedgePart.
pub fn wedge_nw(corner: bool) -> MeshData {
    let mut w = wedge_mesh(corner);
    for v in &mut w.verts {
        *v = rb_basis() * (*v * 2.0);
    }
    fix_winding(&mut w);
    w
}

/// True when the mesh is exactly `wedge_nw(corner)`.
pub fn is_wedge(m: &MeshData, corner: bool) -> bool {
    let w = wedge_nw(corner);
    m.verts.len() == w.verts.len() && m.faces.len() == w.faces.len() && m.verts.iter().zip(&w.verts).all(|(a, b)| a.distance(*b) < 1e-4)
}

/// Joins corners that sit at the same spot (glTF repeats them per face), keeping faces as they are.
fn weld(m: &mut MeshData) {
    let mut map: HashMap<[i32; 3], u32> = HashMap::new();
    let mut verts = Vec::new();
    let remap: Vec<u32> = m
        .verts
        .iter()
        .map(|v| {
            let k = [(v.x * 1e4).round() as i32, (v.y * 1e4).round() as i32, (v.z * 1e4).round() as i32];
            *map.entry(k).or_insert_with(|| {
                verts.push(*v);
                verts.len() as u32 - 1
            })
        })
        .collect();
    m.verts = verts;
    for f in &mut m.faces {
        for i in f.iter_mut() {
            *i = remap[*i as usize];
        }
    }
}

fn fix_winding(m: &mut MeshData) {
    // Faces point away from the centre (the shapes above are convex).
    let c = m.verts.iter().copied().sum::<Vec3>() / m.verts.len().max(1) as f32;
    for i in 0..m.faces.len() {
        let n = m.face_normal(&m.faces[i]);
        if n.dot(m.face_center(&m.faces[i]) - c) < 0.0 {
            m.faces[i].reverse();
        }
    }
    m.edges = m.all_edges();
}

impl App {
    fn add_roblox(&mut self, insts: &[Inst], file: &str) -> Result<Vec<usize>, String> {
        // A Model / Folder path for each instance, so parts stay grouped by name.
        let path = |mut i: Option<usize>| -> String {
            let mut segs = Vec::new();
            let mut guard = 0;
            while let Some(k) = i {
                guard += 1;
                if guard > 64 {
                    break;
                }
                let it = &insts[k];
                if matches!(it.class.as_str(), "Model" | "Folder" | "Tool" | "Accessory" | "Workspace") && it.class != "Workspace" {
                    segs.push(it.name().replace('/', "-"));
                }
                i = it.parent;
            }
            segs.reverse();
            segs.join("/")
        };
        let m = rb_basis();
        let mi = m.transpose();
        let mut out = Vec::new();
        let mut skipped_meshes = 0;
        let mut merged: HashMap<String, (MeshData, Color)> = HashMap::new();
        let budget = if self.mobile { 6000 } else { 30000 };
        let base_name = std::path::Path::new(file).file_stem().and_then(|s| s.to_str()).unwrap_or("Import").to_string();
        for it in insts {
            if !PART_CLASSES.contains(&it.class.as_str()) {
                continue;
            }
            if out.len() >= budget {
                self.toast(format!("Only the first {budget} parts came in, to keep the app smooth"));
                break;
            }
            let (pos, rows) = match it.get(&["CFrame", "CoordinateFrame"]) {
                Some(Val::Cf(p, r)) => (Vec3::from_array(*p), *r),
                _ => (Vec3::ZERO, [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]),
            };
            let size = match it.get(&["size", "Size"]) {
                Some(Val::V3(v)) => Vec3::from_array(*v).abs().max(Vec3::splat(0.01)),
                _ => vec3(4.0, 1.0, 2.0),
            };
            let color = match it.get(&["Color3uint8", "Color"]) {
                Some(Val::C3(c)) => Color::new(c[0], c[1], c[2], 1.0),
                _ => Color::from_rgba(163, 162, 165, 255),
            };
            let transparency = match it.get(&["Transparency"]) {
                Some(Val::F(t)) => *t,
                _ => 0.0,
            };
            let shape = match it.get(&["shape", "Shape"]) {
                Some(Val::Tok(t)) => *t,
                _ => 1,
            };
            let rot_rb = Mat3::from_cols(vec3(rows[0], rows[3], rows[6]), vec3(rows[1], rows[4], rows[7]), vec3(rows[2], rows[5], rows[8]));
            let rot_nw = m * rot_rb * mi;
            let g = path(it.parent);
            let full = if g.is_empty() { format!("{base_name}/{}", it.name()) } else { format!("{g}/{}", it.name()) };
            let mut o;
            let half = size / 2.0;
            match (it.class.as_str(), shape) {
                ("WedgePart", _) | ("CornerWedgePart", _) => {
                    o = Object::new(self.scene.unique_name(&full), Kind::Mesh);
                    o.mesh = Some(wedge_nw(it.class == "CornerWedgePart"));
                }
                ("Part", 0) => {
                    o = Object::new(self.scene.unique_name(&full), Kind::UvSphere);
                    o.smooth = true;
                }
                ("Part", 2) => {
                    // Roblox cylinders run along X; ours along Z.
                    o = Object::new(self.scene.unique_name(&full), Kind::Cylinder);
                    o.smooth = true;
                    let r = Mat3::from_rotation_y(std::f32::consts::FRAC_PI_2);
                    let q = Quat::from_mat3(&(rot_nw * r));
                    o.rot = crate::scene::euler_deg(q);
                    o.scale = vec3(size.y / 2.0, size.z / 2.0, size.x / 2.0);
                    o.pos = rb_to_nw(pos);
                    o.color = color;
                    o.visible = transparency < 0.99;
                    self.scene.objects.push(o);
                    out.push(self.scene.objects.len() - 1);
                    continue;
                }
                (c, _) => {
                    if matches!(c, "MeshPart" | "UnionOperation") {
                        skipped_meshes += 1;
                    }
                    o = Object::new(self.scene.unique_name(&full), Kind::Cube);
                }
            }
            o.scale = vec3(half.x, half.z, half.y);
            o.rot = crate::scene::euler_deg(Quat::from_mat3(&rot_nw));
            o.pos = rb_to_nw(pos);
            o.color = color;
            o.visible = transparency < 0.99;
            if o.kind != Kind::Mesh {
                o.mesh = o.kind.primitive();
            }
            // NexusWorks exports detailed meshes as many thin "Tri" wedges and "Face" parts in
            // one Model: join those back into one mesh.
            let leaf = it.name();
            if (leaf == "Tri" && o.kind == Kind::Mesh) || (leaf == "Face" && o.kind == Kind::Cube) {
                let mut piece = if leaf == "Tri" {
                    let w = wedge_nw(false);
                    let keep: Vec<Vec<u32>> = w.faces.iter().filter(|f| f.iter().all(|&i| w.verts[i as usize].x.abs() > 0.99)).cloned().collect();
                    MeshData { verts: w.verts, faces: keep, edges: vec![] }
                } else {
                    let mut p = crate::mesh::plane();
                    let back: Vec<Vec<u32>> = p.faces.iter().map(|f| f.iter().rev().copied().collect()).collect();
                    p.faces.extend(back);
                    p
                };
                let mtx = o.matrix();
                for v in &mut piece.verts {
                    *v = mtx.transform_point3(*v);
                }
                let e = merged.entry(g.clone()).or_insert_with(|| (MeshData { verts: vec![], faces: vec![], edges: vec![] }, color));
                e.0.append(&piece);
                continue;
            }
            o.touch();
            self.scene.objects.push(o);
            out.push(self.scene.objects.len() - 1);
        }
        for (g, (mut md, color)) in merged {
            weld(&mut md);
            md.cleanup();
            md.edges = md.all_edges();
            let name = if g.is_empty() { base_name.clone() } else { g };
            let mut o = Object::new(self.scene.unique_name(&name), Kind::Mesh);
            o.mesh = Some(md);
            o.color = color;
            o.touch();
            self.scene.objects.push(o);
            out.push(self.scene.objects.len() - 1);
        }
        if out.is_empty() {
            return Err("no parts in that file (scripts, sounds and GUIs aren't imported)".into());
        }
        if skipped_meshes > 0 {
            self.toast(format!("{skipped_meshes} MeshPart/Union shapes came in as blocks (their meshes live on Roblox's servers)"));
        }
        Ok(out)
    }

    // ------------------------------------------------------------------ glTF

    fn add_gltf(&mut self, bytes: &[u8], file: &str) -> Result<Vec<usize>, String> {
        let g = gltf::Gltf::from_slice(bytes).map_err(|e| format!("not a glTF file NexusWorks can read: {e}"))?;
        let blob = g.blob.clone();
        let doc = &g.document;
        let mut buffers: Vec<Vec<u8>> = Vec::new();
        for b in doc.buffers() {
            match b.source() {
                gltf::buffer::Source::Bin => buffers.push(blob.clone().unwrap_or_default()),
                gltf::buffer::Source::Uri(u) => {
                    if let Some(rest) = u.strip_prefix("data:") {
                        let b64 = rest.split_once(',').map(|x| x.1).unwrap_or("");
                        buffers.push(crate::mcp::unbase64(b64).unwrap_or_default());
                    } else {
                        let dir = std::path::Path::new(file).parent().map(|p| p.to_path_buf()).unwrap_or_else(crate::files::docs_dir);
                        buffers.push(std::fs::read(dir.join(u)).map_err(|_| format!("the .gltf needs {u} next to it (or use .glb)"))?);
                    }
                }
            }
        }
        let image_bytes = |img: gltf::Image| -> Option<Vec<u8>> {
            match img.source() {
                gltf::image::Source::View { view, .. } => {
                    let b = buffers.get(view.buffer().index())?;
                    b.get(view.offset()..view.offset() + view.length()).map(|s| s.to_vec())
                }
                gltf::image::Source::Uri { uri, .. } => uri.strip_prefix("data:").and_then(|r| crate::mcp::unbase64(r.split_once(',')?.1)),
            }
        };
        let base_name = std::path::Path::new(file).file_stem().and_then(|s| s.to_str()).unwrap_or("Model").to_string();
        let scene = doc.default_scene().or_else(|| doc.scenes().next()).ok_or("the file has no scene")?;
        let mut out = Vec::new();
        let mut total_tris = 0usize;
        let mut stack: Vec<(gltf::Node, Mat4)> = scene.nodes().map(|n| (n, Mat4::IDENTITY)).collect();
        // glTF is Y up: turn it so up is Z.
        let fix = Mat4::from_cols(vec4(1.0, 0.0, 0.0, 0.0), vec4(0.0, 0.0, 1.0, 0.0), vec4(0.0, -1.0, 0.0, 0.0), vec4(0.0, 0.0, 0.0, 1.0));
        while let Some((node, parent)) = stack.pop() {
            let world = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
            for c in node.children() {
                stack.push((c, world));
            }
            let Some(mesh) = node.mesh() else { continue };
            let mut md = MeshData { verts: vec![], faces: vec![], edges: vec![] };
            let mut uvs: Vec<[f32; 2]> = Vec::new();
            let mut face_cols: Vec<[u8; 4]> = Vec::new();
            let mut tex: Option<Vec<u8>> = None;
            let mut has_uv = true;
            for prim in mesh.primitives() {
                if prim.mode() != gltf::mesh::Mode::Triangles {
                    continue;
                }
                let reader = prim.reader(|b| buffers.get(b.index()).map(|v| v.as_slice()));
                let Some(pos) = reader.read_positions() else { continue };
                let base = md.verts.len() as u32;
                md.verts.extend(pos.map(|p| (fix * world).transform_point3(Vec3::from_array(p))));
                let n = md.verts.len() as u32 - base;
                let idx: Vec<u32> = match reader.read_indices() {
                    Some(i) => i.into_u32().collect(),
                    None => (0..n).collect(),
                };
                let tc: Option<Vec<[f32; 2]>> = reader.read_tex_coords(0).map(|t| t.into_f32().collect());
                let mat = prim.material();
                let pbr = mat.pbr_metallic_roughness();
                let f = pbr.base_color_factor();
                let col = [(f[0].powf(1.0 / 2.2) * 255.0) as u8, (f[1].powf(1.0 / 2.2) * 255.0) as u8, (f[2].powf(1.0 / 2.2) * 255.0) as u8, 255];
                if tex.is_none() {
                    if let Some(t) = pbr.base_color_texture() {
                        tex = image_bytes(t.texture().source());
                    }
                }
                if tc.is_none() {
                    has_uv = false;
                }
                for t in idx.chunks_exact(3) {
                    if t.iter().any(|&k| k >= n) {
                        continue;
                    }
                    md.faces.push(vec![base + t[0], base + t[1], base + t[2]]);
                    face_cols.push(col);
                    for &k in t {
                        uvs.push(tc.as_ref().and_then(|v| v.get(k as usize)).copied().unwrap_or([0.0, 0.0]));
                    }
                }
            }
            if md.faces.is_empty() {
                continue;
            }
            total_tris += md.faces.len();
            weld(&mut md);
            if total_tris > 400_000 {
                return Err("that model is too detailed (over 400k triangles)".into());
            }
            md.cleanup();
            let mut obj = Object::new(self.scene.unique_name(&format!("{base_name}/{}", node.name().or(mesh.name()).unwrap_or("Mesh"))), Kind::Mesh);
            let limit = if self.mobile { 60_000 } else { 200_000 };
            let picture = tex.as_deref().and_then(|b| crate::image_import::decode(b).ok());
            if md.faces.len() > limit {
                let r = limit as f32 / md.faces.len() as f32;
                md = crate::mesh::decimate(&md, r);
                uvs.clear();
            }
            let same_count = uvs.len() == md.faces.iter().map(|f| f.len()).sum::<usize>();
            if let (Some(pic), true, true) = (picture, has_uv, same_count) {
                obj.texture = Some(PaintTexture { size: pic.size, uv: uvs, sig: crate::mesh::topo_sig(&md), pixels: Arc::new(pic.square) });
                obj.color = WHITE;
            } else if face_cols.len() == md.faces.len() && face_cols.iter().any(|c| *c != face_cols[0]) {
                obj.texture = Some(crate::meshgen::bake_colors(&md, &face_cols));
                obj.color = WHITE;
            } else if let Some(c) = face_cols.first() {
                obj.color = Color::from_rgba(c[0], c[1], c[2], 255);
            }
            md.edges = md.all_edges();
            obj.mesh = Some(md);
            obj.touch();
            obj.tex_rev = crate::scene::next_id();
            self.scene.objects.push(obj);
            out.push(self.scene.objects.len() - 1);
        }
        if out.is_empty() {
            return Err("no triangle meshes in that file".into());
        }
        Ok(out)
    }

    fn add_obj(&mut self, text: &str, file: &str) -> Result<Vec<usize>, String> {
        let mut md = MeshData { verts: vec![], faces: vec![], edges: vec![] };
        for l in text.lines() {
            let mut it = l.split_whitespace();
            match it.next() {
                Some("v") => {
                    let v: Vec<f32> = it.take(3).filter_map(|x| x.parse().ok()).collect();
                    if v.len() == 3 {
                        // OBJ is usually Y up.
                        md.verts.push(vec3(v[0], -v[2], v[1]));
                    }
                }
                Some("f") => {
                    let n = md.verts.len() as i64;
                    let f: Vec<u32> = it
                        .filter_map(|x| x.split('/').next()?.parse::<i64>().ok())
                        .map(|i| if i < 0 { n + i } else { i - 1 })
                        .filter(|&i| i >= 0 && i < n)
                        .map(|i| i as u32)
                        .collect();
                    if f.len() >= 3 {
                        md.faces.push(f);
                    }
                }
                _ => {}
            }
        }
        if md.faces.is_empty() {
            return Err("no faces in that .obj".into());
        }
        let limit = if self.mobile { 60_000 } else { 200_000 };
        if md.tri_count() > limit {
            md = crate::mesh::decimate(&md, limit as f32 / md.tri_count() as f32);
        }
        md.cleanup();
        md.edges = md.all_edges();
        let name = std::path::Path::new(file).file_stem().and_then(|s| s.to_str()).unwrap_or("Model").to_string();
        let mut o = Object::new(self.scene.unique_name(&name), Kind::Mesh);
        o.mesh = Some(md);
        o.touch();
        self.scene.objects.push(o);
        Ok(vec![self.scene.objects.len() - 1])
    }

    /// Imports a model file or link (.rbxm, .rbxmx, .glb, .gltf, .obj). Returns a summary.
    pub fn import_model(&mut self, src: &str) -> Result<String, String> {
        let bytes = crate::image_import::load_bytes(src).map_err(|e| e.replace("image", "file").replace("picture", "file"))?;
        let lower = src.to_ascii_lowercase();
        let ext = lower.split(['?', '#']).next().unwrap_or("").rsplit('.').next().unwrap_or("").to_string();
        let start = self.scene.objects.len();
        let res = if bytes.starts_with(b"<roblox!") {
            parse_rbxm(&bytes).and_then(|i| self.add_roblox(&i, src))
        } else if bytes.starts_with(b"glTF") || ext == "gltf" || ext == "glb" {
            self.add_gltf(&bytes, src)
        } else if ext == "rbxmx" || ext == "rbxlx" || bytes.windows(7).take(400).any(|w| w == b"<roblox") {
            parse_rbxmx(&String::from_utf8_lossy(&bytes)).and_then(|i| self.add_roblox(&i, src))
        } else if ext == "obj" {
            self.add_obj(&String::from_utf8_lossy(&bytes), src)
        } else {
            Err("NexusWorks imports .rbxm, .rbxmx, .glb, .gltf and .obj".into())
        };
        let added = match res {
            Ok(v) => v,
            Err(e) => {
                self.scene.objects.truncate(start);
                return Err(e);
            }
        };
        // Move it beside what's already there, resting on the ground.
        let mut lo = Vec3::splat(f32::MAX);
        let mut hi = Vec3::splat(f32::MIN);
        for &i in &added {
            if let Some((a, b)) = self.world_bounds(i) {
                lo = lo.min(a);
                hi = hi.max(b);
            }
        }
        if lo.x <= hi.x && start > 0 {
            let at = self.cursor_or_origin();
            let shift = vec3(at.x - lo.x, -(lo.y + hi.y) / 2.0, -lo.z);
            let shift = if at == Vec3::ZERO { vec3(0.0, 0.0, -lo.z) } else { shift };
            for &i in &added {
                self.scene.objects[i].pos += shift;
                self.scene.objects[i].touch();
            }
        }
        self.scene.deselect_all();
        for &i in &added {
            self.scene.objects[i].selected = true;
        }
        self.scene.active = added.first().copied();
        self.scene.update_parents();
        Ok(format!("{} object{}", added.len(), if added.len() == 1 { "" } else { "s" }))
    }

    // ------------------------------------------------------------------ .glb export

    /// The visible meshes as one .glb (Y up, textures and colours included).
    pub fn glb_bytes(&self, only_selected: bool) -> Result<Vec<u8>, String> {
        let mut bin: Vec<u8> = Vec::new();
        let mut meshes = Vec::new();
        let mut accessors = Vec::new();
        let mut views = Vec::new();
        let mut materials = Vec::new();
        let mut images = Vec::new();
        let mut textures = Vec::new();
        let mut nodes = Vec::new();
        let pad = |b: &mut Vec<u8>| {
            while b.len() % 4 != 0 {
                b.push(0);
            }
        };
        for o in &self.scene.objects {
            if !o.visible || (only_selected && !o.selected) {
                continue;
            }
            let Some(base) = &o.mesh else { continue };
            if matches!(o.kind, Kind::Camera | Kind::Light | Kind::Empty | Kind::Armature) {
                continue;
            }
            let md = crate::mesh::apply_modifiers(base, &o.modifiers);
            let m = o.matrix();
            let tex = o.texture.as_ref().filter(|t| t.uv.len() == md.faces.iter().map(|f| f.len()).sum::<usize>() && t.sig == crate::mesh::topo_sig(&md));
            let (mut p, mut n, mut uv) = (Vec::<f32>::new(), Vec::<f32>::new(), Vec::<f32>::new());
            let mut corner = 0usize;
            for f in &md.faces {
                let wn = m.transform_vector3(md.face_normal(f)).normalize_or_zero();
                for k in 1..f.len().saturating_sub(1) {
                    for &c in &[0, k, k + 1] {
                        let v = m.transform_point3(md.verts[f[c] as usize]);
                        p.extend([v.x, v.z, -v.y]);
                        n.extend([wn.x, wn.z, -wn.y]);
                        if let Some(t) = tex {
                            let u = t.uv[corner + c];
                            uv.extend(u);
                        }
                    }
                }
                corner += f.len();
            }
            if p.is_empty() {
                continue;
            }
            let count = p.len() / 3;
            let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
            for v in p.chunks(3) {
                for a in 0..3 {
                    lo[a] = lo[a].min(v[a]);
                    hi[a] = hi[a].max(v[a]);
                }
            }
            let mut push = |data: &[f32], ty: &str, minmax: Option<([f32; 3], [f32; 3])>, bin: &mut Vec<u8>| -> usize {
                let off = bin.len();
                for x in data {
                    bin.extend(x.to_le_bytes());
                }
                pad(bin);
                views.push(serde_json::json!({"buffer": 0, "byteOffset": off, "byteLength": data.len() * 4, "target": 34962}));
                let mut a = serde_json::json!({"bufferView": views.len() - 1, "componentType": 5126, "count": count, "type": ty});
                if let Some((lo, hi)) = minmax {
                    a["min"] = serde_json::json!(lo);
                    a["max"] = serde_json::json!(hi);
                }
                accessors.push(a);
                accessors.len() - 1
            };
            let pa = push(&p, "VEC3", Some((lo, hi)), &mut bin);
            let na = push(&n, "VEC3", None, &mut bin);
            let mut attrs = serde_json::json!({"POSITION": pa, "NORMAL": na});
            let mut mat = serde_json::json!({"name": o.name, "pbrMetallicRoughness": {"baseColorFactor": [o.color.r.powf(2.2), o.color.g.powf(2.2), o.color.b.powf(2.2), 1.0], "metallicFactor": o.metallic.clamp(0.0, 1.0), "roughnessFactor": o.roughness.clamp(0.0, 1.0)}});
            if let Some(t) = tex {
                attrs["TEXCOORD_0"] = serde_json::json!(push(&uv, "VEC2", None, &mut bin));
                let mut png = Vec::new();
                if let Some(img) = image::RgbaImage::from_raw(t.size, t.size, t.pixels.to_vec()) {
                    let _ = image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut png), image::ImageOutputFormat::Png);
                }
                let off = bin.len();
                bin.extend(&png);
                pad(&mut bin);
                views.push(serde_json::json!({"buffer": 0, "byteOffset": off, "byteLength": png.len()}));
                images.push(serde_json::json!({"bufferView": views.len() - 1, "mimeType": "image/png"}));
                textures.push(serde_json::json!({"source": images.len() - 1}));
                mat["pbrMetallicRoughness"]["baseColorTexture"] = serde_json::json!({"index": textures.len() - 1});
                mat["pbrMetallicRoughness"]["baseColorFactor"] = serde_json::json!([1.0, 1.0, 1.0, 1.0]);
            }
            materials.push(mat);
            meshes.push(serde_json::json!({"name": o.name, "primitives": [{"attributes": attrs, "material": materials.len() - 1}]}));
            nodes.push(serde_json::json!({"name": o.name, "mesh": meshes.len() - 1}));
        }
        if nodes.is_empty() {
            return Err("nothing to export: no visible meshes".into());
        }
        let mut doc = serde_json::json!({
            "asset": {"version": "2.0", "generator": format!("NexusWorks {}", env!("CARGO_PKG_VERSION"))},
            "scene": 0,
            "scenes": [{"nodes": (0..nodes.len()).collect::<Vec<_>>()}],
            "nodes": nodes, "meshes": meshes, "materials": materials, "accessors": accessors, "bufferViews": views,
            "buffers": [{"byteLength": bin.len()}],
        });
        if !images.is_empty() {
            doc["images"] = serde_json::json!(images);
            doc["textures"] = serde_json::json!(textures);
        }
        let mut js = serde_json::to_vec(&doc).map_err(|e| e.to_string())?;
        while js.len() % 4 != 0 {
            js.push(b' ');
        }
        let total = 12 + 8 + js.len() + 8 + bin.len();
        let mut out = Vec::with_capacity(total);
        out.extend(b"glTF");
        out.extend(2u32.to_le_bytes());
        out.extend((total as u32).to_le_bytes());
        out.extend((js.len() as u32).to_le_bytes());
        out.extend(b"JSON");
        out.extend(js);
        out.extend((bin.len() as u32).to_le_bytes());
        out.extend(b"BIN\0");
        out.extend(bin);
        Ok(out)
    }

    pub fn export_glb_named(&mut self, name: &str, only_selected: bool) -> Result<std::path::PathBuf, String> {
        let b = self.glb_bytes(only_selected)?;
        crate::files::write_export(&format!("{}.glb", crate::files::clean_name(name)), &b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_rotation_identity() {
        assert_eq!(basic_rotation(2), [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn rbxmx_parts() {
        let x = r#"<roblox version="4"><Item class="Model" referent="A"><Properties><string name="Name">House</string></Properties>
        <Item class="Part" referent="B"><Properties><string name="Name">Wall</string>
        <CoordinateFrame name="CFrame"><X>1</X><Y>2</Y><Z>3</Z><R00>1</R00><R01>0</R01><R02>0</R02><R10>0</R10><R11>1</R11><R12>0</R12><R20>0</R20><R21>0</R21><R22>1</R22></CoordinateFrame>
        <Vector3 name="size"><X>4</X><Y>5</Y><Z>6</Z></Vector3><Color3uint8 name="Color3uint8">4294901760</Color3uint8></Properties></Item></Item></roblox>"#;
        let i = parse_rbxmx(x).unwrap();
        assert_eq!(i.len(), 2);
        assert_eq!(i[1].parent, Some(0));
        assert_eq!(i[1].name(), "Wall");
        assert!(matches!(i[1].props.get("size"), Some(Val::V3([4.0, 5.0, 6.0]))));
        assert!(matches!(i[1].props.get("Color3uint8"), Some(Val::C3(c)) if c[0] == 1.0 && c[1] == 0.0));
    }
}
