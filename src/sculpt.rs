//! Sculpt Mode and Texture Paint: brush strokes on meshes.
//!
//! Sculpting moves the vertices of the object's own mesh (modifiers such as
//! Subdivision Surface still apply on top). Texture painting paints into an
//! image that is mapped with an automatic per-face UV atlas.

use crate::app::*;
use crate::gfx::*;
use crate::mesh::{self, MeshData};
use crate::scene::*;
use macroquad::prelude::*;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Object,
    Edit,
    Sculpt,
    Paint,
    Pose,
}

impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Mode::Object => "Object Mode",
            Mode::Edit => "Edit Mode",
            Mode::Sculpt => "Sculpt Mode",
            Mode::Paint => "Texture Paint",
            Mode::Pose => "Pose Mode",
        }
    }
    pub fn from_name(n: &str) -> Option<Mode> {
        match n.to_ascii_lowercase().replace(['_', '-', ' '], "").as_str() {
            "object" | "objectmode" => Some(Mode::Object),
            "edit" | "editmode" => Some(Mode::Edit),
            "sculpt" | "sculptmode" => Some(Mode::Sculpt),
            "paint" | "texturepaint" | "texture" | "texpaint" => Some(Mode::Paint),
            "pose" | "posemode" => Some(Mode::Pose),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SculptBrush {
    Draw,
    Inflate,
    Smooth,
    Grab,
    Flatten,
    Pinch,
}

impl SculptBrush {
    pub const ALL: [SculptBrush; 6] = [SculptBrush::Draw, SculptBrush::Inflate, SculptBrush::Smooth, SculptBrush::Grab, SculptBrush::Flatten, SculptBrush::Pinch];
    pub fn label(self) -> &'static str {
        match self {
            SculptBrush::Draw => "Draw",
            SculptBrush::Inflate => "Inflate",
            SculptBrush::Smooth => "Smooth",
            SculptBrush::Grab => "Grab",
            SculptBrush::Flatten => "Flatten",
            SculptBrush::Pinch => "Pinch",
        }
    }
    pub fn icon(self) -> Icon {
        match self {
            SculptBrush::Draw => Icon::BrushDraw,
            SculptBrush::Inflate => Icon::BrushInflate,
            SculptBrush::Smooth => Icon::BrushSmooth,
            SculptBrush::Grab => Icon::BrushGrab,
            SculptBrush::Flatten => Icon::BrushFlatten,
            SculptBrush::Pinch => Icon::BrushPinch,
        }
    }
    pub fn from_name(n: &str) -> Option<SculptBrush> {
        let n = n.to_ascii_lowercase();
        SculptBrush::ALL.into_iter().find(|b| b.label().to_ascii_lowercase() == n).or(match n.as_str() {
            "clay" | "add" => Some(SculptBrush::Draw),
            "blob" => Some(SculptBrush::Inflate),
            "snake_hook" | "move" => Some(SculptBrush::Grab),
            "scrape" | "flat" => Some(SculptBrush::Flatten),
            "crease" => Some(SculptBrush::Pinch),
            _ => None,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PaintBrush {
    Draw,
    Soften,
    Erase,
    Fill,
}

impl PaintBrush {
    pub const ALL: [PaintBrush; 4] = [PaintBrush::Draw, PaintBrush::Soften, PaintBrush::Erase, PaintBrush::Fill];
    pub fn label(self) -> &'static str {
        match self {
            PaintBrush::Draw => "Draw",
            PaintBrush::Soften => "Soften",
            PaintBrush::Erase => "Erase",
            PaintBrush::Fill => "Fill",
        }
    }
    pub fn icon(self) -> Icon {
        match self {
            PaintBrush::Draw => Icon::Paint,
            PaintBrush::Soften => Icon::BrushSmooth,
            PaintBrush::Erase => Icon::Eraser,
            PaintBrush::Fill => Icon::Fill,
        }
    }
    pub fn from_name(n: &str) -> Option<PaintBrush> {
        let n = n.to_ascii_lowercase();
        PaintBrush::ALL.into_iter().find(|b| b.label().to_ascii_lowercase() == n).or(match n.as_str() {
            "blur" | "smooth" => Some(PaintBrush::Soften),
            "eraser" => Some(PaintBrush::Erase),
            "bucket" => Some(PaintBrush::Fill),
            "paint" | "brush" => Some(PaintBrush::Draw),
            _ => None,
        })
    }
}

/// Brush settings for both modes.
pub struct Brushes {
    pub sculpt: SculptBrush,
    pub sculpt_radius: f32,
    pub sculpt_strength: f32,
    pub invert: bool,
    pub symmetry_x: bool,
    pub paint: PaintBrush,
    pub paint_radius: f32,
    pub paint_strength: f32,
    pub color: Color,
    pub tex_size: u32,
}

impl Default for Brushes {
    fn default() -> Self {
        Brushes {
            sculpt: SculptBrush::Draw,
            sculpt_radius: 50.0,
            sculpt_strength: 0.5,
            invert: false,
            symmetry_x: true,
            paint: PaintBrush::Draw,
            paint_radius: 30.0,
            paint_strength: 0.8,
            color: hex(0xe8743b),
            tex_size: 1024,
        }
    }
}

/// An in-progress stroke.
pub struct Stroke {
    pub obj: usize,
    pub last: Vec2,
    /// Grab brush: starting positions, weights (and the mirrored set), and the grab plane.
    grab: Vec<(u32, Vec3, f32)>,
    grab_m: Vec<(u32, Vec3, f32)>,
    grab_hit: Vec3,
    grab_start: Vec2,
    neighbors: Vec<Vec<u32>>,
}

/// Where a brush touches a mesh.
pub struct BrushHit {
    /// Object space.
    pub local: Vec3,
    pub world: Vec3,
    /// Brush radius in object space.
    pub radius: f32,
}

fn falloff(d: f32, r: f32) -> f32 {
    let x = (d / r).clamp(0.0, 1.0);
    let f = 1.0 - x * x;
    f * f
}

/// Ray (object space) against a mesh's faces; returns the nearest hit distance.
pub fn ray_mesh(m: &MeshData, o: Vec3, d: Vec3) -> Option<f32> {
    let mut best: Option<f32> = None;
    for f in &m.faces {
        for i in 1..f.len().saturating_sub(1) {
            let (a, b, c) = (m.verts[f[0] as usize], m.verts[f[i] as usize], m.verts[f[i + 1] as usize]);
            if let Some(t) = ray_tri(o, d, a, b, c) {
                if best.map_or(true, |bt| t < bt) {
                    best = Some(t);
                }
            }
        }
    }
    best
}

pub fn mesh_neighbors(m: &MeshData) -> Vec<Vec<u32>> {
    neighbors(m)
}

fn neighbors(m: &MeshData) -> Vec<Vec<u32>> {
    let mut nb = vec![Vec::new(); m.verts.len()];
    for f in &m.faces {
        for i in 0..f.len() {
            let a = f[i];
            let b = f[(i + 1) % f.len()];
            if !nb[a as usize].contains(&b) {
                nb[a as usize].push(b);
            }
            if !nb[b as usize].contains(&a) {
                nb[b as usize].push(a);
            }
        }
    }
    nb
}

/// Automatic UV atlas: every face gets its own square tile, projected onto its plane.
pub fn make_atlas(m: &MeshData, size: u32) -> Vec<[f32; 2]> {
    let n = m.faces.len().max(1);
    let cols = (n as f32).sqrt().ceil() as usize;
    let tile = size as f32 / cols as f32;
    let pad = (tile * 0.06).clamp(1.5, 4.0);
    let mut uv = Vec::new();
    for (fi, f) in m.faces.iter().enumerate() {
        let nrm = m.face_normal(f);
        let (bu, bv) = if nrm.length_squared() > 0.0 { nrm.normalize().any_orthonormal_pair() } else { (Vec3::X, Vec3::Y) };
        let pts: Vec<Vec2> = f.iter().map(|&i| vec2(m.verts[i as usize].dot(bu), m.verts[i as usize].dot(bv))).collect();
        let mut lo = Vec2::splat(f32::MAX);
        let mut hi = Vec2::splat(f32::MIN);
        for p in &pts {
            lo = lo.min(*p);
            hi = hi.max(*p);
        }
        let ext = (hi - lo).max(Vec2::splat(1e-6));
        let sc = (tile - 2.0 * pad) / ext.x.max(ext.y);
        let ox = (fi % cols) as f32 * tile + pad + (tile - 2.0 * pad - ext.x * sc) / 2.0;
        let oy = (fi / cols) as f32 * tile + pad + (tile - 2.0 * pad - ext.y * sc) / 2.0;
        for p in pts {
            let q = (p - lo) * sc;
            uv.push([(ox + q.x) / size as f32, (oy + q.y) / size as f32]);
        }
    }
    uv
}

fn color_bytes(c: Color) -> [u8; 4] {
    [(c.r * 255.0).round() as u8, (c.g * 255.0).round() as u8, (c.b * 255.0).round() as u8, 255]
}

impl App {
    // ------------------------------------------------------------------ modes

    pub fn mode(&self) -> Mode {
        if let Some(r) = &self.rig {
            if r.edit {
                Mode::Edit
            } else {
                Mode::Pose
            }
        } else if self.edit.is_some() {
            Mode::Edit
        } else if self.sculpt_obj.is_some() {
            Mode::Sculpt
        } else if self.paint_obj.is_some() {
            Mode::Paint
        } else {
            Mode::Object
        }
    }

    pub fn in_brush_mode(&self) -> bool {
        self.sculpt_obj.is_some() || self.paint_obj.is_some()
    }

    pub fn brush_obj(&self) -> Option<usize> {
        self.sculpt_obj.or(self.paint_obj)
    }

    pub fn exit_modes(&mut self) {
        self.edit = None;
        self.rig = None;
        self.sculpt_obj = None;
        self.paint_obj = None;
        self.stroke = None;
    }

    /// Switches mode for the active object. Returns an error message if it can't.
    pub fn set_mode(&mut self, m: Mode) -> Result<(), String> {
        if m == self.mode() {
            return Ok(());
        }
        if m != Mode::Object {
            self.phys_stop();
        }
        let prev_tab = self.prop_tab;
        // Keep the bone selection when hopping between armature Edit/Pose Mode.
        let prev_rig = self.rig.take();
        self.exit_modes();
        self.rig = prev_rig.filter(|_| m == Mode::Edit || m == Mode::Pose);
        if m == Mode::Object {
            if prev_tab == PropTab::Tool {
                self.prop_tab = PropTab::Object;
            }
            return Ok(());
        }
        let ai = self.scene.active.filter(|&i| i < self.scene.objects.len()).ok_or("Select a mesh object first")?;
        let o = &self.scene.objects[ai];
        if o.armature.is_some() {
            return match m {
                Mode::Edit => {
                    self.enter_rig(ai, true)?;
                    self.toast("Edit Mode - E extrude, Shift A add bone, X delete");
                    Ok(())
                }
                Mode::Pose => {
                    self.enter_rig(ai, false)?;
                    self.toast("Pose Mode - click a bone, rotate with R");
                    Ok(())
                }
                _ => Err("Armatures have Edit and Pose Mode".into()),
            };
        }
        if m == Mode::Pose {
            return Err("Pose Mode needs an armature (Add > Armature)".into());
        }
        if o.mesh.is_none() || !o.visible {
            return Err("Only visible mesh objects can be edited, sculpted or painted".into());
        }
        if o.mesh.as_ref().unwrap().faces.is_empty() {
            return Err("This mesh has no faces".into());
        }
        self.scene.deselect_all();
        self.scene.objects[ai].selected = true;
        match m {
            Mode::Edit => {
                self.toggle_edit();
            }
            Mode::Sculpt => {
                self.sculpt_obj = Some(ai);
                self.prop_tab = PropTab::Tool;
                let n = self.scene.objects[ai].mesh.as_ref().unwrap().verts.len();
                if n < 1500 {
                    self.toast("Sculpt Mode - low detail: use Sculpt > Add Detail");
                } else {
                    self.toast("Sculpt Mode");
                }
            }
            Mode::Paint => {
                self.ensure_texture(ai, false)?;
                self.paint_obj = Some(ai);
                self.prop_tab = PropTab::Tool;
            }
            Mode::Object | Mode::Pose => {}
        }
        Ok(())
    }

    /// Which object (by uid) is in Sculpt (true) / Texture Paint (false), to survive undo.
    pub fn brush_keep(&self) -> Option<(u64, bool)> {
        let i = self.brush_obj()?;
        Some((self.scene.objects.get(i)?.uid, self.sculpt_obj.is_some()))
    }

    /// After undo/redo: stay in the brush mode on the same object if it still exists.
    pub fn brush_reattach(&mut self, keep: Option<(u64, bool)>) {
        self.sculpt_obj = None;
        self.paint_obj = None;
        self.stroke = None;
        let Some((uid, sculpt)) = keep else { return };
        let Some(i) = self.scene.objects.iter().position(|o| o.uid == uid && o.mesh.is_some() && o.visible) else {
            self.prop_tab = PropTab::Object;
            return;
        };
        if sculpt {
            self.sculpt_obj = Some(i);
        } else if self.ensure_texture(i, false).is_ok() {
            self.paint_obj = Some(i);
        }
    }

    pub fn validate_modes(&mut self) {
        self.validate_edit();
        self.validate_rig();
        let ok = |i: Option<usize>, sc: &Scene| i.map_or(true, |i| sc.objects.get(i).map_or(false, |o| o.mesh.is_some()));
        if !ok(self.sculpt_obj, &self.scene) {
            self.sculpt_obj = None;
            self.stroke = None;
        }
        if !ok(self.paint_obj, &self.scene) {
            self.paint_obj = None;
            self.stroke = None;
        }
    }

    // ------------------------------------------------------------------ textures

    /// Makes sure object `i` has a texture that fits its mesh (creating one in the object colour).
    /// Topology-changing modifiers are applied first so the painting shows on the final shape.
    pub fn ensure_texture(&mut self, i: usize, force_new: bool) -> Result<bool, String> {
        let o = &self.scene.objects[i];
        let base = o.mesh.as_ref().ok_or("not a mesh")?;
        let eval = crate::mesh::apply_modifiers(base, &o.modifiers);
        let changes_topology = mesh::topo_sig(&eval) != mesh::topo_sig(base);
        if changes_topology {
            let o = &mut self.scene.objects[i];
            o.mesh = Some(eval);
            o.modifiers.clear();
            o.kind = Kind::Mesh;
            o.touch();
            self.toast("Modifiers applied so the texture can follow the final shape");
        }
        let o = &mut self.scene.objects[i];
        let m = o.mesh.as_ref().unwrap();
        let sig = mesh::topo_sig(m);
        let valid = o.texture.as_ref().map_or(false, |t| t.sig == sig);
        if valid && !force_new {
            return Ok(false);
        }
        let size = self.brushes.tex_size.clamp(128, 4096);
        let px = color_bytes(o.color);
        let mut pixels = Vec::with_capacity((size * size * 4) as usize);
        for _ in 0..size * size {
            pixels.extend_from_slice(&px);
        }
        o.texture = Some(PaintTexture { size, uv: make_atlas(m, size), sig, pixels: Arc::new(pixels) });
        o.tex_rev = next_id();
        Ok(true)
    }

    /// GPU texture and per-corner UVs for drawing object `o` (if its texture fits the evaluated mesh).
    pub fn object_texture(&self, o: &Object, em: &mesh::EvalMesh) -> Option<(Texture2D, Vec<Vec2>)> {
        let t = o.texture.as_ref()?;
        if t.sig != em.sig || t.uv.len() < em.tri_corners.iter().map(|c| c[0].max(c[1]).max(c[2]) as usize + 1).max().unwrap_or(0) {
            return None;
        }
        let mut cache = self.tex_cache.borrow_mut();
        let entry = cache.get(&o.uid);
        let tex = match entry {
            Some((rev, tex)) if *rev == o.tex_rev => tex.clone(),
            Some((_, tex)) if tex.width() as u32 == t.size => {
                let tex = tex.clone();
                tex.update_from_bytes(t.size, t.size, &t.pixels);
                cache.insert(o.uid, (o.tex_rev, tex.clone()));
                tex
            }
            _ => {
                let tex = Texture2D::from_rgba8(t.size as u16, t.size as u16, &t.pixels);
                tex.set_filter(FilterMode::Linear);
                cache.insert(o.uid, (o.tex_rev, tex.clone()));
                tex
            }
        };
        Some((tex, t.uv.iter().map(|u| vec2(u[0], u[1])).collect()))
    }

    /// Paints one dab at `hit` (object space) with radius `r` (object space).
    pub fn paint_dab(&mut self, i: usize, hit: Vec3, r: f32, brush: PaintBrush, color: Color, strength: f32) {
        let o = &mut self.scene.objects[i];
        let base_col = color_bytes(o.color);
        let Some(m) = o.mesh.as_ref() else { return };
        let Some(t) = o.texture.as_mut() else { return };
        if t.sig != mesh::topo_sig(m) {
            return;
        }
        let n = t.size as i32;
        let px = Arc::make_mut(&mut t.pixels);
        let target = match brush {
            PaintBrush::Erase => base_col,
            _ => color_bytes(color),
        };
        if brush == PaintBrush::Fill {
            for p in px.chunks_mut(4) {
                p.copy_from_slice(&target);
            }
            o.tex_rev = next_id();
            return;
        }
        let mut corner = 0usize;
        let sz = n as f32;
        for f in &m.faces {
            let fc = f.len();
            // Quick reject by bounding sphere.
            let c = f.iter().map(|&v| m.verts[v as usize]).sum::<Vec3>() / fc as f32;
            let rad = f.iter().map(|&v| (m.verts[v as usize] - c).length()).fold(0.0, f32::max);
            if (c - hit).length() > r + rad {
                corner += fc;
                continue;
            }
            let uv: Vec<Vec2> = (0..fc).map(|k| vec2(t.uv[corner + k][0], t.uv[corner + k][1]) * sz).collect();
            let mut lo = Vec2::splat(f32::MAX);
            let mut hi = Vec2::splat(f32::MIN);
            for u in &uv {
                lo = lo.min(*u);
                hi = hi.max(*u);
            }
            let (x0, y0) = (((lo.x - 2.0).floor() as i32).max(0), ((lo.y - 2.0).floor() as i32).max(0));
            let (x1, y1) = (((hi.x + 2.0).ceil() as i32).min(n - 1), ((hi.y + 2.0).ceil() as i32).min(n - 1));
            for k in 1..fc.saturating_sub(1) {
                let (ua, ub, uc) = (uv[0], uv[k], uv[k + 1]);
                let (pa, pb, pc) = (m.verts[f[0] as usize], m.verts[f[k] as usize], m.verts[f[k + 1] as usize]);
                let det = (ub.x - ua.x) * (uc.y - ua.y) - (uc.x - ua.x) * (ub.y - ua.y);
                if det.abs() < 1e-9 {
                    continue;
                }
                // Dilate the triangle by ~2 texels so neighbouring faces meet without seams.
                let edge = (ub - ua).length().max((uc - ub).length()).max((ua - uc).length()).max(1.0);
                let tol = (2.5 * edge / det.abs()).min(0.5);
                let tx0 = (ua.x.min(ub.x).min(uc.x) - 2.0).floor().max(x0 as f32) as i32;
                let tx1 = (ua.x.max(ub.x).max(uc.x) + 2.0).ceil().min(x1 as f32) as i32;
                let ty0 = (ua.y.min(ub.y).min(uc.y) - 2.0).floor().max(y0 as f32) as i32;
                let ty1 = (ua.y.max(ub.y).max(uc.y) + 2.0).ceil().min(y1 as f32) as i32;
                for y in ty0..=ty1 {
                    for x in tx0..=tx1 {
                        let p = vec2(x as f32 + 0.5, y as f32 + 0.5);
                        let w1 = ((p.x - ua.x) * (uc.y - ua.y) - (uc.x - ua.x) * (p.y - ua.y)) / det;
                        let w2 = ((ub.x - ua.x) * (p.y - ua.y) - (p.x - ua.x) * (ub.y - ua.y)) / det;
                        let w0 = 1.0 - w1 - w2;
                        if w0 < -tol || w1 < -tol || w2 < -tol {
                            continue;
                        }
                        let pos = pa * w0 + pb * w1 + pc * w2;
                        let d = (pos - hit).length();
                        if d >= r {
                            continue;
                        }
                        let a = (strength * falloff(d, r)).clamp(0.0, 1.0);
                        let idx = ((y * n + x) * 4) as usize;
                        match brush {
                            PaintBrush::Soften => {
                                let mut sum = [0u32; 3];
                                let mut cnt = 0;
                                for (dx, dy) in [(-2, 0), (2, 0), (0, -2), (0, 2), (0, 0)] {
                                    let (xx, yy) = ((x + dx).clamp(0, n - 1), (y + dy).clamp(0, n - 1));
                                    let j = ((yy * n + xx) * 4) as usize;
                                    for ch in 0..3 {
                                        sum[ch] += px[j + ch] as u32;
                                    }
                                    cnt += 1;
                                }
                                for ch in 0..3 {
                                    let avg = sum[ch] as f32 / cnt as f32;
                                    px[idx + ch] = (px[idx + ch] as f32 + (avg - px[idx + ch] as f32) * a * 0.6).round() as u8;
                                }
                            }
                            _ => {
                                for ch in 0..3 {
                                    px[idx + ch] = (px[idx + ch] as f32 + (target[ch] as f32 - px[idx + ch] as f32) * a).round() as u8;
                                }
                            }
                        }
                    }
                }
            }
            corner += fc;
        }
        o.tex_rev = next_id();
    }

    // ------------------------------------------------------------------ sculpting

    /// One sculpt dab at `hit` (object space). `grab_delta` is used by the Grab brush.
    pub fn sculpt_dab(&mut self, i: usize, hit: Vec3, r: f32, brush: SculptBrush, strength: f32, invert: bool, sym: bool, nb: Option<&[Vec<u32>]>) {
        let o = &mut self.scene.objects[i];
        let Some(m) = o.mesh.as_mut() else { return };
        let sign = if invert { -1.0 } else { 1.0 };
        let vn = m.vertex_normals();
        let built;
        let nb = match nb {
            Some(n) => n,
            None => {
                built = neighbors(m);
                &built
            }
        };
        let centers: Vec<(Vec3, f32)> = if sym && hit.x.abs() > r * 0.05 { vec![(hit, 1.0), (vec3(-hit.x, hit.y, hit.z), -1.0)] } else { vec![(hit, 1.0)] };
        for (c, _mirror) in centers {
            let idx: Vec<(usize, f32)> = m.verts.iter().enumerate().filter_map(|(k, v)| {
                let d = (*v - c).length();
                if d < r {
                    Some((k, falloff(d, r)))
                } else {
                    None
                }
            }).collect();
            if idx.is_empty() {
                continue;
            }
            let mut area_n = Vec3::ZERO;
            let mut area_c = Vec3::ZERO;
            let mut wsum = 0.0;
            for &(k, w) in &idx {
                area_n += vn[k] * w;
                area_c += m.verts[k] * w;
                wsum += w;
            }
            let area_n = area_n.normalize_or_zero();
            let area_c = area_c / wsum.max(1e-6);
            let amount = strength * r * 0.12;
            let old: Vec<Vec3> = if brush == SculptBrush::Smooth { m.verts.clone() } else { Vec::new() };
            for (k, w) in idx {
                let v = m.verts[k];
                m.verts[k] = match brush {
                    SculptBrush::Draw => v + area_n * amount * w * sign,
                    SculptBrush::Inflate => v + vn[k] * amount * w * sign,
                    SculptBrush::Smooth => {
                        let ns = &nb[k];
                        if ns.is_empty() {
                            v
                        } else {
                            let avg = ns.iter().map(|&j| old[j as usize]).sum::<Vec3>() / ns.len() as f32;
                            v.lerp(avg, (strength * w).clamp(0.0, 1.0))
                        }
                    }
                    SculptBrush::Flatten => {
                        let d = (v - area_c).dot(area_n);
                        v - area_n * d * (strength * w * 0.5).clamp(0.0, 1.0) * sign
                    }
                    SculptBrush::Pinch => {
                        let to = c - v;
                        let tang = to - area_n * to.dot(area_n);
                        v + tang * (strength * w * 0.25).clamp(-1.0, 1.0) * sign
                    }
                    SculptBrush::Grab => v,
                };
            }
        }
        o.touch();
    }

    /// Grab: moves the captured vertices by `delta` (object space).
    fn grab_apply(&mut self, delta: Vec3) {
        let Some(st) = &self.stroke else { return };
        let i = st.obj;
        let grab = st.grab.clone();
        let grab_m = st.grab_m.clone();
        let o = &mut self.scene.objects[i];
        let Some(m) = o.mesh.as_mut() else { return };
        for (k, p0, w) in grab {
            m.verts[k as usize] = p0 + delta * w;
        }
        let dm = vec3(-delta.x, delta.y, delta.z);
        for (k, p0, w) in grab_m {
            m.verts[k as usize] = p0 + dm * w;
        }
        o.touch();
    }

    /// Grab without a pointer stroke (used by the MCP server): moves the vertices within `r`
    /// of `c` (object space) by `delta` with falloff, mirrored across X if `sym`.
    pub fn grab_at(&mut self, i: usize, c: Vec3, r: f32, delta: Vec3, sym: bool) -> usize {
        let o = &mut self.scene.objects[i];
        let Some(m) = o.mesh.as_mut() else { return 0 };
        let mut centers = vec![(c, delta)];
        if sym && c.x.abs() > r * 0.05 {
            centers.push((vec3(-c.x, c.y, c.z), vec3(-delta.x, delta.y, delta.z)));
        }
        let orig = m.verts.clone();
        let mut n = 0;
        for (cc, d) in centers {
            for (k, v) in orig.iter().enumerate() {
                let dist = (*v - cc).length();
                if dist < r {
                    m.verts[k] += d * falloff(dist, r);
                    n += 1;
                }
            }
        }
        o.touch();
        n
    }

    /// Snaps a world-space point onto object `i`'s surface (object space result): rays toward and away
    /// from the mesh centre, nearest hit wins; the point is kept as given if neither hits.
    pub fn surface_point(&self, i: usize, world: Vec3) -> Vec3 {
        let o = &self.scene.objects[i];
        let inv = o.matrix().inverse();
        let lp = inv.transform_point3(world);
        let Some(m) = o.mesh.as_ref() else { return lp };
        let (lo, hi) = m.bounds();
        let dir = ((lo + hi) * 0.5 - lp).normalize_or_zero();
        if dir == Vec3::ZERO {
            return lp;
        }
        let a = ray_mesh(m, lp, dir);
        let b = ray_mesh(m, lp, -dir);
        match (a, b) {
            (Some(a), Some(b)) if b < a => lp - dir * b,
            (Some(a), _) => lp + dir * a,
            (None, Some(b)) => lp - dir * b,
            _ => lp,
        }
    }

    /// Where the pointer hits the brush object, with the brush radius in object space.
    pub fn brush_hit(&self, rv: &RenderView, p: Vec2) -> Option<BrushHit> {
        let i = self.brush_obj()?;
        let o = self.scene.objects.get(i)?;
        let m = o.mesh.as_ref()?;
        let mat = o.matrix();
        let inv = mat.inverse();
        let (ro, rd) = rv.ray(p);
        let lo = inv.transform_point3(ro);
        let ld = inv.transform_vector3(rd);
        let t = ray_mesh(m, lo, ld)?;
        let local = lo + ld * t;
        let world = mat.transform_point3(local);
        let px = if self.sculpt_obj.is_some() { self.brushes.sculpt_radius } else { self.brushes.paint_radius };
        let rw = px * self.s() * rv.wpp(world);
        let sc = o.scale.abs().max_element().max(1e-6);
        Some(BrushHit { local, world, radius: rw / sc })
    }

    /// Starts a stroke if the press lands on the brush object.
    pub fn begin_stroke(&mut self, rv: &RenderView, p: Vec2) -> bool {
        let Some(i) = self.brush_obj() else { return false };
        let Some(h) = self.brush_hit(rv, p) else { return false };
        self.push_undo();
        let m = self.scene.objects[i].mesh.as_ref().unwrap();
        let mut st = Stroke { obj: i, last: p, grab: Vec::new(), grab_m: Vec::new(), grab_hit: h.world, grab_start: p, neighbors: Vec::new() };
        if self.sculpt_obj.is_some() {
            if self.brushes.sculpt == SculptBrush::Grab {
                let cap = |c: Vec3| -> Vec<(u32, Vec3, f32)> {
                    m.verts.iter().enumerate().filter_map(|(k, v)| {
                        let d = (*v - c).length();
                        (d < h.radius).then(|| (k as u32, *v, falloff(d, h.radius)))
                    }).collect()
                };
                st.grab = cap(h.local);
                if self.brushes.symmetry_x && h.local.x.abs() > h.radius * 0.05 {
                    st.grab_m = cap(vec3(-h.local.x, h.local.y, h.local.z));
                }
            } else if self.brushes.sculpt == SculptBrush::Smooth {
                st.neighbors = neighbors(m);
            }
        }
        self.stroke = Some(st);
        self.drag = Drag::Stroke;
        self.dab_at(rv, p);
        true
    }

    fn dab_at(&mut self, rv: &RenderView, p: Vec2) {
        let Some(st) = &self.stroke else { return };
        let i = st.obj;
        if self.sculpt_obj.is_some() && self.brushes.sculpt == SculptBrush::Grab {
            // Move along the view plane through the grabbed point.
            let wpp = rv.wpp(st.grab_hit);
            let d2 = p - st.grab_start;
            let dw = rv.right * d2.x * wpp - rv.up * d2.y * wpp;
            let inv = self.scene.objects[i].matrix().inverse();
            let dl = inv.transform_vector3(dw);
            self.grab_apply(dl);
            return;
        }
        let Some(h) = self.brush_hit(rv, p) else { return };
        let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
        if self.sculpt_obj.is_some() {
            let b = &self.brushes;
            let (brush, strength, invert, sym) = (b.sculpt, b.sculpt_strength, b.invert ^ ctrl, b.symmetry_x);
            let nb = std::mem::take(&mut self.stroke.as_mut().unwrap().neighbors);
            self.sculpt_dab(i, h.local, h.radius, brush, strength, invert, sym, if nb.is_empty() { None } else { Some(&nb) });
            self.stroke.as_mut().unwrap().neighbors = nb;
        } else {
            let b = &self.brushes;
            let (brush, color, strength) = (b.paint, b.color, b.paint_strength);
            self.paint_dab(i, h.local, h.radius, brush, color, strength);
        }
    }

    /// Continues a stroke: dabs spaced along the pointer path.
    pub fn update_stroke(&mut self) {
        let Some(st) = &self.stroke else { return };
        let rv = self.main_render_view();
        let p = self.ptr.pos;
        if self.sculpt_obj.is_some() && self.brushes.sculpt == SculptBrush::Grab {
            self.dab_at(&rv, p);
            return;
        }
        if self.paint_obj.is_some() && self.brushes.paint == PaintBrush::Fill {
            return;
        }
        let radius_px = if self.sculpt_obj.is_some() { self.brushes.sculpt_radius } else { self.brushes.paint_radius } * self.s();
        let spacing = (radius_px * 0.25).max(2.0);
        let mut last = st.last;
        let dist = (p - last).length();
        if dist < spacing {
            return;
        }
        let steps = (dist / spacing).floor() as usize;
        let dir = (p - last) / dist;
        for _ in 0..steps.min(64) {
            last += dir * spacing;
            self.dab_at(&rv, last);
        }
        if let Some(st) = &mut self.stroke {
            st.last = last;
        }
    }

    pub fn end_stroke(&mut self) {
        self.stroke = None;
    }

    /// Catmull-Clark subdivision of the sculpt object's own mesh (more detail to sculpt).
    pub fn sculpt_add_detail(&mut self) -> Result<usize, String> {
        let i = self.brush_obj().or(self.scene.active).ok_or("No object")?;
        let o = &self.scene.objects[i];
        let m = o.mesh.as_ref().ok_or("Not a mesh")?;
        if m.verts.len() > 120_000 {
            return Err("Mesh is already very detailed".into());
        }
        let nm = mesh::catmull_clark(m);
        let n = nm.verts.len();
        self.push_undo();
        let o = &mut self.scene.objects[i];
        o.mesh = Some(nm);
        o.kind = Kind::Mesh;
        o.smooth = true;
        // Subdivision Surface modifiers would multiply the detail again.
        o.modifiers.retain(|s| !matches!(s.modifier, mesh::Modifier::Subsurf { .. }));
        o.touch();
        Ok(n)
    }

    // ------------------------------------------------------------------ drawing

    pub fn draw_brush_cursor(&self, rv: &RenderView) {
        if !self.in_brush_mode() || self.ptr.touch && !matches!(self.drag, Drag::Stroke) {
            return;
        }
        let p = self.ptr.pos;
        if !hit(self.lay.viewport, p) || self.input_layer(p) != 0 || self.over_overlay(p) {
            return;
        }
        let s = self.s();
        let r = if self.sculpt_obj.is_some() { self.brushes.sculpt_radius } else { self.brushes.paint_radius } * s;
        let on = self.brush_hit(rv, p).is_some();
        let col = if self.sculpt_obj.is_some() {
            if self.brushes.invert { hex(0x6fa8ff) } else { hex(0xff8a5c) }
        } else {
            self.brushes.color
        };
        let a = if on { 0.95 } else { 0.4 };
        draw_circle_lines(p.x, p.y, r, 2.5 * s, Color::new(0.0, 0.0, 0.0, 0.5 * a));
        draw_circle_lines(p.x, p.y, r, 1.4 * s, with_alpha(col, a));
        if self.paint_obj.is_some() {
            draw_circle(p.x, p.y, 3.0 * s, with_alpha(col, a));
        }
    }

    /// Properties → Tool tab: brush settings.
    pub fn props_tool(&mut self, x: f32, y: &mut f32, w: f32) {
        let s = self.s();
        let rh = self.row_h();
        let lw = self.label_w(w);
        let fx = x + lw;
        let fw = w - lw;
        let fs = self.fs();
        match self.mode() {
            Mode::Sculpt => {
                self.panel_title(x, y, w, "Brush");
                let bw = (w - 10.0 * s) / 3.0;
                for (k, b) in SculptBrush::ALL.into_iter().enumerate() {
                    let r = Rect::new(x + (k % 3) as f32 * (bw + 5.0 * s), *y + (k / 3) as f32 * (rh + 4.0 * s), bw, rh);
                    if self.button(r, b.label(), self.brushes.sculpt == b) {
                        self.brushes.sculpt = b;
                    }
                }
                *y += 2.0 * (rh + 4.0 * s) + 6.0 * s;
                self.fonts.draw_right("Radius", fx - 8.0 * s, *y + rh / 2.0, fs, Theme::text_dim());
                if let Some(v) = self.field("sc.rad", Rect::new(fx, *y, fw, rh), "", self.brushes.sculpt_radius, 0.5, 5.0, 0, "px", 4.0, 400.0, None) {
                    self.brushes.sculpt_radius = v;
                }
                *y += rh + 2.0 * s;
                self.fonts.draw_right("Strength", fx - 8.0 * s, *y + rh / 2.0, fs, Theme::text_dim());
                if let Some(v) = self.field("sc.str", Rect::new(fx, *y, fw, rh), "", self.brushes.sculpt_strength, 0.005, 0.05, 2, "", 0.0, 1.0, None) {
                    self.brushes.sculpt_strength = v;
                }
                *y += rh + 6.0 * s;
                let hw = (w - 6.0 * s) / 2.0;
                let inv = self.brushes.invert;
                if self.button(Rect::new(x, *y, hw, rh), "Add  +", !inv) {
                    self.brushes.invert = false;
                }
                if self.button(Rect::new(x + hw + 6.0 * s, *y, hw, rh), "Subtract  -", inv) {
                    self.brushes.invert = true;
                }
                *y += rh + 4.0 * s;
                let sym = self.brushes.symmetry_x;
                if self.checkbox(Rect::new(x + 4.0 * s, *y, w, rh), "Mirror X (symmetry)", sym) {
                    self.brushes.symmetry_x = !sym;
                }
                *y += rh + 8.0 * s;
                self.panel_title(x, y, w, "Detail");
                let nv = self.brush_obj().and_then(|i| self.scene.objects[i].mesh.as_ref()).map_or(0, |m| m.verts.len());
                self.fonts.draw(&format!("{} vertices", nv), x + 8.0 * s, *y + rh / 2.0, fs, Theme::text_dim());
                *y += rh;
                if self.button(Rect::new(x, *y, w, rh), "Add Detail (subdivide)", false) {
                    self.act(Action::SculptDetail);
                }
                *y += rh + 8.0 * s;
                self.fonts.draw_fit("Ctrl inverts · [ ] radius · X D I S G F P brushes", x + 4.0 * s, *y + rh / 2.0, fs * 0.85, w - 8.0 * s, Theme::text_dim());
                *y += rh;
            }
            Mode::Paint => {
                self.panel_title(x, y, w, "Brush");
                let bw = (w - 15.0 * s) / 4.0;
                for (k, b) in PaintBrush::ALL.into_iter().enumerate() {
                    let r = Rect::new(x + k as f32 * (bw + 5.0 * s), *y, bw, rh);
                    if self.button(r, b.label(), self.brushes.paint == b) {
                        self.brushes.paint = b;
                    }
                }
                *y += rh + 8.0 * s;
                let c = self.brushes.color;
                if let Some(nc) = self.color_swatch_row(x, y, w, "brush", c) {
                    self.brushes.color = nc;
                }
                self.fonts.draw_right("Radius", fx - 8.0 * s, *y + rh / 2.0, fs, Theme::text_dim());
                if let Some(v) = self.field("pt.rad", Rect::new(fx, *y, fw, rh), "", self.brushes.paint_radius, 0.5, 5.0, 0, "px", 2.0, 400.0, None) {
                    self.brushes.paint_radius = v;
                }
                *y += rh + 2.0 * s;
                self.fonts.draw_right("Strength", fx - 8.0 * s, *y + rh / 2.0, fs, Theme::text_dim());
                if let Some(v) = self.field("pt.str", Rect::new(fx, *y, fw, rh), "", self.brushes.paint_strength, 0.005, 0.05, 2, "", 0.0, 1.0, None) {
                    self.brushes.paint_strength = v;
                }
                *y += rh + 8.0 * s;
                self.panel_title(x, y, w, "Texture");
                let info = self.paint_obj.and_then(|i| self.scene.objects[i].texture.as_ref()).map(|t| format!("{0} x {0} px", t.size)).unwrap_or_default();
                self.fonts.draw(&info, x + 8.0 * s, *y + rh / 2.0, fs, Theme::text_dim());
                *y += rh;
                let bw = (w - 10.0 * s) / 3.0;
                for (k, sz) in [512u32, 1024, 2048].into_iter().enumerate() {
                    if self.button(Rect::new(x + k as f32 * (bw + 5.0 * s), *y, bw, rh), &format!("{sz}"), self.brushes.tex_size == sz) {
                        self.brushes.tex_size = sz;
                    }
                }
                *y += rh + 4.0 * s;
                if self.button(Rect::new(x, *y, w, rh), "New Texture (clears painting)", false) {
                    self.act(Action::NewTexture);
                }
                *y += rh + 4.0 * s;
                if self.button(Rect::new(x, *y, w, rh), "Save Texture as PNG", false) {
                    self.act(Action::SaveTexture);
                }
                *y += rh + 8.0 * s;
            }
            _ => {
                self.fonts.draw_fit("Brush settings appear in Sculpt Mode and Texture Paint.", x + 8.0 * s, *y + rh / 2.0, fs, w - 12.0 * s, Theme::text_dim());
                *y += rh;
            }
        }
    }

    fn panel_title(&mut self, x: f32, y: &mut f32, w: f32, t: &str) {
        let s = self.s();
        let rh = self.row_h();
        round_rect(Rect::new(x, *y, w, rh), 4.0 * s, Theme::panel_head());
        self.fonts.draw(t, x + 10.0 * s, *y + rh / 2.0, self.fs(), Theme::text());
        *y += rh + 6.0 * s;
    }

    /// Writes the active painted texture to `renders/<name>-texture.png`.
    pub fn save_texture_png(&self, i: usize) -> Result<std::path::PathBuf, String> {
        let o = &self.scene.objects[i];
        let t = o.texture.as_ref().ok_or("This object has no painted texture")?;
        let img = image::RgbaImage::from_raw(t.size, t.size, t.pixels.as_ref().clone()).ok_or("bad texture")?;
        let path = crate::files::docs_dir().join("textures").join(format!("{}.png", crate::files::clean_name(&o.name)));
        if let Some(d) = path.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        image::DynamicImage::ImageRgba8(img).save_with_format(&path, image::ImageFormat::Png).map_err(|e| e.to_string())?;
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atlas_in_range() {
        let m = mesh::uv_sphere(16, 8);
        let uv = make_atlas(&m, 512);
        let corners: usize = m.faces.iter().map(|f| f.len()).sum();
        assert_eq!(uv.len(), corners);
        assert!(uv.iter().all(|u| (0.0..=1.0).contains(&u[0]) && (0.0..=1.0).contains(&u[1])));
    }

    #[test]
    fn ray_hits_cube() {
        let m = mesh::cube();
        let t = ray_mesh(&m, vec3(0.0, -5.0, 0.0), Vec3::Y).unwrap();
        assert!((t - 4.0).abs() < 1e-4);
    }

    #[test]
    fn falloff_shape() {
        assert_eq!(falloff(0.0, 1.0), 1.0);
        assert_eq!(falloff(1.0, 1.0), 0.0);
        assert!(falloff(0.5, 1.0) > 0.4);
    }
}
