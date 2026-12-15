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
}

pub struct EditState {
    pub obj: usize,
    /// Vertex selection flags (edges/faces are selected when all their verts are).
    pub sel: Vec<bool>,
    pub mode: SelMode,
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
        self.edit = Some(EditState { obj: ai, sel: vec![true; n], mode: SelMode::Vert });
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
        let Some(e) = &self.edit else {
            self.toast("Enter Edit Mode first (Tab)");
            return;
        };
        let (oi, sel, mode) = (e.obj, e.sel.clone(), e.mode);
        let nsel = sel.iter().filter(|s| **s).count();
        if nsel == 0 && !matches!(op, EditOp::Subdivide | EditOp::Flip) {
            self.toast("Nothing selected");
            return;
        }
        self.push_undo();
        let o = &mut self.scene.objects[oi];
        let Some(m) = o.mesh.as_mut() else { return };
        let (new_sel, msg): (Vec<bool>, String) = match op {
            EditOp::Extrude => {
                let s = mesh::extrude(m, &sel);
                (s, "Extruded - drag the gizmo to move it".into())
            }
            EditOp::Delete => {
                if mode == SelMode::Face {
                    mesh::delete_faces(m, &sel);
                    (vec![false; m.verts.len()], "Deleted faces".into())
                } else {
                    mesh::delete_verts(m, &sel);
                    (vec![false; m.verts.len()], format!("Deleted {} vertices", nsel))
                }
            }
            EditOp::DeleteFaces => {
                mesh::delete_faces(m, &sel);
                (vec![false; m.verts.len()], "Deleted faces".into())
            }
            EditOp::Merge => (mesh::merge_center(m, &sel), "Merged at center".into()),
            EditOp::Fill => {
                if mesh::fill(m, &sel) {
                    (sel.clone(), "Filled".into())
                } else {
                    (sel.clone(), "Select 2 or more vertices to fill".into())
                }
            }
            EditOp::Subdivide => (mesh::subdivide(m, &sel), "Subdivided".into()),
            EditOp::Flip => {
                mesh::flip_normals(m, &sel);
                (sel.clone(), "Flipped normals".into())
            }
        };
        o.touch();
        if let Some(e) = &mut self.edit {
            e.sel = new_sel;
        }
        self.validate_edit();
        if op == EditOp::Extrude {
            self.tool = Tool::Move;
        }
        self.toast(msg);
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
