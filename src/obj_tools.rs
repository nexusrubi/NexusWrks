//! Blender-style object tools: Boolean, Join, Set Origin, Apply Transform and Snap
//! (with the 3D cursor).

use crate::app::*;
use crate::csg::{boolean, BoolOp};
use crate::mesh::{self, MeshData};
use crate::scene::*;
use macroquad::prelude::*;

/// Set Origin choices.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OriginTo {
    Geometry,
    Cursor,
    /// Moves the mesh so the origin sits at its centre (Geometry to Origin).
    GeometryToOrigin,
    /// Origin at the bottom centre (handy for things that stand on the floor).
    Bottom,
}

/// Snap choices (Shift S).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SnapTo {
    CursorToSelected,
    SelectionToCursor,
    CursorToOrigin,
    SelectionToGrid,
}

fn world_mesh(o: &Object) -> Option<MeshData> {
    let mut m = mesh::apply_modifiers(o.mesh.as_ref()?, &o.modifiers);
    let t = o.matrix();
    for v in &mut m.verts {
        *v = t.transform_point3(*v);
    }
    Some(m)
}

fn to_local(m: &mut MeshData, o: &Object) {
    let inv = o.matrix().inverse();
    for v in &mut m.verts {
        *v = inv.transform_point3(*v);
    }
}

impl App {
    fn selected_meshes(&self) -> Vec<usize> {
        (0..self.scene.objects.len()).filter(|&i| self.scene.objects[i].selected && self.scene.objects[i].mesh.is_some()).collect()
    }

    /// Boolean: the active object is cut / joined / intersected by every other
    /// selected mesh object. Cutters are hidden afterwards (like Blender's Bool Tool).
    pub fn boolean_op(&mut self, op: BoolOp) -> Result<String, String> {
        let target = self.scene.active.filter(|&i| self.scene.objects.get(i).map_or(false, |o| o.mesh.is_some())).ok_or("make a mesh object active (the one to cut)")?;
        let cutters: Vec<usize> = self.selected_meshes().into_iter().filter(|&i| i != target).collect();
        if cutters.is_empty() {
            return Err("select the cutter objects too (Shift click), then the target last".into());
        }
        let mut acc = world_mesh(&self.scene.objects[target]).unwrap();
        for &c in &cutters {
            let cm = world_mesh(&self.scene.objects[c]).unwrap();
            acc = boolean(&acc, &cm, op)?;
        }
        if acc.faces.is_empty() && op != BoolOp::Difference {
            return Err("the shapes don't overlap".into());
        }
        self.push_undo();
        self.edit = None;
        let o = &mut self.scene.objects[target];
        to_local(&mut acc, o);
        o.mesh = Some(acc);
        o.modifiers.clear();
        o.kind = Kind::Mesh;
        o.texture = None;
        o.touch();
        for &c in &cutters {
            self.scene.objects[c].visible = false;
            self.scene.objects[c].selected = false;
        }
        let name = self.scene.objects[target].name.clone();
        Ok(format!("Boolean {} on {name} ({} cutter{} hidden - Alt H shows them)", op.label(), cutters.len(), if cutters.len() == 1 { "" } else { "s" }))
    }

    /// Join (Ctrl J): every selected mesh goes into the active one.
    pub fn join_objects(&mut self) -> Result<String, String> {
        let target = self.scene.active.filter(|&i| self.scene.objects.get(i).map_or(false, |o| o.mesh.is_some())).ok_or("make a mesh object active")?;
        let others: Vec<usize> = self.selected_meshes().into_iter().filter(|&i| i != target).collect();
        if others.is_empty() {
            return Err("select two or more mesh objects to join".into());
        }
        self.push_undo();
        self.edit = None;
        let inv = self.scene.objects[target].matrix().inverse();
        let mut base = mesh::apply_modifiers(self.scene.objects[target].mesh.as_ref().unwrap(), &self.scene.objects[target].modifiers);
        let mut lost_tex = self.scene.objects[target].texture.is_some();
        for &i in &others {
            let mut m = world_mesh(&self.scene.objects[i]).unwrap();
            for v in &mut m.verts {
                *v = inv.transform_point3(*v);
            }
            base.append(&m);
            lost_tex |= self.scene.objects[i].texture.is_some();
        }
        let o = &mut self.scene.objects[target];
        o.mesh = Some(base);
        o.modifiers.clear();
        o.kind = Kind::Mesh;
        o.texture = None;
        o.touch();
        let tname = self.scene.objects[target].name.clone();
        let mut k = 0;
        self.scene.objects.retain(|_| {
            k += 1;
            !others.contains(&(k - 1))
        });
        self.scene.active = self.scene.objects.iter().position(|o| o.name == tname);
        let n = others.len();
        Ok(format!("Joined {} object{}{}", n + 1, if n == 0 { "" } else { "s" }, if lost_tex { " (painted pictures were removed)" } else { "" }))
    }

    /// Set Origin for the selected mesh objects.
    pub fn set_origin(&mut self, to: OriginTo) -> Result<String, String> {
        let ids = self.selected_meshes();
        if ids.is_empty() {
            return Err("select a mesh object".into());
        }
        self.push_undo();
        self.edit = None;
        let cursor = self.cursor3d;
        for i in ids {
            let o = &mut self.scene.objects[i];
            let m = o.mesh.as_ref().unwrap();
            let (lo, hi) = m.bounds();
            let local_new = match to {
                OriginTo::Geometry | OriginTo::GeometryToOrigin => (lo + hi) * 0.5,
                OriginTo::Bottom => vec3((lo.x + hi.x) * 0.5, (lo.y + hi.y) * 0.5, lo.z),
                OriginTo::Cursor => o.matrix().inverse().transform_point3(cursor),
            };
            let m = o.mesh.as_mut().unwrap();
            for v in &mut m.verts {
                *v -= local_new;
            }
            if to != OriginTo::GeometryToOrigin {
                // Keep the mesh where it is: move the object by the same amount.
                o.pos += o.rotation() * (local_new * o.scale);
            }
            o.kind = Kind::Mesh;
            o.texture = None;
            o.touch();
        }
        Ok(match to {
            OriginTo::Geometry => "Origin set to geometry",
            OriginTo::Cursor => "Origin set to the 3D cursor",
            OriginTo::GeometryToOrigin => "Geometry moved to the origin",
            OriginTo::Bottom => "Origin set to the bottom",
        }
        .into())
    }

    /// Apply Transform (Ctrl A): bakes location / rotation / scale into the mesh.
    pub fn apply_xform(&mut self, loc: bool, rot: bool, scale: bool) -> Result<String, String> {
        let ids = self.selected_meshes();
        if ids.is_empty() {
            return Err("select a mesh object".into());
        }
        self.push_undo();
        self.edit = None;
        for i in ids {
            let o = &mut self.scene.objects[i];
            // Keep the world shape: new local = (kept transform)^-1 * full transform * old local.
            let full = Mat4::from_scale_rotation_translation(o.scale, o.rotation(), o.pos);
            if scale {
                o.scale = Vec3::ONE;
            }
            if rot {
                o.rot = Vec3::ZERO;
            }
            if loc {
                o.pos = Vec3::ZERO;
            }
            let kept = Mat4::from_scale_rotation_translation(o.scale, o.rotation(), o.pos);
            let to_new = kept.inverse() * full;
            let m = o.mesh.as_mut().unwrap();
            for v in &mut m.verts {
                *v = to_new.transform_point3(*v);
            }
            o.kind = Kind::Mesh;
            o.texture = None;
            o.touch();
        }
        let what: Vec<&str> = [(loc, "location"), (rot, "rotation"), (scale, "scale")].iter().filter(|x| x.0).map(|x| x.1).collect();
        Ok(format!("Applied {}", what.join(", ")))
    }

    /// Snap (Shift S).
    pub fn snap(&mut self, to: SnapTo) -> Result<String, String> {
        match to {
            SnapTo::CursorToOrigin => {
                self.cursor3d = Vec3::ZERO;
                Ok("3D cursor at the world origin".into())
            }
            SnapTo::CursorToSelected => {
                let c = if self.in_edit() {
                    self.edit_sel_center()
                } else {
                    let sel: Vec<Vec3> = self.scene.objects.iter().filter(|o| o.selected).map(|o| o.pos).collect();
                    (!sel.is_empty()).then(|| sel.iter().sum::<Vec3>() / sel.len() as f32)
                };
                let c = c.ok_or("select something first")?;
                self.cursor3d = c;
                Ok("3D cursor moved to the selection".into())
            }
            SnapTo::SelectionToCursor => {
                let cur = self.cursor3d;
                if self.in_edit() {
                    let c = self.edit_sel_center().ok_or("select vertices first")?;
                    self.push_undo();
                    let e = self.edit.as_ref().unwrap();
                    let (oi, sel) = (e.obj, e.sel.clone());
                    let o = &mut self.scene.objects[oi];
                    let inv = o.matrix().inverse();
                    let d = inv.transform_point3(cur) - inv.transform_point3(c);
                    let m = o.mesh.as_mut().unwrap();
                    for (i, v) in m.verts.iter_mut().enumerate() {
                        if sel.get(i).copied().unwrap_or(false) {
                            *v += d;
                        }
                    }
                    o.touch();
                } else {
                    if !self.scene.objects.iter().any(|o| o.selected) {
                        return Err("select an object first".into());
                    }
                    self.push_undo();
                    for o in self.scene.objects.iter_mut().filter(|o| o.selected) {
                        o.pos = cur;
                        o.touch();
                    }
                }
                Ok("Selection moved to the 3D cursor".into())
            }
            SnapTo::SelectionToGrid => {
                self.push_undo();
                let g = 0.5;
                for o in self.scene.objects.iter_mut().filter(|o| o.selected) {
                    o.pos = (o.pos / g).round() * g;
                    o.touch();
                }
                Ok("Selection snapped to the grid".into())
            }
        }
    }

    pub fn obj_tool_result(&mut self, r: Result<String, String>) {
        match r {
            Ok(m) => self.toast(m),
            Err(e) => self.toast(format!("Can't: {e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn apply_transform_math() {
        use macroquad::prelude::*;
        // Rotation applied: the mesh point should stay where it is in the world.
        let s = vec3(2.0, 1.0, 1.0);
        let r = Quat::from_rotation_z(0.7);
        let t = vec3(1.0, 2.0, 3.0);
        let p = vec3(0.3, -0.5, 0.9);
        let world = Mat4::from_scale_rotation_translation(s, r, t).transform_point3(p);
        let baked = r * (p * s) + t;
        assert!(world.distance(baked) < 1e-5);
    }
}
