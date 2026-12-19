//! Edit Mode: vertex / edge / face selection and mesh editing tools.

use crate::app::*;
use crate::gfx::*;
use crate::mesh;
use crate::scene::*;
use macroquad::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SelMode {
    Vert,
    Edge,
    Face,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EditOp {
    Extrude,
    Delete,
    DeleteFaces,
    Merge,
    Fill,
    Subdivide,
    Flip,
    Inset,
    InsetIndividual,
    Bevel,
    LoopCut,
    Bridge,
    Spin,
    Poke,
    Duplicate,
    Separate,
    MergeDistance,
    DissolveFaces,
    DissolveVerts,
    Triangulate,
    TrisToQuads,
    RecalcNormals,
    SmoothVerts,
    Randomize,
    SelectLinked,
    SelectLoop,
    SelectMore,
    SelectLess,
}

impl EditOp {
    pub const ALL: [(EditOp, &'static str); 30] = [
        (EditOp::Extrude, "extrude"),
        (EditOp::Delete, "delete"),
        (EditOp::DeleteFaces, "delete_faces"),
        (EditOp::Merge, "merge"),
        (EditOp::Fill, "fill"),
        (EditOp::Subdivide, "subdivide"),
        (EditOp::Flip, "flip"),
        (EditOp::Inset, "inset"),
        (EditOp::InsetIndividual, "inset_individual"),
        (EditOp::Bevel, "bevel"),
        (EditOp::LoopCut, "loop_cut"),
        (EditOp::Bridge, "bridge"),
        (EditOp::Spin, "spin"),
        (EditOp::Poke, "poke"),
        (EditOp::Duplicate, "duplicate"),
        (EditOp::Separate, "separate"),
        (EditOp::MergeDistance, "merge_by_distance"),
        (EditOp::DissolveFaces, "dissolve_faces"),
        (EditOp::DissolveVerts, "dissolve_verts"),
        (EditOp::Triangulate, "triangulate"),
        (EditOp::TrisToQuads, "tris_to_quads"),
        (EditOp::RecalcNormals, "recalc_normals"),
        (EditOp::SmoothVerts, "smooth"),
        (EditOp::Randomize, "randomize"),
        (EditOp::SelectLinked, "select_linked"),
        (EditOp::SelectLoop, "select_loop"),
        (EditOp::SelectMore, "select_more"),
        (EditOp::SelectLess, "select_less"),
        (EditOp::Subdivide, "subdiv"),
        (EditOp::Flip, "flip_normals"),
    ];

    pub fn parse(s: &str) -> Option<EditOp> {
        let n = s.to_ascii_lowercase().replace([' ', '-'], "_");
        let n = match n.as_str() {
            "loopcut" | "loop" | "cut" => "loop_cut",
            "chamfer" | "round" => "bevel",
            "dup" | "copy" => "duplicate",
            "lathe" | "screw" | "revolve" => "spin",
            "weld" | "remove_doubles" | "merge_distance" => "merge_by_distance",
            "dissolve" => "dissolve_faces",
            "quads" => "tris_to_quads",
            "tris" => "triangulate",
            "normals" | "recalculate_normals" | "fix_normals" => "recalc_normals",
            "linked" => "select_linked",
            "grow" => "select_more",
            "shrink" => "select_less",
            "noise" | "jitter" => "randomize",
            other => other,
        };
        EditOp::ALL.iter().find(|(_, k)| *k == n).map(|(o, _)| *o)
    }

    pub fn label(self) -> &'static str {
        match self {
            EditOp::Extrude => "Extrude",
            EditOp::Delete => "Delete",
            EditOp::DeleteFaces => "Delete Faces",
            EditOp::Merge => "Merge at Center",
            EditOp::Fill => "Fill",
            EditOp::Subdivide => "Subdivide",
            EditOp::Flip => "Flip Normals",
            EditOp::Inset => "Inset Faces",
            EditOp::InsetIndividual => "Inset Individual",
            EditOp::Bevel => "Bevel",
            EditOp::LoopCut => "Loop Cut",
            EditOp::Bridge => "Bridge Edge Loops",
            EditOp::Spin => "Spin",
            EditOp::Poke => "Poke Faces",
            EditOp::Duplicate => "Duplicate",
            EditOp::Separate => "Separate",
            EditOp::MergeDistance => "Merge by Distance",
            EditOp::DissolveFaces => "Dissolve Faces",
            EditOp::DissolveVerts => "Dissolve Vertices",
            EditOp::Triangulate => "Triangulate",
            EditOp::TrisToQuads => "Tris to Quads",
            EditOp::RecalcNormals => "Recalculate Normals",
            EditOp::SmoothVerts => "Smooth Vertices",
            EditOp::Randomize => "Randomize",
            EditOp::SelectLinked => "Select Linked",
            EditOp::SelectLoop => "Select Loop",
            EditOp::SelectMore => "Select More",
            EditOp::SelectLess => "Select Less",
        }
    }

    /// The settings the Adjust Last Operation panel shows: (amount name, count name).
    pub fn params(self) -> (Option<&'static str>, Option<&'static str>) {
        match self {
            EditOp::Inset | EditOp::InsetIndividual => (Some("Thickness"), None),
            EditOp::Bevel => (Some("Width"), None),
            EditOp::LoopCut => (None, Some("Cuts")),
            EditOp::Spin => (Some("Angle"), Some("Steps")),
            EditOp::SmoothVerts => (Some("Factor"), Some("Repeat")),
            EditOp::Randomize => (Some("Amount"), None),
            EditOp::MergeDistance => (Some("Distance"), None),
            EditOp::Subdivide => (None, Some("Cuts")),
            _ => (None, None),
        }
    }

    fn selection_only(self) -> bool {
        matches!(self, EditOp::SelectLinked | EditOp::SelectLoop | EditOp::SelectMore | EditOp::SelectLess)
    }

    fn works_on_all(self) -> bool {
        matches!(self, EditOp::Subdivide | EditOp::Flip | EditOp::Triangulate | EditOp::TrisToQuads | EditOp::RecalcNormals | EditOp::MergeDistance)
    }
}

/// What Adjust Last Operation re-runs: the mesh and selection before the operation.
pub struct LastOp {
    pub op: EditOp,
    pub amount: f32,
    pub count: u32,
    pub base: mesh::MeshData,
    pub sel: Vec<bool>,
    pub center: Vec3,
}

pub struct EditState {
    pub obj: usize,
    /// Vertex selection flags (edges/faces are selected when all their verts are).
    pub sel: Vec<bool>,
    pub mode: SelMode,
    pub last: Option<LastOp>,
}

/// Default amount for an operation, scaled to the mesh size.
pub fn default_params(op: EditOp, m: &mesh::MeshData) -> (f32, u32) {
    let (lo, hi) = m.bounds();
    let size = (hi - lo).length().max(0.01);
    match op {
        EditOp::Inset | EditOp::InsetIndividual => (size * 0.04, 0),
        EditOp::Bevel => (size * 0.03, 0),
        EditOp::LoopCut => (0.0, 1),
        EditOp::Spin => (360.0, 12),
        EditOp::SmoothVerts => (0.5, 2),
        EditOp::Randomize => (size * 0.02, 1),
        EditOp::MergeDistance => (0.001, 0),
        EditOp::Subdivide => (0.0, 1),
        _ => (0.0, 0),
    }
}

/// Runs one mesh operation; returns the new selection and a message.
pub fn run_op(m: &mut mesh::MeshData, op: EditOp, sel: &[bool], mode: SelMode, amount: f32, count: u32, center: Vec3) -> (Vec<bool>, String) {
    use crate::modeling as md;
    let nsel = sel.iter().filter(|s| **s).count();
    match op {
        EditOp::Extrude => (mesh::extrude(m, sel), "Extruded - drag the gizmo to move it".into()),
        EditOp::Delete => {
            if mode == SelMode::Face {
                mesh::delete_faces(m, sel);
                (vec![false; m.verts.len()], "Deleted faces".into())
            } else {
                mesh::delete_verts(m, sel);
                (vec![false; m.verts.len()], format!("Deleted {} vertices", nsel))
            }
        }
        EditOp::DeleteFaces => {
            mesh::delete_faces(m, sel);
            (vec![false; m.verts.len()], "Deleted faces".into())
        }
        EditOp::Merge => (mesh::merge_center(m, sel), "Merged at center".into()),
        EditOp::Fill => {
            if mesh::fill(m, sel) {
                (sel.to_vec(), "Filled".into())
            } else {
                (sel.to_vec(), "Select 2 or more vertices to fill".into())
            }
        }
        EditOp::Subdivide => {
            let mut s = sel.to_vec();
            for _ in 0..count.clamp(1, 3) {
                if m.faces.len() > 60_000 {
                    break;
                }
                s = mesh::subdivide(m, &s);
            }
            (s, "Subdivided".into())
        }
        EditOp::Flip => {
            mesh::flip_normals(m, sel);
            (sel.to_vec(), "Flipped normals".into())
        }
        EditOp::Inset | EditOp::InsetIndividual => {
            if md::sel_faces(m, sel).is_empty() {
                return (sel.to_vec(), "Select faces to inset (3 = face mode)".into());
            }
            (md::inset(m, sel, amount, op == EditOp::InsetIndividual), format!("Inset {:.3} m - press E to extrude it", amount))
        }
        EditOp::Bevel => {
            if md::sel_edges(m, sel).is_empty() {
                return (sel.to_vec(), "Select edges to bevel".into());
            }
            (md::bevel_selected(m, sel, amount), format!("Bevel {:.3} m", amount))
        }
        EditOp::LoopCut => match md::first_sel_edge(m, sel) {
            Some((a, b)) => {
                let s = md::loop_cut(m, a, b, count);
                if s.iter().any(|x| *x) {
                    (s, format!("Loop cut x{} - drag the gizmo to slide it", count))
                } else {
                    (sel.to_vec(), "Loop cut needs quads next to the selected edge".into())
                }
            }
            None => (sel.to_vec(), "Select an edge to cut across".into()),
        },
        EditOp::Bridge => match md::bridge(m, sel) {
            Ok(s) => (s, "Bridged edge loops".into()),
            Err(e) => (sel.to_vec(), e),
        },
        EditOp::Spin => (md::spin(m, sel, center, Vec3::Z, amount, count), format!("Spin {:.0}° in {} steps around the 3D cursor", amount, count)),
        EditOp::Poke => (md::poke(m, sel), "Poked faces".into()),
        EditOp::Duplicate => (md::duplicate(m, sel), "Duplicated - drag the gizmo to move it".into()),
        EditOp::Separate => (vec![false; m.verts.len()], String::new()),
        EditOp::MergeDistance => {
            let n = md::merge_by_distance(m, sel, amount);
            (vec![false; m.verts.len()], format!("Removed {n} vertices"))
        }
        EditOp::DissolveFaces => {
            let n = md::dissolve_faces(m, sel);
            (vec![false; m.verts.len()], if n > 0 { format!("Dissolved into {n} face(s)") } else { "Select touching faces to dissolve".into() })
        }
        EditOp::DissolveVerts => {
            let n = md::dissolve_verts(m, sel);
            (vec![false; m.verts.len()], format!("Dissolved {n} vertices"))
        }
        EditOp::Triangulate => {
            let n = md::triangulate(m, sel);
            (vec![false; m.verts.len()], format!("Triangulated {n} faces"))
        }
        EditOp::TrisToQuads => {
            let n = md::tris_to_quads(m, sel);
            (vec![false; m.verts.len()], format!("Made {n} quads"))
        }
        EditOp::RecalcNormals => {
            md::recalc_normals(m);
            (sel.to_vec(), "Normals point outside".into())
        }
        EditOp::SmoothVerts => {
            md::smooth_verts(m, sel, amount, count);
            (sel.to_vec(), "Smoothed".into())
        }
        EditOp::Randomize => {
            md::randomize(m, sel, amount, count);
            (sel.to_vec(), "Randomized".into())
        }
        EditOp::SelectLinked => (md::select_linked(m, sel), "Selected linked".into()),
        EditOp::SelectMore => (md::select_more(m, sel, true), "Selection grown".into()),
        EditOp::SelectLess => (md::select_more(m, sel, false), "Selection shrunk".into()),
        EditOp::SelectLoop => match md::first_sel_edge(m, sel) {
            Some((a, b)) => {
                let ids = md::edge_loop(m, a, b);
                let mut s = vec![false; m.verts.len()];
                for i in ids {
                    s[i as usize] = true;
                }
                (s, "Selected edge loop".into())
            }
            None => (sel.to_vec(), "Select an edge first".into()),
        },
    }
}

impl App {
    pub fn in_edit(&self) -> bool {
        self.edit.is_some()
    }

    pub fn toggle_edit(&mut self) {
        if self.edit.is_some() {
            self.edit = None;
            self.toast("Object Mode");
            return;
        }
        let Some(ai) = self.scene.active else {
            self.toast("Select a mesh object to edit");
            return;
        };
        let Some(o) = self.scene.objects.get(ai) else { return };
        if o.mesh.is_none() || !o.visible {
            self.toast("Only visible mesh objects can be edited");
            return;
        }
        let n = o.mesh.as_ref().unwrap().verts.len();
        self.scene.deselect_all();
        self.scene.objects[ai].selected = true;
        self.edit = Some(EditState { obj: ai, sel: vec![true; n], mode: SelMode::Vert, last: None });
        self.toast("Edit Mode");
    }

    /// Keeps the edit state valid after undo/redo or other scene changes.
    pub fn validate_edit(&mut self) {
        let Some(e) = &mut self.edit else { return };
        match self.scene.objects.get(e.obj).and_then(|o| o.mesh.as_ref()) {
            Some(m) => e.sel.resize(m.verts.len(), false),
            None => self.edit = None,
        }
    }

    pub fn edit_mesh(&self) -> Option<(&Object, &mesh::MeshData, &EditState)> {
        let e = self.edit.as_ref()?;
        let o = self.scene.objects.get(e.obj)?;
        Some((o, o.mesh.as_ref()?, e))
    }

    /// World-space median of the selected vertices.
    pub fn edit_sel_center(&self) -> Option<Vec3> {
        let (o, m, e) = self.edit_mesh()?;
        let mat = o.matrix();
        let mut sum = Vec3::ZERO;
        let mut n = 0;
        for (i, v) in m.verts.iter().enumerate() {
            if e.sel.get(i).copied().unwrap_or(false) {
                sum += mat.transform_point3(*v);
                n += 1;
            }
        }
        if n == 0 {
            None
        } else {
            Some(sum / n as f32)
        }
    }

    pub fn edit_sel_count(&self) -> (usize, usize) {
        match self.edit_mesh() {
            Some((_, m, e)) => (e.sel.iter().filter(|s| **s).count(), m.verts.len()),
            None => (0, 0),
        }
    }

    /// Which vertices are on a camera-facing face (cheap occlusion for drawing/picking).
    fn visible_verts(&self, rv: &RenderView, o: &Object, m: &mesh::MeshData) -> Vec<bool> {
        let mat = o.matrix();
        let wp: Vec<Vec3> = m.verts.iter().map(|v| mat.transform_point3(*v)).collect();
        if self.shading == Shading::Wire {
            return vec![true; wp.len()];
        }
        let mut vis = vec![false; wp.len()];
        let mut has_face = vec![false; wp.len()];
        for f in &m.faces {
            let mut n = Vec3::ZERO;
            for i in 0..f.len() {
                let a = wp[f[i] as usize];
                let b = wp[f[(i + 1) % f.len()] as usize];
                n += a.cross(b);
            }
            let c = f.iter().map(|&i| wp[i as usize]).sum::<Vec3>() / f.len() as f32;
            let front = n.dot(-rv.view_dir_at(c)) > -1e-6;
            for &i in f {
                has_face[i as usize] = true;
                if front {
                    vis[i as usize] = true;
                }
            }
        }
        for i in 0..vis.len() {
            if !has_face[i] {
                vis[i] = true;
            }
        }
        vis
    }

    pub fn edit_pick(&mut self, rv: &RenderView, p: Vec2, shift: bool) {
        let Some((o, m, e)) = self.edit_mesh() else { return };
        let mat = o.matrix();
        let vis = self.visible_verts(rv, o, m);
        let tol = if self.ptr.touch { 22.0 } else { 12.0 } * self.s();
        let proj: Vec<Option<Vec2>> = m.verts.iter().map(|v| rv.project(mat.transform_point3(*v))).collect();
        let mut hit: Vec<u32> = Vec::new();
        match e.mode {
            SelMode::Vert => {
                let mut best = (tol, None);
                for (i, sp) in proj.iter().enumerate() {
                    if let Some(sp) = sp {
                        let d = (*sp - p).length();
                        if vis[i] && d < best.0 {
                            best = (d, Some(i as u32));
                        }
                    }
                }
                if let Some(i) = best.1 {
                    hit.push(i);
                }
            }
            SelMode::Edge => {
                let mut best = (tol * 0.8, None);
                for ed in m.all_edges() {
                    let (a, b) = (ed[0] as usize, ed[1] as usize);
                    if !(vis[a] || vis[b]) {
                        continue;
                    }
                    if let (Some(sa), Some(sb)) = (proj[a], proj[b]) {
                        let d = seg_dist(p, sa, sb);
                        if d < best.0 {
                            best = (d, Some(ed));
                        }
                    }
                }
                if let Some(ed) = best.1 {
                    hit.extend_from_slice(&ed);
                }
            }
            SelMode::Face => {
                let (ro, rd) = rv.ray(p);
                let wp: Vec<Vec3> = m.verts.iter().map(|v| mat.transform_point3(*v)).collect();
                let mut best: Option<(f32, usize)> = None;
                for (fi, f) in m.faces.iter().enumerate() {
                    for k in 1..f.len().saturating_sub(1) {
                        if let Some(t) = ray_tri(ro, rd, wp[f[0] as usize], wp[f[k] as usize], wp[f[k + 1] as usize]) {
                            if best.map_or(true, |(bt, _)| t < bt) {
                                best = Some((t, fi));
                            }
                        }
                    }
                }
                if let Some((_, fi)) = best {
                    hit.extend_from_slice(&m.faces[fi]);
                }
            }
        }
        // Alt click: the whole edge loop through the picked edge.
        if hit.len() == 2 && (is_key_down(KeyCode::LeftAlt) || is_key_down(KeyCode::RightAlt)) {
            let lp = crate::modeling::edge_loop(m, hit[0], hit[1]);
            hit = lp;
        }
        let e = self.edit.as_mut().unwrap();
        if hit.is_empty() {
            if !shift {
                e.sel.iter_mut().for_each(|s| *s = false);
            }
            return;
        }
        if shift {
            let all_on = hit.iter().all(|&i| e.sel[i as usize]);
            for &i in &hit {
                e.sel[i as usize] = !all_on;
            }
        } else {
            e.sel.iter_mut().for_each(|s| *s = false);
            for &i in &hit {
                e.sel[i as usize] = true;
            }
        }
    }

    pub fn edit_select(&mut self, how: Action) {
        if let Some(e) = &mut self.edit {
            match how {
                Action::SelAll => {
                    let all = e.sel.iter().all(|s| *s);
                    e.sel.iter_mut().for_each(|s| *s = !all);
                }
                Action::SelNone => e.sel.iter_mut().for_each(|s| *s = false),
                Action::SelInvert => e.sel.iter_mut().for_each(|s| *s = !*s),
                _ => {}
            }
        }
    }

    pub fn edit_op(&mut self, op: EditOp) {
        let Some((_, m, _)) = self.edit_mesh() else {
            self.toast("Enter Edit Mode first (Tab)");
            return;
        };
        let (a, n) = default_params(op, m);
        self.edit_op_with(op, a, n);
    }

    /// Runs an edit operation with its settings (amount, count).
    pub fn edit_op_with(&mut self, op: EditOp, amount: f32, count: u32) {
        let Some(e) = &self.edit else {
            self.toast("Enter Edit Mode first (Tab)");
            return;
        };
        let (oi, sel, mode) = (e.obj, e.sel.clone(), e.mode);
        let nsel = sel.iter().filter(|s| **s).count();
        if nsel == 0 && !op.works_on_all() {
            self.toast("Nothing selected");
            return;
        }
        let center = self.scene.objects[oi].matrix().inverse().transform_point3(self.cursor3d);
        if op.selection_only() {
            let m = self.scene.objects[oi].mesh.as_ref().unwrap();
            let mut mm = m.clone();
            let (s, msg) = run_op(&mut mm, op, &sel, mode, amount, count, center);
            if let Some(e) = &mut self.edit {
                e.sel = s;
            }
            return self.toast(msg);
        }
        self.push_undo();
        if op == EditOp::Separate {
            return self.edit_separate(oi, &sel);
        }
        let o = &mut self.scene.objects[oi];
        let Some(m) = o.mesh.as_mut() else { return };
        let base = m.clone();
        let (new_sel, msg) = run_op(m, op, &sel, mode, amount, count, center);
        o.touch();
        if let Some(e) = &mut self.edit {
            e.sel = new_sel;
            e.last = (op.params() != (None, None)).then(|| LastOp { op, amount, count, base, sel, center });
        }
        self.validate_edit();
        if matches!(op, EditOp::Extrude | EditOp::Duplicate) {
            self.tool = Tool::Move;
        }
        self.toast(msg);
    }

    /// Adjust Last Operation: runs the last operation again from where it started.
    pub fn adjust_last(&mut self, amount: f32, count: u32) {
        let Some(e) = &mut self.edit else { return };
        let Some(last) = &mut e.last else { return };
        last.amount = amount;
        last.count = count;
        let (op, base, sel, center) = (last.op, last.base.clone(), last.sel.clone(), last.center);
        let (oi, mode) = (e.obj, e.mode);
        let Some(o) = self.scene.objects.get_mut(oi) else { return };
        let mut m = base;
        let (s, _) = run_op(&mut m, op, &sel, mode, amount, count, center);
        o.mesh = Some(m);
        o.touch();
        if let Some(e) = &mut self.edit {
            e.sel = s;
        }
        self.validate_edit();
    }

    /// P: moves the selected faces into a new object.
    fn edit_separate(&mut self, oi: usize, sel: &[bool]) {
        let o = &mut self.scene.objects[oi];
        let Some(m) = o.mesh.as_mut() else { return };
        let Some(part) = crate::modeling::separate(m, sel) else {
            self.undo.pop();
            return self.toast("Select faces to separate");
        };
        o.touch();
        let mut no = o.clone();
        no.name = self.scene.unique_name(&format!("{}.001", self.scene.objects[oi].name));
        no.mesh = Some(part);
        no.texture = None;
        no.keys.clear();
        no.selected = false;
        no.touch();
        self.scene.objects.push(no);
        if let Some(e) = &mut self.edit {
            e.sel = vec![false; self.scene.objects[oi].mesh.as_ref().map_or(0, |m| m.verts.len())];
            e.last = None;
        }
        self.validate_edit();
        self.toast("Separated into a new object");
    }

    // ------------------------------------------------------------------ drawing

    pub fn draw_edit_3d(&self, rv: &RenderView, batch: &mut Batch, o: &Object) {
        let Some((_, m, e)) = self.edit_mesh() else { return };
        let mat = o.matrix();
        let wp: Vec<Vec3> = m.verts.iter().map(|v| mat.transform_point3(*v)).collect();
        let sel = |i: u32| e.sel.get(i as usize).copied().unwrap_or(false);
        // Selected faces: translucent orange, pulled slightly toward the camera.
        let tint = Color::new(1.0, 0.55, 0.1, 0.28);
        for f in &m.faces {
            if f.iter().all(|&i| sel(i)) {
                let pull = |p: Vec3| p - rv.view_dir_at(p) * rv.wpp(p) * 2.0;
                for k in 1..f.len() - 1 {
                    batch.tri(pull(wp[f[0] as usize]), pull(wp[f[k] as usize]), pull(wp[f[k + 1] as usize]), tint);
                }
            }
        }
        batch.flush();
        let mut normal_e = Vec::new();
        let mut sel_e = Vec::new();
        for ed in m.all_edges() {
            let seg = (wp[ed[0] as usize], wp[ed[1] as usize]);
            if sel(ed[0]) && sel(ed[1]) {
                sel_e.push(seg);
            } else {
                normal_e.push(seg);
            }
        }
        self.ribbons(batch, rv, &normal_e, 1.2, Color::new(0.0, 0.0, 0.0, 0.85));
        self.ribbons(batch, rv, &sel_e, 1.8, hex(0xffa030));
        batch.flush();
    }

    pub fn draw_edit_2d(&self, rv: &RenderView) {
        let Some((o, m, e)) = self.edit_mesh() else { return };
        let mat = o.matrix();
        let vis = self.visible_verts(rv, o, m);
        let s = self.s();
        let r = if self.ptr.touch || self.mobile { 3.2 } else { 2.5 } * s;
        if e.mode == SelMode::Vert || m.verts.len() < 2000 {
            for (i, v) in m.verts.iter().enumerate() {
                if !vis[i] {
                    continue;
                }
                if let Some(p) = rv.project(mat.transform_point3(*v)) {
                    if e.sel[i] {
                        draw_circle(p.x, p.y, r * 1.2, hex(0xffa030));
                    } else if e.mode == SelMode::Vert {
                        draw_circle(p.x, p.y, r, BLACK);
                    }
                }
            }
        }
        if e.mode == SelMode::Face {
            // Face dots make faces easy to tap on a phone.
            for f in &m.faces {
                let c = mat.transform_point3(m.face_center(f));
                if f.iter().all(|&i| vis[i as usize]) {
                    if let Some(p) = rv.project(c) {
                        let on = f.iter().all(|&i| e.sel[i as usize]);
                        draw_rectangle(p.x - r * 0.7, p.y - r * 0.7, r * 1.4, r * 1.4, if on { hex(0xffa030) } else { Color::new(0.0, 0.0, 0.0, 0.7) });
                    }
                }
            }
        }
    }
}
