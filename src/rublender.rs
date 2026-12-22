//! Translates RuBlender MCP commands into Zalinius ones.
//!
//! The AI relay at rublender-mcp (a Cloudflare Worker) speaks RuBlender's tool
//! schema: Y is up, rotations are radians (three.js Euler XYZ), and shapes have
//! RuBlender names. Both use Blender's primitive sizes (2 m cube); RuBlender's
//! size params (radius, depth, size...) reshape the mesh. Zalinius is Z-up
//! with Blender-style Euler XYZ degrees. Everything is converted here, both
//! ways, so an AI driving the relay builds the same scene in Zalinius.

use glam::{EulerRot, Quat, Vec3};
use serde_json::{json, Map, Value};

/// One piece of work for the app.
#[derive(Debug, PartialEq)]
pub enum Step {
    /// Zalinius scene_command objects, run as one batch (one undo step).
    Cmds(Vec<Value>),
    Inspect,
    Screenshot,
}

// ------------------------------------------------------------------ axes

/// RuBlender (Y up) to Zalinius (Z up): a +90° turn about X.
fn axis_quat() -> Quat {
    Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)
}

pub fn pos_to_nw(p: Vec3) -> Vec3 {
    Vec3::new(p.x, -p.z, p.y)
}

pub fn pos_to_rb(p: Vec3) -> Vec3 {
    Vec3::new(p.x, p.z, -p.y)
}

pub fn scale_to_nw(s: Vec3) -> Vec3 {
    Vec3::new(s.x, s.z, s.y)
}

pub fn scale_to_rb(s: Vec3) -> Vec3 {
    Vec3::new(s.x, s.z, s.y)
}

/// Radians, three.js order XYZ -> degrees, Blender extrinsic XYZ, Z up.
pub fn rot_to_nw(r: Vec3) -> Vec3 {
    let q_rb = Quat::from_euler(EulerRot::XYZ, r.x, r.y, r.z);
    let c = axis_quat();
    let q = c * q_rb * c.inverse();
    let (z, y, x) = q.to_euler(EulerRot::ZYX);
    Vec3::new(x.to_degrees(), y.to_degrees(), z.to_degrees())
}

pub fn rot_to_rb(d: Vec3) -> Vec3 {
    let q_nw = Quat::from_euler(EulerRot::ZYX, d.z.to_radians(), d.y.to_radians(), d.x.to_radians());
    let c = axis_quat();
    let q = c.inverse() * q_nw * c;
    let (x, y, z) = q.to_euler(EulerRot::XYZ);
    Vec3::new(x, y, z)
}

fn v3(v: &Value) -> Option<Vec3> {
    if let Some(f) = v.as_f64() {
        return Some(Vec3::splat(f as f32));
    }
    let a = v.as_array()?;
    if a.len() != 3 {
        return None;
    }
    Some(Vec3::new(a[0].as_f64()? as f32, a[1].as_f64()? as f32, a[2].as_f64()? as f32))
}

fn j(v: Vec3) -> Value {
    let r = |x: f32| (x as f64 * 10000.0).round() / 10000.0;
    json!([r(v.x), r(v.y), r(v.z)])
}

fn arg_v3(op: &Value, k: &str) -> Result<Option<Vec3>, String> {
    match op.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v3(v).map(Some).ok_or_else(|| format!("{k} must be [x,y,z]")),
    }
}

/// Copies position / rotation / scale into a Zalinius command.
fn put_transform(op: &Value, out: &mut Map<String, Value>) -> Result<(), String> {
    // RuBlender (three.js) transforms of a child are relative to its parent.
    if op.get("position").is_some() || op.get("rotation").is_some() || op.get("scale").is_some() {
        out.insert("relative".into(), json!(true));
    }
    if let Some(p) = op.get("parent").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
        out.insert("parent".into(), json!(p));
    }
    if let Some(p) = arg_v3(op, "position")? {
        out.insert("location".into(), j(pos_to_nw(p)));
    }
    if let Some(r) = arg_v3(op, "rotation")? {
        out.insert("rotation".into(), j(rot_to_nw(r)));
    }
    if let Some(s) = arg_v3(op, "scale")? {
        out.insert("scale".into(), j(scale_to_nw(s)));
    }
    Ok(())
}

/// Copies material fields; returns the ones Zalinius can't show.
fn put_material(op: &Value, out: &mut Map<String, Value>) -> Vec<&'static str> {
    let mut skipped = Vec::new();
    if let Some(c) = op.get("color").and_then(|v| v.as_str()) {
        out.insert("color".into(), json!(c));
    }
    if let Some(r) = op.get("roughness").and_then(|v| v.as_f64()) {
        out.insert("roughness".into(), json!(r));
    }
    if let Some(m) = op.get("metalness").and_then(|v| v.as_f64()) {
        out.insert("metallic".into(), json!(m));
    }
    let strength = op.get("emissive_strength").and_then(|v| v.as_f64());
    if let Some(e) = op.get("emissive").and_then(|v| v.as_str()) {
        let black = e.trim_start_matches('#').eq_ignore_ascii_case("000000");
        out.insert("emission".into(), json!(if black { 0.0 } else { strength.unwrap_or(1.0) }));
        if !black && op.get("color").is_none() {
            out.insert("color".into(), json!(e));
        }
    } else if let Some(s) = strength {
        out.insert("emission".into(), json!(s));
    }
    if op.get("material_type").and_then(|v| v.as_str()) == Some("Neon") && !out.contains_key("emission") {
        out.insert("emission".into(), json!(1.5));
    }
    if op.get("flat").and_then(|v| v.as_bool()) == Some(true) {
        out.insert("smooth".into(), json!(false));
    }
    for (k, label) in [("opacity", "opacity"), ("texture", "texture"), ("wireframe", "wireframe"), ("bump", "bump")] {
        if op.get(k).is_some() {
            skipped.push(label);
        }
    }
    skipped
}

fn name_of(op: &Value) -> Option<String> {
    op.get("name").and_then(|v| v.as_str()).map(|s| s.to_string())
}

fn need_name(op: &Value) -> Result<String, String> {
    name_of(op).ok_or_else(|| "this action needs \"name\"".to_string())
}

fn ease(e: Option<&str>) -> &'static str {
    match e.unwrap_or("smooth") {
        "linear" => "linear",
        "in" => "ease_in",
        "out" => "ease_out",
        "step" => "constant",
        "bounce" => "bounce",
        "elastic" => "elastic",
        "back" => "back",
        _ => "bezier",
    }
}

/// RuBlender shape -> Zalinius type. Both use Blender's sizes (2 m cube,
/// radius-1 spheres/cylinders/cones, torus 1 / 0.25, capsule 0.5 x 2 m tall).
fn shape(s: &str) -> Option<&'static str> {
    Some(match s.to_ascii_lowercase().as_str() {
        "cube" | "box" => "cube",
        "rounded cube" | "rounded box" => "rounded_cube",
        "uv sphere" | "sphere" => "uv_sphere",
        "ico sphere" | "low-poly sphere" => "ico_sphere",
        "cylinder" => "cylinder",
        "cone" => "cone",
        "pyramid" => "pyramid",
        "torus" => "torus",
        "plane" => "plane",
        "circle" => "circle",
        "grid" => "grid",
        "capsule" => "capsule",
        _ => return None,
    })
}

/// How to stretch the Zalinius mesh (NW axes, Z up) so it matches RuBlender's
/// geometry for these size params, and the half height RuBlender lifts a new
/// shape by when it has no position (so it rests on the ground).
fn shape_fit(t: &str, p: &Value) -> (Vec3, f32) {
    let g = |k: &str, d: f32| p.get(k).and_then(|v| v.as_f64()).map(|x| (x as f32).abs().clamp(0.001, 1000.0)).unwrap_or(d);
    match t {
        "cube" | "rounded_cube" => {
            let h = g("size", 2.0) / 2.0;
            (Vec3::splat(h), h)
        }
        "uv_sphere" | "ico_sphere" => {
            let r = g("radius", 1.0);
            (Vec3::splat(r), r)
        }
        "cylinder" | "cone" => {
            let (r, d) = (g("radius", 1.0), g("depth", 2.0));
            (Vec3::new(r, r, d / 2.0), d / 2.0)
        }
        "pyramid" => {
            // RuBlender: a 4-sided cone, radius 1.2, height 1.6, turned 45 deg (square base).
            let (r, d) = (g("radius", 1.2), g("depth", 1.6));
            let h = r * std::f32::consts::FRAC_1_SQRT_2;
            (Vec3::new(h, h, d / 2.0), d / 2.0)
        }
        "torus" => {
            let m = g("major", 1.0);
            (Vec3::new(m, m, g("minor", 0.25) / 0.25), g("minor", 0.25))
        }
        "plane" | "grid" => {
            let h = g("size", 2.0) / 2.0;
            (Vec3::new(h, h, 1.0), 0.0)
        }
        "circle" => {
            let r = g("radius", 1.0);
            (Vec3::new(r, r, 1.0), 0.0)
        }
        "capsule" => {
            let (r, l) = (g("radius", 0.5), g("length", 1.0));
            (Vec3::new(r / 0.5, r / 0.5, (l + 2.0 * r) / 2.0), l / 2.0 + r)
        }
        _ => (Vec3::ONE, 1.0),
    }
}

/// RuBlender's wedge: a 2 m block whose top slopes down from the back (+Z) to the
/// front (-Z), in RuBlender space. `size` scales it.
fn wedge_mesh(size: f32) -> (Vec<Value>, Vec<Value>) {
    let h = size / 2.0;
    let rb = [[-h, -h, -h], [h, -h, -h], [h, -h, h], [-h, -h, h], [-h, h, h], [h, h, h]];
    let verts = rb.iter().map(|p| j(pos_to_nw(Vec3::new(p[0], p[1], p[2])))).collect();
    // Same faces as RuBlender (three.js winds counter-clockwise outward; the
    // axis change is a proper rotation, so the winding stays outward).
    let faces = vec![json!([0, 1, 2, 3]), json!([3, 2, 5, 4]), json!([0, 4, 5, 1]), json!([0, 3, 4]), json!([1, 5, 2])];
    (verts, faces)
}

/// RuBlender's flat "Triangle" shape.
fn triangle_mesh() -> (Vec<Value>, Vec<Value>) {
    let rb = [[-1.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.7, 0.0]];
    let verts = rb.iter().map(|p| j(pos_to_nw(Vec3::new(p[0], p[1], p[2])))).collect();
    (verts, vec![json!([0, 1, 2])])
}

fn modifier_kind(t: &str) -> Option<&'static str> {
    Some(match t {
        "subsurf" | "subdivide" => "subsurf",
        "mirror" => "mirror",
        "array" => "array",
        "solidify" => "solidify",
        "smooth" => "smooth",
        "twist" => "twist",
        "displace" | "noise" => "displace",
        "taper" => "taper",
        "inflate" | "cast" => "inflate",
        "decimate" | "simplify" => "decimate",
        "bevel" | "round" | "chamfer" => "bevel",
        "wireframe" => "wireframe",
        "weld" => "weld",
        "triangulate" => "triangulate",
        _ => return None,
    })
}

fn modifier_cmd(name: String, op: &Value, kind: &str) -> Value {
    let p = op.get("params").cloned().unwrap_or(json!({}));
    let num = |k: &str| p.get(k).and_then(|v| v.as_f64()).or_else(|| op.get(k).and_then(|v| v.as_f64()));
    let amount = op.get("amount").and_then(|v| v.as_f64());
    let mut c = json!({"action": "modifier", "name": name, "op": "add", "type": kind});
    match kind {
        "subsurf" => c["levels"] = json!(num("levels").or_else(|| op.get("count").and_then(|v| v.as_f64())).unwrap_or(1.0).clamp(1.0, 4.0) as i64),
        "mirror" => {
            let axis = op.get("axis").and_then(|v| v.as_str()).or_else(|| p.get("axis").and_then(|v| v.as_str())).unwrap_or("x");
            // RuBlender Y (up) is Zalinius Z, and Z is Y.
            let nw = match axis {
                "y" => "z",
                "z" => "y",
                _ => "x",
            };
            c[nw] = json!(true);
        }
        "array" => {
            c["count"] = json!(op.get("count").and_then(|v| v.as_u64()).or_else(|| p.get("count").and_then(|v| v.as_u64())).unwrap_or(3));
            let off = op.get("offset").or_else(|| p.get("offset")).and_then(v3).unwrap_or(Vec3::new(1.2, 0.0, 0.0));
            c["offset"] = j(pos_to_nw(off));
        }
        "solidify" => c["thickness"] = json!(num("thickness").or(amount).unwrap_or(0.05)),
        "smooth" => {
            c["factor"] = json!(num("factor").or(amount).unwrap_or(0.5));
            c["repeat"] = json!(op.get("count").and_then(|v| v.as_u64()).unwrap_or(3));
        }
        // RuBlender's twist angle is in degrees, around its Y (up) axis = Zalinius Z.
        "twist" => c["angle"] = json!(num("angle").unwrap_or(90.0)),
        "displace" => {
            c["strength"] = json!(num("strength").or(amount).unwrap_or(0.2));
            c["scale"] = json!(num("scale").unwrap_or(2.0));
            c["seed"] = json!(num("seed").unwrap_or(1.0));
        }
        "taper" => {
            c["factor"] = json!(num("factor").or(amount).unwrap_or(0.5));
            let axis = op.get("axis").and_then(|v| v.as_str()).or_else(|| p.get("axis").and_then(|v| v.as_str())).unwrap_or("y");
            c["axis"] = json!(match axis {
                "x" => 0,
                "z" => 1,
                _ => 2,
            });
        }
        "inflate" => c["amount"] = json!(num("amount").unwrap_or(0.1)),
        "decimate" => c["ratio"] = json!(num("ratio").or(amount).unwrap_or(0.5).clamp(0.02, 1.0)),
        "bevel" => c["width"] = json!(num("width").or(amount).unwrap_or(0.05)),
        _ => {}
    }
    c
}

fn keyframe_cmd(name: &str, k: &Value, fallback_ease: Option<&str>) -> Result<Value, String> {
    let mut m = Map::new();
    m.insert("action".into(), json!("keyframe"));
    m.insert("name".into(), json!(name));
    if let Some(f) = k.get("frame").and_then(|v| v.as_u64()) {
        m.insert("frame".into(), json!(f));
    }
    put_transform(k, &mut m)?;
    let e = k.get("ease").and_then(|v| v.as_str()).or(fallback_ease);
    m.insert("interpolation".into(), json!(ease(e)));
    Ok(Value::Object(m))
}

/// A picture link given with an operation (texture, image or params.image).
fn image_src(op: &Value) -> Option<String> {
    let looks = |s: &str| {
        let t = s.trim();
        t.starts_with("http://") || t.starts_with("https://") || t.starts_with("data:image")
    };
    for k in ["image", "image_url", "url", "texture"] {
        if let Some(s) = op.get(k).and_then(|v| v.as_str()).filter(|s| looks(s)) {
            return Some(s.trim().to_string());
        }
    }
    op.get("params").and_then(|p| p.get("image").or_else(|| p.get("url"))).and_then(|v| v.as_str()).filter(|s| looks(s)).map(|s| s.trim().to_string())
}

fn import_cmd(op: &Value) -> Result<Value, String> {
    let mut c = json!({"action": "import_image"});
    for k in ["url", "source", "file", "data", "role", "as", "projection", "size", "on", "object", "name"] {
        if let Some(v) = op.get(k) {
            c[k] = v.clone();
        }
    }
    if let Some(src) = image_src(op) {
        c["url"] = json!(src);
    }
    if let Some(p) = arg_v3(op, "position")? {
        c["location"] = j(pos_to_nw(p));
    }
    if let Some(r) = arg_v3(op, "rotation")? {
        c["rotation"] = j(rot_to_nw(r));
    }
    Ok(c)
}

/// What Zalinius should do for one RuBlender operation.
pub fn translate(op: &Value) -> Result<Step, String> {
    let action = op.get("action").and_then(|v| v.as_str()).ok_or("missing \"action\"")?;
    // Pictures from the web (the AI finds them on Google): on a material, a new
    // object or a Plane, the link becomes an imported image.
    if let Some(src) = image_src(op).filter(|_| action == "create" || action == "material") {
        let shape = op.get("shape").and_then(|v| v.as_str()).unwrap_or("Cube");
        let name = name_of(op).unwrap_or_else(|| "Image".to_string());
        if action == "create" && shape.eq_ignore_ascii_case("plane") {
            let mut c = import_cmd(op)?;
            c["role"] = json!(op.get("role").and_then(|v| v.as_str()).unwrap_or("plane"));
            c["name"] = json!(name);
            if let Some(sz) = arg_v3(op, "scale")? {
                c["size"] = json!(2.0 * sz.x.max(sz.z).max(sz.y));
            }
            c.as_object_mut().map(|m| m.remove("rotation"));
            return Ok(Step::Cmds(vec![c]));
        }
        let mut base = op.clone();
        if let Some(m) = base.as_object_mut() {
            for k in ["image", "image_url", "url", "texture"] {
                m.remove(k);
            }
            if let Some(p) = m.get_mut("params").and_then(|p| p.as_object_mut()) {
                p.remove("image");
                p.remove("url");
            }
            m.insert("name".into(), json!(name));
        }
        let Step::Cmds(mut cmds) = translate(&base)? else { return Err("unexpected".into()) };
        let proj = op.get("projection").and_then(|v| v.as_str()).unwrap_or(if action == "create" { "box" } else { "front" });
        cmds.push(json!({"action": "import_image", "url": src, "on": name, "role": "texture", "projection": proj}));
        return Ok(Step::Cmds(cmds));
    }
    let one = |c: Value| Ok(Step::Cmds(vec![c]));
    match action {
        "inspect" => Ok(Step::Inspect),
        "screenshot" => Ok(Step::Screenshot),
        "create" => {
            let kind = op.get("kind").and_then(|v| v.as_str()).unwrap_or("mesh");
            match kind {
                "vfx" => return translate(&with_action(op, "vfx")),
                "sound" => return translate(&with_action(op, "sfx")),
                "prefab" => return translate(&with_action(op, "prefab")),
                "rig" => return translate(&with_action(op, "rig")),
                _ => {}
            }
            // count + offset: a row or stack of copies in one command.
            let count = op.get("count").and_then(|v| v.as_u64()).unwrap_or(1).clamp(1, 200) as usize;
            if count > 1 && kind == "mesh" {
                let base = arg_v3(op, "position")?.unwrap_or(Vec3::ZERO);
                let sc = arg_v3(op, "scale")?.unwrap_or(Vec3::ONE);
                // Default: stacked, touching (a 2 m cube at scale 1 is 2 m tall).
                let sh = op.get("shape").and_then(|v| v.as_str()).unwrap_or("Cube");
                let h = match shape(sh) {
                    Some(t) => 2.0 * shape_fit(t, op.get("params").unwrap_or(&Value::Null)).1,
                    None => op.get("params").and_then(|p| p.get("size")).and_then(|v| v.as_f64()).unwrap_or(2.0) as f32,
                };
                let off = arg_v3(op, "offset")?.unwrap_or(Vec3::new(0.0, h.max(0.01) * sc.y, 0.0));
                let stem = name_of(op).unwrap_or_else(|| op.get("shape").and_then(|v| v.as_str()).unwrap_or("Block").to_string());
                let mut all = Vec::new();
                for i in 0..count {
                    let mut o = op.clone();
                    if let Some(m) = o.as_object_mut() {
                        m.remove("count");
                        m.remove("offset");
                    }
                    o["name"] = json!(format!("{stem} {}", i + 1));
                    o["position"] = j(base + off * i as f32);
                    if let Step::Cmds(c) = translate(&o)? {
                        all.extend(c);
                    }
                }
                return Ok(Step::Cmds(all));
            }
            let mut m = Map::new();
            m.insert("action".into(), json!("create"));
            if let Some(n) = name_of(op) {
                m.insert("name".into(), json!(n));
            }
            put_transform(op, &mut m)?;
            let mut fit = None;
            match kind {
                "light" => {
                    m.insert("type".into(), json!("light"));
                    let i = op.get("intensity").and_then(|v| v.as_f64()).unwrap_or(1.0);
                    let sun = op.get("light").and_then(|v| v.as_str()) == Some("sun") || op.get("type").and_then(|v| v.as_str()) == Some("sun");
                    m.insert("power".into(), json!(if sun { i * 2000.0 } else { i * 500.0 }));
                    if let Some(c) = op.get("color") {
                        m.insert("color".into(), c.clone());
                    }
                }
                "camera" => {
                    m.insert("type".into(), json!("camera"));
                }
                "empty" => {
                    m.insert("type".into(), json!("empty"));
                }
                _ => {
                    let s = op.get("shape").and_then(|v| v.as_str()).unwrap_or("Cube");
                    let ls = s.to_ascii_lowercase();
                    let params = op.get("params").cloned().unwrap_or(json!({}));
                    if matches!(ls.as_str(), "wedge" | "triangle") {
                        let size = params.get("size").and_then(|v| v.as_f64()).unwrap_or(2.0) as f32;
                        let (verts, faces) = if ls == "wedge" { wedge_mesh(size) } else { triangle_mesh() };
                        let nm = name_of(op).unwrap_or_else(|| if ls == "wedge" { "Wedge".into() } else { "Triangle".into() });
                        let mut c = Map::new();
                        c.insert("action".into(), json!("mesh"));
                        c.insert("name".into(), json!(nm));
                        c.insert("vertices".into(), json!(verts));
                        c.insert("faces".into(), json!(faces));
                        put_transform(op, &mut c)?;
                        if !c.contains_key("location") && ls == "wedge" {
                            c.insert("location".into(), json!([0.0, 0.0, size / 2.0]));
                        }
                        put_material(op, &mut c);
                        return Ok(Step::Cmds(vec![Value::Object(c)]));
                    }
                    let t = shape(s).ok_or_else(|| format!("unknown shape \"{s}\". Shapes: Cube, Rounded Cube, UV Sphere, Ico Sphere, Cylinder, Cone, Pyramid, Torus, Plane, Circle, Grid, Capsule, Wedge, Triangle"))?;
                    m.insert("type".into(), json!(t));
                    put_material(op, &mut m);
                    let (fit_v, lift) = shape_fit(t, &params);
                    if !m.contains_key("location") && lift > 0.0 {
                        // RuBlender rests a shape made without a position on the ground.
                        m.insert("location".into(), json!([0.0, 0.0, lift]));
                    }
                    if (fit_v - Vec3::ONE).abs().max_element() > 1e-4 {
                        fit = Some(fit_v);
                    }
                }
            }
            let mut cmds = vec![Value::Object(m)];
            if let Some(f) = fit {
                // Size params (radius, depth, size...) reshape the mesh itself, as in
                // RuBlender, so the object's scale still means the same in both.
                cmds.push(json!({"action": "edit", "op": "transform", "select": "all", "scale": j(f)}));
            }
            Ok(Step::Cmds(cmds))
        }
        "transform" => {
            let mut m = Map::new();
            m.insert("action".into(), json!("transform"));
            m.insert("name".into(), json!(need_name(op)?));
            put_transform(op, &mut m)?;
            one(Value::Object(m))
        }
        "material" => {
            let mut m = Map::new();
            m.insert("action".into(), json!("material"));
            m.insert("name".into(), json!(need_name(op)?));
            put_material(op, &mut m);
            one(Value::Object(m))
        }
        "keyframe" => one(keyframe_cmd(&need_name(op)?, op, op.get("ease").and_then(|v| v.as_str()))?),
        "animate" if op.get("preset").is_some() || op.get("keys").is_none() => one(ai_tool_cmd(op, "animate")?),
        "surface" | "texture_preset" | "pattern" => one(ai_tool_cmd(op, "surface")?),
        "custom_shape" | "sweep" | "lathe" | "extrude_shape" => {
            let mut o = op.clone();
            if o.get("type").is_none() && action != "custom_shape" {
                o["type"] = json!(if action == "extrude_shape" { "extrude" } else { action });
            }
            one(ai_tool_cmd(&o, "custom_shape")?)
        }
        "animate" => {
            let name = need_name(op)?;
            let keys = op.get("keys").and_then(|v| v.as_array()).ok_or("animate needs keys")?;
            let e = op.get("ease").and_then(|v| v.as_str());
            Ok(Step::Cmds(keys.iter().map(|k| keyframe_cmd(&name, k, e)).collect::<Result<_, _>>()?))
        }
        "delete" => {
            if let Some(ns) = op.get("names") {
                one(json!({"action": "delete", "names": ns}))
            } else {
                one(json!({"action": "delete", "name": need_name(op)?}))
            }
        }
        "rename" => one(json!({"action": "rename", "name": need_name(op)?, "new_name": op.get("new_name").cloned().ok_or("rename needs new_name")?})),
        "duplicate" => {
            let mut c = json!({"action": "duplicate", "name": need_name(op)?});
            if let Some(n) = op.get("new_name") {
                c["new_name"] = n.clone();
            }
            if let Some(o) = arg_v3(op, "offset")? {
                c["offset"] = j(pos_to_nw(o));
            }
            if let Some(p) = arg_v3(op, "position")? {
                // Position after duplicating: a follow-up transform on the copy.
                let copy = op.get("new_name").and_then(|v| v.as_str()).map(|s| s.to_string());
                if let Some(copy) = copy {
                    return Ok(Step::Cmds(vec![c, json!({"action": "transform", "name": copy, "location": j(pos_to_nw(p))})]));
                }
            }
            one(c)
        }
        "select" => {
            let mut c = json!({"action": "select"});
            if let Some(ns) = op.get("names") {
                c["names"] = ns.clone();
            } else if let Some(n) = name_of(op) {
                c["names"] = json!([n]);
            } else {
                c["none"] = json!(true);
            }
            one(c)
        }
        "visibility" => one(json!({"action": "visibility", "name": need_name(op)?, "visible": op.get("visible").and_then(|v| v.as_bool()).unwrap_or(true)})),
        "parent" => {
            let name = need_name(op)?;
            match op.get("parent").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                Some(p) => one(json!({"action": "parent", "name": name, "parent": p, "object": true})),
                None => one(json!({"action": "unparent", "name": name})),
            }
        }
        "mesh" => {
            let verts = op.get("vertices").and_then(|v| v.as_array()).ok_or("mesh needs vertices")?;
            let mut out = Vec::with_capacity(verts.len());
            for v in verts {
                out.push(j(pos_to_nw(v3(v).ok_or("vertices must be [x,y,z]")?)));
            }
            let mut m = Map::new();
            m.insert("action".into(), json!("mesh"));
            m.insert("name".into(), json!(need_name(op)?));
            m.insert("vertices".into(), Value::Array(out));
            m.insert("faces".into(), op.get("faces").cloned().unwrap_or(json!([])));
            put_transform(op, &mut m)?;
            let mut mat = Map::new();
            put_material(op, &mut mat);
            let mut cmds = vec![Value::Object(m)];
            if !mat.is_empty() {
                mat.insert("action".into(), json!("material"));
                mat.insert("name".into(), json!(need_name(op)?));
                cmds.push(Value::Object(mat));
            }
            Ok(Step::Cmds(cmds))
        }
        "modifier" | "mesh_edit" => {
            let name = need_name(op)?;
            let operation = op.get("operation").and_then(|v| v.as_str()).unwrap_or("add");
            let t = op.get("type").and_then(|v| v.as_str());
            match (action, operation) {
                // As in RuBlender, a mesh edit adds the matching modifier.
                ("mesh_edit", o) => match modifier_kind(if o == "subdivide" { "subsurf" } else { o }) {
                    Some(k) => one(modifier_cmd(name, op, k)),
                    // Booleans / join between objects, through mesh_edit so the relay's schema accepts them.
                    None if matches!(o, "boolean" | "union" | "difference" | "subtract" | "intersect" | "cut") => {
                        let mode = op.get("mode").or(op.get("type")).and_then(|v| v.as_str()).unwrap_or(if o == "boolean" || o == "cut" || o == "subtract" { "difference" } else { o });
                        let with = op.get("with").or(op.get("cutters")).or(op.get("objects")).or(op.get("target")).cloned().ok_or("boolean needs with: [object names] (the cutters)")?;
                        one(json!({"action": "boolean", "target": name, "cutters": with, "op": mode, "keep_cutters": op.get("keep_cutters").cloned().unwrap_or(json!(false))}))
                    }
                    None if matches!(o, "join" | "merge_objects") => {
                        let with = op.get("with").or(op.get("objects")).cloned().ok_or("join needs with: [object names]")?;
                        one(json!({"action": "join_objects", "target": name, "objects": with}))
                    }
                    None if matches!(o, "set_origin" | "origin") => one(json!({"action": "set_origin", "objects": [name], "to": op.get("to").cloned().unwrap_or(json!("geometry"))})),
                    None if matches!(o, "apply_transform" | "apply_scale") => one(json!({"action": "apply_transform", "objects": [name]})),
                    // Real Blender-style edits (inset, bevel, loop cut, spin, ...) run in Edit Mode.
                    None if crate::edit::EditOp::parse(o).is_some() => {
                        let mut c = op.clone();
                        c["action"] = json!("edit");
                        c["name"] = json!(name);
                        c["op"] = json!(o);
                        if c.get("select").is_none() {
                            c["select"] = json!("all");
                        }
                        one(c)
                    }
                    None => Err(format!("mesh_edit operation \"{o}\" isn't known. Operations: subdivide, mirror, array, solidify, smooth, twist, displace, taper, inflate, decimate, inset, bevel, loop_cut, bridge, spin, poke, merge_by_distance, triangulate, tris_to_quads, recalc_normals, randomize, boolean (with: [cutters], mode difference|union|intersect), join (with: [names]), set_origin, apply_transform")),
                },
                (_, "add") => {
                    let t = t.ok_or("modifier add needs type")?;
                    let k = modifier_kind(t).ok_or_else(|| format!("the {t} modifier isn't available in Zalinius (it has subsurf, mirror, array, solidify, smooth, twist, displace, taper, inflate, decimate)"))?;
                    one(modifier_cmd(name, op, k))
                }
                (_, "clear") => one(json!({"action": "modifier", "name": name, "op": "clear"})),
                (_, o @ ("remove" | "apply")) => one(json!({"action": "modifier", "name": name, "op": o})),
                (_, o) => Err(format!("unknown modifier operation {o}")),
            }
        }
        "timeline" => {
            let mut c = json!({"action": "timeline"});
            for k in ["start", "end", "fps", "frame", "play"] {
                if let Some(v) = op.get(k) {
                    c[k] = v.clone();
                }
            }
            one(c)
        }
        "world" => {
            let mut cmds = Vec::new();
            let mut w = json!({"action": "world"});
            if let Some(b) = op.get("background") {
                w["color"] = b.clone();
            }
            if let Some(a) = op.get("ambient") {
                w["strength"] = a.clone();
            }
            if w.as_object().map_or(0, |o| o.len()) > 1 {
                cmds.push(w);
            }
            if let Some(s) = op.get("shading").and_then(|v| v.as_str()) {
                let nw = match s {
                    "wireframe" => "wire",
                    "solid" => "solid",
                    _ => "material",
                };
                cmds.push(json!({"action": "view", "shading": nw}));
            }
            Ok(Step::Cmds(cmds))
        }
        "view" => {
            let mut cmds = Vec::new();
            if let Some(d) = op.get("direction").and_then(|v| v.as_str()) {
                let p = match d {
                    "front" => "front",
                    "back" => "back",
                    "left" => "left",
                    "right" => "right",
                    "top" => "top",
                    "bottom" => "bottom",
                    "camera" => "camera",
                    _ => "perspective",
                };
                cmds.push(json!({"action": "view", "preset": p}));
            }
            if let Some(t) = op.get("target").and_then(|v| v.as_str()) {
                cmds.push(json!({"action": "select", "names": [t]}));
                cmds.push(json!({"action": "view", "preset": "frame_selected"}));
            } else if op.get("frame_all").and_then(|v| v.as_bool()) == Some(true) {
                cmds.push(json!({"action": "view", "preset": "frame_all"}));
            }
            if let Some(s) = op.get("shading").and_then(|v| v.as_str()) {
                cmds.push(json!({"action": "view", "shading": if s == "wireframe" { "wire" } else if s == "solid" { "solid" } else { "material" }}));
            }
            Ok(Step::Cmds(cmds))
        }
        "clear_scene" => one(json!({"action": "clear_scene"})),
        "undo" => one(json!({"action": "undo"})),
        "vfx" => {
            let p = op.get("preset").and_then(|v| v.as_str()).unwrap_or("Fire");
            let part = match p {
                "Fire" | "Smoke" => "campfire",
                "Magic" | "Portal" | "Sparkles" => "portal",
                "Fountain" | "Bubbles" | "Rain" => "fountain",
                _ => return Err(format!("the {p} effect isn't in Zalinius yet (try Fire, Magic, Portal or Fountain)")),
            };
            let mut c = json!({"action": "add_game_part", "part": part});
            if let Some(n) = name_of(op) {
                c["name"] = json!(n);
            }
            if let Some(pos) = arg_v3(op, "position")? {
                c["location"] = j(pos_to_nw(pos));
            }
            one(c)
        }
        "prefab" | "build" | "blueprint" => {
            let p = ["preset", "what", "build", "type", "shape"].iter().find_map(|k| op.get(*k).and_then(|v| v.as_str())).unwrap_or("");
            if crate::blueprints::exists(p) {
                return one(build_cmd(op, p)?);
            }
            if p.to_ascii_lowercase().starts_with("mesh") || (crate::meshgen::kind_of(p).is_some() && !matches!(p, "Campfire" | "Torch" | "Coin" | "Spawn Pad")) {
                // A one-piece generated mesh (rock, crystal, sword...): one MeshPart.
                let mut c = json!({"action": "generate_mesh", "type": p});
                if let Some(n) = name_of(op) {
                    c["name"] = json!(n);
                }
                if let Some(pr) = op.get("params").and_then(|v| v.as_object()) {
                    for k in ["seed", "detail", "size", "color", "color2"] {
                        if let Some(v) = pr.get(k) {
                            c[k] = v.clone();
                        }
                    }
                }
                if let Some(pos) = arg_v3(op, "position")? {
                    c["location"] = j(pos_to_nw(pos));
                }
                if let Some(r) = arg_v3(op, "rotation")? {
                    c["rotation"] = j(rot_to_nw(r));
                }
                return one(c);
            }
            let part = match p {
                "Campfire" => "campfire",
                "Torch" => "torch",
                "Coin" => "coin",
                "Spawn Pad" => "spawn point",
                _ => return Err(format!("no \"{p}\" prefab. Zalinius prefabs (preset, with params): {}. Also Campfire, Torch, Coin, Spawn Pad.", crate::blueprints::CATALOG)),
            };
            let mut c = json!({"action": "add_game_part", "part": part});
            if let Some(n) = name_of(op) {
                c["name"] = json!(n);
            }
            if let Some(pos) = arg_v3(op, "position")? {
                c["location"] = j(pos_to_nw(pos));
            }
            one(c)
        }
        "sfx" => {
            let mut c = json!({"action": "sfx"});
            for k in ["preset", "frame", "volume", "pitch", "loop", "layers", "sound_name", "parent"] {
                if let Some(v) = op.get(k) {
                    c[k] = v.clone();
                }
            }
            if let Some(n) = name_of(op) {
                c["name"] = json!(n);
            }
            if let Some(pos) = arg_v3(op, "position")? {
                c["location"] = j(pos_to_nw(pos));
            }
            one(c)
        }
        "import_image" | "image" => one(import_cmd(op)?),
        "export_roblox" if op.get("type").and_then(|v| v.as_str()) == Some("mesh") => {
            let mut c = json!({"action": "roblox_mesh", "op": "export"});
            for k in ["name", "names", "group", "file"] {
                if let Some(v) = op.get(k) {
                    c[k] = v.clone();
                }
            }
            one(c)
        }
        "export_roblox" => {
            let mut c = json!({"action": "export_roblox"});
            for k in ["type", "format", "rig", "name"] {
                if let Some(v) = op.get(k) {
                    c[k] = v.clone();
                }
            }
            one(c)
        }
        "rig" => {
            // Same rig as RuBlender's; rotations come in radians around RuBlender's axes.
            let mut c = json!({"action": "rig"});
            for k in ["operation", "name", "rig", "bone", "preset", "frame", "ease", "type"] {
                if let Some(v) = op.get(k) {
                    c[k] = v.clone();
                }
            }
            if let Some(sh @ ("R6 Rig" | "R15 Rig")) = op.get("shape").and_then(|v| v.as_str()) {
                if op.get("operation").is_none() {
                    c["operation"] = json!("create");
                }
                if false && sh == "R15 Rig" {
                    c["type"] = json!("r6");
                }
            }
            if let Some(p) = arg_v3(op, "position")? {
                c["location"] = j(pos_to_nw(p));
            }
            if let Some(r) = arg_v3(op, "rotation")? {
                c["rotation"] = j(rot_to_nw(r));
            }
            if let Some(o) = arg_v3(op, "offset")? {
                c["offset"] = j(pos_to_nw(o));
            }
            if let Some(b) = op.get("bones").and_then(|v| v.as_object()) {
                let mut out = Map::new();
                for (part, p) in b {
                    let mut e = Map::new();
                    if let Some(r) = p.get("rotation").and_then(v3) {
                        e.insert("rotation".into(), j(rot_to_nw(r)));
                    }
                    if let Some(o) = p.get("position").or_else(|| p.get("offset")).and_then(v3) {
                        e.insert("offset".into(), j(pos_to_nw(o)));
                    }
                    out.insert(part.clone(), Value::Object(e));
                }
                c["bones"] = Value::Object(out);
            }
            one(c)
        }
        "group" => {
            let mut c = op.clone();
            if let Some(m) = c.as_object_mut() {
                m.remove("position");
                m.remove("offset");
                m.remove("rotation");
            }
            if let Some(p) = arg_v3(op, "position")? {
                c["location"] = j(pos_to_nw(p));
            }
            if let Some(p) = arg_v3(op, "offset")? {
                c["offset"] = j(pos_to_nw(p));
            }
            if let Some(r) = arg_v3(op, "rotation")? {
                c["yaw"] = json!(r.y.to_degrees());
            }
            if c.get("op").is_none() {
                if let Some(o) = op.get("operation") {
                    c["op"] = o.clone();
                }
            }
            one(c)
        }
        "guide" | "help" => one(json!({"action": "guide"})),
        // Zalinius modeling commands, when the relay passes them through as they are.
        "boolean" | "join_objects" | "set_origin" | "apply_transform" | "edit" | "ui" | "video" | "animator" | "generate_mesh" | "roblox_mesh" => one(op.clone()),
        a => Err(format!("unknown action \"{a}\". Zalinius extras: prefab with preset = {} (one command builds a whole detailed model, e.g. preset House + params {{interior:true, floors:2}}).", crate::blueprints::CATALOG)),
    }
}

/// The AI tools (surface, custom_shape, animate) from RuBlender axes (Y up) to
/// Zalinius (Z up): points, positions, offsets and axes are turned over.
fn ai_tool_cmd(op: &Value, action: &str) -> Result<Value, String> {
    let mut c = op.clone();
    c["action"] = json!(action);
    if let Some(n) = name_of(op) {
        c["name"] = json!(n);
    }
    let m = c.as_object_mut().ok_or("expected an object")?;
    for k in ["position", "location", "to", "offset", "center", "pivot"] {
        if let Some(v) = m.get(k).and_then(v3) {
            let nk = if k == "position" { "location" } else { k };
            m.remove(k);
            m.insert(nk.into(), j(pos_to_nw(v)));
        }
    }
    if let Some(r) = m.get("rotation").and_then(v3) {
        m.insert("rotation".into(), j(rot_to_nw(r)));
    }
    for k in ["points", "path"] {
        if let Some(a) = m.get(k).and_then(|v| v.as_array()).cloned() {
            let pts: Vec<Value> = a.iter().map(|p| v3(p).map(|p| j(pos_to_nw(p))).unwrap_or_else(|| p.clone())).collect();
            m.insert(k.into(), json!(pts));
        }
    }
    // Axis names: RuBlender's Y (up) is Zalinius' Z, and its Z is Zalinius' -Y.
    if let Some(a) = m.get("axis").and_then(|v| v.as_str()).map(|s| s.to_ascii_lowercase()) {
        let na = if a.starts_with('y') { "z" } else if a.starts_with('z') { "y" } else { "x" };
        m.insert("axis".into(), json!(na));
    }
    Ok(c)
}

/// A Zalinius build command from a RuBlender prefab: position (Y up) and a
/// turn about Y (radians) become location (Z up) and yaw (degrees).
fn build_cmd(op: &Value, what: &str) -> Result<Value, String> {
    let mut c = json!({"action": "build", "what": what});
    if let Some(p) = op.get("params").and_then(|v| v.as_object()) {
        for (k, v) in p {
            c[k] = v.clone();
        }
    }
    for k in ["interior", "floors", "width", "depth", "wall_height", "roof", "length", "height", "count", "size", "wall_color", "roof_color", "trim_color", "floor_color", "room"] {
        if let Some(v) = op.get(k) {
            c[k] = v.clone();
        }
    }
    if let Some(t) = op.get("params").and_then(|p| p.get("type")).or_else(|| op.get("room")) {
        c["type"] = t.clone();
    }
    if let Some(col) = op.get("color") {
        c["color"] = col.clone();
    }
    if let Some(n) = name_of(op) {
        c["name"] = json!(n);
    }
    if let Some(p) = arg_v3(op, "position")? {
        c["location"] = j(pos_to_nw(p));
    }
    if let Some(r) = arg_v3(op, "rotation")? {
        c["yaw"] = json!(r.y.to_degrees());
    } else if let Some(y) = op.get("yaw") {
        c["yaw"] = y.clone();
    }
    Ok(c)
}

fn with_action(op: &Value, a: &str) -> Value {
    let mut o = op.clone();
    o["action"] = json!(a);
    o
}

/// Turns Zalinius' scene_inspect answer into RuBlender's terms (Y up, radians).
/// Makes a whole-scene answer small, so AIs (ChatGPT especially) read it in seconds:
/// leaves out values that are just the defaults, rounds numbers, and when there are many
/// objects folds runs of numbered parts ("Brick 1".."Brick 150") into one line each.
/// One object's full details are still there with inspect + name.
pub fn compact_scene(v: &mut Value) {
    let Some(objs) = v.get_mut("objects").and_then(|o| o.as_array_mut()) else { return };
    let near = |x: &Value, d: f64| x.as_array().is_some_and(|a| a.iter().all(|c| c.as_f64().is_some_and(|c| (c - d).abs() < 1e-4)));
    for o in objs.iter_mut() {
        let Some(m) = o.as_object_mut() else { continue };
        for k in ["bounds", "bounds_local", "vertices", "faces"] {
            m.remove(k);
        }
        let drop: Vec<String> = m
            .iter()
            .filter(|(k, x)| match k.as_str() {
                "visible" => x.as_bool() == Some(true),
                "selected" | "active" | "smooth" => x.as_bool() == Some(false),
                "roughness" => x.as_f64().is_some_and(|r| (r - 0.5).abs() < 1e-4),
                "metallic" | "metalness" | "emission" | "emissive_strength" => x.as_f64() == Some(0.0),
                "rotation" => near(x, 0.0),
                "scale" => near(x, 1.0),
                _ => x.is_null(),
            })
            .map(|(k, _)| k.clone())
            .collect();
        for k in drop {
            m.remove(&k);
        }
        for x in m.values_mut() {
            round_json(x);
        }
    }
    // Every part stays listed with its own position and size up to this many: the AI
    // needs them to line up and fix details. Only huge scenes fold repeated parts.
    if objs.len() <= 160 {
        return;
    }
    // Fold numbered runs.
    // Same base name AND same size: copies (bolts, fence posts, windows), not different parts.
    let base = |o: &Value| -> String {
        let n = o["name"].as_str().unwrap_or("");
        let b = n.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end_matches([' ', '_', '.', '-', '#']).to_string();
        if b.is_empty() {
            return b;
        }
        let sz = o.get("size").or(o.get("dimensions")).map(|v| v.to_string()).unwrap_or_default();
        format!("{b}|{sz}")
    };
    let mut counts: std::collections::HashMap<String, usize> = Default::default();
    for o in objs.iter() {
        *counts.entry(base(o)).or_default() += 1;
    }
    let mut out: Vec<Value> = Vec::new();
    let mut runs: std::collections::HashMap<String, usize> = Default::default();
    for o in objs.drain(..) {
        let n = o["name"].as_str().unwrap_or("").to_string();
        let b = base(&o);
        if counts.get(&b).copied().unwrap_or(0) < 4 || b.is_empty() {
            out.push(o);
            continue;
        }
        let pos = o.get("location").or(o.get("position")).and_then(|p| p.as_array()).cloned().unwrap_or_default();
        match runs.get(&b) {
            None => {
                runs.insert(b.clone(), out.len());
                let mut r = json!({"name": n, "count": 1, "last": n, "kind": o.get("type").or(o.get("kind")).cloned().unwrap_or(Value::Null)});
                if let Some(c) = o.get("color") {
                    r["color"] = c.clone();
                }
                if let Some(c) = o.get("size").or(o.get("dimensions")) {
                    r["size"] = c.clone();
                }
                r["min"] = json!(pos);
                r["max"] = json!(pos);
                out.push(r);
            }
            Some(&k) => {
                let r = &mut out[k];
                r["count"] = json!(r["count"].as_u64().unwrap_or(1) + 1);
                r["last"] = json!(n);
                if r.get("color").is_some() && o.get("color") != r.get("color") {
                    r["color"] = json!("mixed");
                }
                for (key, f) in [("min", f64::min as fn(f64, f64) -> f64), ("max", f64::max)] {
                    if let Some(a) = r[key].as_array_mut() {
                        for (i, c) in a.iter_mut().enumerate() {
                            if let (Some(x), Some(y)) = (c.as_f64(), pos.get(i).and_then(|p| p.as_f64())) {
                                *c = json!((f(x, y) * 100.0).round() / 100.0);
                            }
                        }
                    }
                }
            }
        }
    }
    for r in out.iter_mut() {
        if let Some(c) = r.get("count").and_then(|c| c.as_u64()) {
            if c > 1 {
                let (first, last) = (r["name"].as_str().unwrap_or("").to_string(), r["last"].as_str().unwrap_or("").to_string());
                r["name"] = json!(format!("{first} .. {last}"));
                r["note"] = json!("identical copies (same size); their centres are between min and max");
            } else {
                // A run of one: nothing was folded.
                let m = r.as_object_mut().unwrap();
                for k in ["count", "last", "max"] {
                    m.remove(k);
                }
                if let Some(p) = m.remove("min") {
                    m.insert("location".into(), p);
                }
            }
            if let Some(m) = r.as_object_mut() {
                m.remove("last");
            }
        }
    }
    *objs = out;
    v["objects_note"] = json!("This scene is very big, so identical numbered copies are folded into one line each (name 'First .. Last', count, size, min/max centres). inspect with a name gives one object's full details.");
}

fn round_json(x: &mut Value) {
    match x {
        Value::Number(n) => {
            if let Some(f) = n.as_f64() {
                if n.is_f64() {
                    *x = json!((f * 1000.0).round() / 1000.0);
                }
            }
        }
        Value::Array(a) => a.iter_mut().for_each(round_json),
        _ => {}
    }
}

pub fn inspect_to_rb(nw: &Value) -> Value {
    let objs = nw.get("objects").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let out: Vec<Value> = objs
        .iter()
        .map(|o| {
            let t = o.get("type").and_then(|v| v.as_str()).unwrap_or("");
            let (kind, shape) = match t {
                "light" => ("light", None),
                "camera" => ("camera", None),
                "empty" => ("empty", None),
                "armature" => ("armature", None),
                "cube" => ("mesh", Some("Cube")),
                "uv_sphere" => ("mesh", Some("UV Sphere")),
                "ico_sphere" => ("mesh", Some("Ico Sphere")),
                "cylinder" => ("mesh", Some("Cylinder")),
                "cone" => ("mesh", Some("Cone")),
                "torus" => ("mesh", Some("Torus")),
                "plane" => ("mesh", Some("Plane")),
                "circle" => ("mesh", Some("Circle")),
                "grid" => ("mesh", Some("Grid")),
                "capsule" => ("mesh", Some("Capsule")),
                _ => ("mesh", None),
            };
            let mut m = Map::new();
            m.insert("name".into(), o.get("name").cloned().unwrap_or(Value::Null));
            m.insert("kind".into(), json!(if o.get("sfx").is_some() { "sound" } else { kind }));
            if let Some(s) = shape {
                m.insert("shape".into(), json!(s));
            }
            // Children: RuBlender (three.js) shows transforms relative to the parent.
            let t = o.get("local").unwrap_or(o);
            if let Some(p) = t.get("location").and_then(v3) {
                m.insert("position".into(), j(pos_to_rb(p)));
            }
            if let Some(r) = t.get("rotation").and_then(v3) {
                m.insert("rotation".into(), j(rot_to_rb(r)));
            }
            if let Some(s) = t.get("scale").and_then(v3) {
                m.insert("scale".into(), j(scale_to_rb(s)));
            }
            // Real size in the world (after scale and edits), so the AI can line parts up.
            if let Some(d) = o.get("dimensions").and_then(v3) {
                m.insert("size".into(), j(scale_to_rb(d)));
            }
            if let Some(p) = o.get("parent") {
                m.insert("parent".into(), p.clone());
            }
            for k in ["color", "visible", "selected", "active", "roughness", "vertices", "faces", "modifiers", "behaviors", "sfx"] {
                if let Some(v) = o.get(k) {
                    m.insert(k.into(), v.clone());
                }
            }
            if let Some(v) = o.get("metallic") {
                m.insert("metalness".into(), v.clone());
            }
            if let Some(v) = o.get("emission") {
                m.insert("emissive_strength".into(), v.clone());
            }
            Value::Object(m)
        })
        .collect();
    let groups: Vec<Value> = nw
        .get("groups")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .map(|g| {
                    let mut g = g.clone();
                    if let Some(p) = g.get("location").and_then(v3) {
                        g["position"] = j(pos_to_rb(p));
                        g.as_object_mut().map(|m| m.remove("location"));
                    }
                    if let Some(s) = g.get("size").and_then(v3) {
                        g["size"] = j(scale_to_rb(s));
                    }
                    g
                })
                .collect()
        })
        .unwrap_or_default();
    let mut r = json!({
        "app": "Zalinius",
        "note": "Y is up, metres, rotations in radians. Unnamed: Zalinius objects keep their own names.",
        "objects": out,
        "groups": groups,
        "nexusworks_extras": {
            "prefabs": format!("action prefab, preset = any of: {}. One command builds a whole detailed model out of named parts (Group/Room/Item/Part).", crate::blueprints::CATALOG),
            "examples": [
                {"action": "prefab", "preset": "House", "position": [0, 0, 0], "params": {"interior": true, "floors": 2, "roof": "gable", "wall_color": "#e8dcc6"}},
                {"action": "prefab", "preset": "Room", "params": {"type": "kitchen"}, "position": [15, 0, 0]},
                {"action": "prefab", "preset": "Sports Car", "position": [0, 0, 12], "params": {"color": "#f2b705", "wing": true}},
                {"action": "prefab", "preset": "Pine Tree", "position": [-8, 0, 4]}
            ],
            "interiors": "Prompts about a house/home/building with an inside, rooms or furniture: use prefab House (furnished living room, bedroom, kitchen + dining, lights, stairs for floors > 1) or prefab Room with params.type living_room|bedroom|kitchen|dining|office|bathroom. To see inside: scene_command with name 'House' and visible false hides the whole build; group ops below can hide just the roof.",
            "groups": "Builds are listed under groups. Use a group name (or a name prefix like 'House/Roof' or 'House/Kitchen') as name in transform (position moves its bottom centre), delete, duplicate, visibility (visible false hides, e.g. name 'House/Roof' opens the house up) and material (color recolours all of it). Extra action 'group' (if your client allows it): name, op move|rotate (rotation [0,y,0])|delete|duplicate|hide|show|color|list, part (only parts whose name contains it).",
            "speed": "Check the prefab list first: vehicles, people, animals, buildings, furniture and nature are one operation each. Every tool call costs over a second, so a car made one part per call takes 10 minutes; in one scene_batch it takes seconds. Use as few calls as possible: put all the steps of a build in ONE scene_batch (up to 500 operations), make rows and stacks with create count + offset (e.g. count 10, offset [0,2,0] stacks 10 default 2 m cubes), use prefabs (Stack, Block Pyramid, Brick Wall, House...) for whole models, and inspect/screenshot only at the start and end.",
            "sizes": "Shapes are Blender-sized: at scale 1 a Cube is 2 m (so scale = half the size you want: a 4 x 1 x 2 m car body is scale [2, 0.5, 1]), spheres/cylinders/cones have radius 1 and are 2 m tall, a Capsule is 2 m tall, a Wedge is 2 m. Positions are the centre of the shape. Parts touch when centres are apart by the sum of their half sizes. For exact sizes you can also pass params: Cube {size}, Cylinder/Cone {radius, depth}, UV Sphere {radius}, Torus {major, minor}, Capsule {radius, length}.",
            "tips": "Plan in metres (door 2.1, storey 3, table 0.75, chair seat 0.45). Screenshot to check.",
            "build_rules": crate::buildtips::RULES,
            "modeling_tools": "All work as actions in scene_batch: generate_mesh {type rock|crystal|tree|pine|bush|mushroom|sword|axe|terrain|island|cloud|gem|vase|barrel|coin|heart|star, seed, detail 1-5, size, color, color2, name, position}; custom_shape {type sweep (points along a path, radius) | lathe (profile [[radius,height]...]) | extrude_shape (outline [[x,y]...], depth)}; create shape Rounded Cube|Wedge|Arch|Dome|Tube|Prism|Pyramid|Stairs; modifier type bevel (width)|subsurf|solidify|array|mirror|taper|twist|displace; edit {name, op inset|extrude|bevel|loop_cut|spin|..., select, move}; boolean {target, cutters [names], op difference|union|intersect}; surface {name, preset wood|planks|brick|stone|concrete|metal|rust|marble|tiles|grass|fabric|leather...}."
        }
    });
    for k in ["frame", "frame_start", "frame_end", "fps", "timeline", "world"] {
        if let Some(v) = nw.get(k) {
            r[k] = v.clone();
        }
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspect_keeps_every_part_with_its_size() {
        let objs: Vec<Value> = (0..80).map(|i| json!({"name": format!("Window{i}"), "type": "cube", "location": [i as f32, 0.0, 1.0], "rotation": [0.0, 0.0, 0.0], "scale": [1.0, 1.0, 1.0], "dimensions": [1.0, 0.1, 2.0], "color": "#ffffff"})).collect();
        let mut r = inspect_to_rb(&json!({"objects": objs}));
        compact_scene(&mut r);
        let out = r["objects"].as_array().unwrap();
        assert_eq!(out.len(), 80);
        assert_eq!(out[5]["size"], json!([1.0, 2.0, 0.1]));
        // Huge scenes still fold identical copies, keeping their size.
        let objs: Vec<Value> = (0..200).map(|i| json!({"name": format!("Post{i}"), "type": "cube", "location": [i as f32, 0.0, 0.0], "dimensions": [0.2, 0.2, 1.0]})).collect();
        let mut r = inspect_to_rb(&json!({"objects": objs}));
        compact_scene(&mut r);
        let out = r["objects"].as_array().unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0]["count"], json!(200));
        assert!(out[0].get("size").is_some());
    }

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-3
    }

    #[test]
    fn axes_round_trip() {
        let p = Vec3::new(1.0, 2.0, 3.0);
        assert_eq!(pos_to_nw(p), Vec3::new(1.0, -3.0, 2.0));
        assert!(close(pos_to_rb(pos_to_nw(p)), p));
        assert!(close(scale_to_rb(scale_to_nw(Vec3::new(1.0, 2.0, 3.0))), Vec3::new(1.0, 2.0, 3.0)));
        for r in [Vec3::new(0.3, -1.1, 0.7), Vec3::new(0.0, 1.57, 0.0), Vec3::new(-2.0, 0.2, 2.9)] {
            assert!(close(rot_to_rb(rot_to_nw(r)), r) || {
                // Different Euler triples can describe the same turn: compare rotations.
                let a = Quat::from_euler(EulerRot::XYZ, r.x, r.y, r.z);
                let b = rot_to_rb(rot_to_nw(r));
                let b = Quat::from_euler(EulerRot::XYZ, b.x, b.y, b.z);
                a.dot(b).abs() > 0.9999
            });
        }
        // Turning about RuBlender's up axis (Y) is turning about Zalinius' up axis (Z).
        assert!(close(rot_to_nw(Vec3::new(0.0, std::f32::consts::FRAC_PI_2, 0.0)), Vec3::new(0.0, 0.0, 90.0)));
        // A point carried by the same rotation lands in the same place in both worlds.
        let r = Vec3::new(0.4, 0.9, -0.3);
        let q_rb = Quat::from_euler(EulerRot::XYZ, r.x, r.y, r.z);
        let d = rot_to_nw(r);
        let q_nw = Quat::from_euler(EulerRot::ZYX, d.z.to_radians(), d.y.to_radians(), d.x.to_radians());
        let v = Vec3::new(0.2, 0.5, -0.7);
        assert!(close(pos_to_nw(q_rb * v), q_nw * pos_to_nw(v)));
    }

    #[test]
    fn translates_commands() {
        let Step::Cmds(c) = translate(&json!({"action": "create", "shape": "UV Sphere", "name": "Ball", "position": [0, 2, 0], "color": "#ff0000", "metalness": 0.5})).unwrap() else { panic!() };
        assert_eq!(c[0]["type"], "uv_sphere");
        assert_eq!(c[0]["location"], json!([0.0, 0.0, 2.0]));
        assert_eq!(c[0]["metallic"], json!(0.5));
        assert_eq!(c.len(), 1, "default sizes match, no reshaping needed");
        let Step::Cmds(c) = translate(&json!({"action": "create", "shape": "Cylinder", "name": "Wheel", "position": [0, 0.35, 0], "rotation": [0, 0, 1.5707964], "params": {"radius": 0.35, "depth": 0.25}})).unwrap() else { panic!() };
        assert_eq!(c[1]["scale"], json!([0.35, 0.35, 0.125]));
        let Step::Cmds(c) = translate(&json!({"action": "animate", "name": "Ball", "keys": [{"frame": 1, "position": [0, 0, 0]}, {"frame": 30, "position": [0, 3, 0], "ease": "bounce"}]})).unwrap() else { panic!() };
        assert_eq!(c.len(), 2);
        assert_eq!(c[1]["location"], json!([0.0, 0.0, 3.0]));
        assert_eq!(c[1]["interpolation"], "bounce");
        assert_eq!(translate(&json!({"action": "inspect"})).unwrap(), Step::Inspect);
        let Step::Cmds(c) = translate(&json!({"action": "prefab", "preset": "Mesh Rock", "position": [1, 0, 0], "params": {"seed": 4}})).unwrap() else { panic!() };
        assert_eq!(c[0]["action"], "generate_mesh");
        assert_eq!(c[0]["seed"], 4);
        let Step::Cmds(c) = translate(&json!({"action": "prefab", "preset": "Crystal"})).unwrap() else { panic!() };
        assert_eq!(c[0]["action"], "generate_mesh");
        let Step::Cmds(c) = translate(&json!({"action": "export_roblox", "type": "mesh", "group": "House"})).unwrap() else { panic!() };
        assert_eq!(c[0]["action"], "roblox_mesh");
        let Step::Cmds(c) = translate(&json!({"action": "material", "name": "Crate", "texture": "https://example.com/wood.jpg"})).unwrap() else { panic!() };
        assert_eq!(c.len(), 2);
        assert_eq!(c[1]["action"], "import_image");
        assert_eq!(c[1]["on"], "Crate");
        let Step::Cmds(c) = translate(&json!({"action": "create", "shape": "Plane", "name": "Poster", "image": "https://example.com/p.png", "position": [0, 1, 2]})).unwrap() else { panic!() };
        assert_eq!(c.len(), 1);
        assert_eq!(c[0]["role"], "plane");
        assert_eq!(c[0]["location"], json!([0.0, -2.0, 1.0]));
        let Step::Cmds(c) = translate(&json!({"action": "export_roblox", "type": "rig"})).unwrap() else { panic!() };
        assert_eq!(c[0]["action"], "export_roblox");
        let Step::Cmds(c) = translate(&json!({"action": "sfx", "preset": "Coin", "frame": 12, "position": [0, 1, 0]})).unwrap() else { panic!() };
        assert_eq!(c[0]["action"], "sfx");
        assert_eq!(c[0]["location"], json!([0.0, 0.0, 1.0]));
        let Step::Cmds(c) = translate(&json!({"action": "modifier", "name": "A", "operation": "add", "type": "mirror", "axis": "y"})).unwrap() else { panic!() };
        assert_eq!(c[0]["z"], json!(true));
        let i = inspect_to_rb(&json!({"objects": [{"name": "Cube", "type": "cube", "location": [1, -3, 2], "rotation": [0, 0, 90], "scale": [1, 2, 3]}]}));
        assert_eq!(i["objects"][0]["position"], json!([1.0, 2.0, 3.0]));
        assert_eq!(i["objects"][0]["scale"], json!([1.0, 3.0, 2.0]));
        assert_eq!(i["objects"][0]["shape"], "Cube");
    }

    #[test]
    fn prefabs_become_builds() {
        let s = translate(&json!({"action": "prefab", "preset": "House", "position": [2, 0, 3], "rotation": [0, 1.5707964, 0], "params": {"interior": true, "floors": 2}})).unwrap();
        let Step::Cmds(c) = s else { panic!() };
        assert_eq!(c[0]["action"], "build");
        assert_eq!(c[0]["what"], "House");
        assert_eq!(c[0]["floors"], 2);
        assert!((c[0]["yaw"].as_f64().unwrap() - 90.0).abs() < 1e-3);
        assert_eq!(c[0]["location"], json!([2.0, -3.0, 0.0]));
        let Step::Cmds(c) = translate(&json!({"action": "prefab", "preset": "Room", "params": {"type": "kitchen"}})).unwrap() else { panic!() };
        assert_eq!(c[0]["type"], "kitchen");
        assert!(translate(&json!({"action": "prefab", "preset": "Time Machine"})).unwrap_err().contains("house"));
        let Step::Cmds(c) = translate(&json!({"action": "prefab", "preset": "Coin"})).unwrap() else { panic!() };
        assert_eq!(c[0]["action"], "add_game_part");
    }

    #[test]
    fn create_count_makes_a_stack() {
        let Step::Cmds(c) = translate(&json!({"action": "create", "shape": "Cube", "name": "B", "count": 3, "position": [0, 1, 0]})).unwrap() else { panic!() };
        let creates: Vec<&Value> = c.iter().filter(|v| v["action"] == "create").collect();
        assert_eq!(creates.len(), 3);
        assert_eq!(creates[2]["name"], "B 3");
        assert_eq!(creates[2]["location"], json!([0.0, 0.0, 5.0]));
    }
}
