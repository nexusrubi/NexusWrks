//! Blender-style UI: top bar, viewport header/toolbar/navigation gizmo, outliner,
//! properties editor, timeline, status bar, menus and modal screens.

use crate::app::*;
use crate::anim::AnimView;
use crate::edit::{EditOp, SelMode};
use crate::physics::Part;
use crate::scene::Interp;
use crate::sculpt::{Mode, PaintBrush, SculptBrush};
use crate::gfx::*;
use crate::scene::*;
use macroquad::prelude::*;

const PALETTE: [u32; 16] = [
    0xcccccc, 0x808080, 0x2a2a2a, 0xffffff, 0xe8743b, 0xf5c242, 0x8bdc00, 0x2bb673,
    0x3d8bfd, 0x2f4fd6, 0x8a4fff, 0xd94fbf, 0xe03c50, 0x8b5a2b, 0x6b6f78, 0x40c4d8,
];

fn fmt_num(v: f32, decimals: usize) -> String {
    let s = format!("{:.*}", decimals, v);
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s };
    if s == "-0" { "0".to_string() } else { s }
}

impl App {
    pub fn fs(&self) -> f32 {
        12.5 * self.s()
    }

    /// Height of the 3D view's own header (none in the phone layout: it's in the top bar).
    pub fn vp_head(&self) -> f32 {
        if self.lay.phone {
            0.0
        } else {
            30.0 * self.s()
        }
    }

    // ------------------------------------------------------------------ widgets

    pub fn button(&mut self, r: Rect, label: &str, active: bool) -> bool {
        let s = self.s();
        let col = if active {
            Theme::accent()
        } else if self.hover(r) {
            Theme::widget_hover()
        } else {
            Theme::widget()
        };
        round_rect(r, 4.0 * s, col);
        let fs = self.fs();
        let max_w = r.w - 8.0 * s;
        let w = self.fonts.width(label, fs).min(max_w);
        self.fonts.draw_fit(label, r.x + (r.w - w) / 2.0, r.y + r.h / 2.0, fs, max_w, if active { Theme::on_accent() } else { Theme::text() });
        self.click(r)
    }

    /// Flat text button (menu bar style).
    pub fn text_button(&mut self, r: Rect, label: &str, open: bool) -> bool {
        let s = self.s();
        if open || self.hover(r) {
            round_rect(r, 4.0 * s, if open { Theme::widget_hover() } else { Theme::widget() });
        }
        self.fonts.draw_centered(label, r.x + r.w / 2.0, r.y + r.h / 2.0, self.fs(), Theme::text());
        self.click(r)
    }

    pub fn icon_button(&mut self, r: Rect, ic: Icon, active: bool, flat: bool) -> bool {
        let s = self.s();
        let hov = self.hover(r);
        if active {
            round_rect(r, 4.0 * s, Theme::accent());
        } else if hov {
            round_rect(r, 4.0 * s, Theme::widget_hover());
        } else if !flat {
            round_rect(r, 4.0 * s, Theme::widget());
        }
        icon(ic, r.center(), r.h.min(r.w) * 0.55, if active { Theme::on_accent() } else { Theme::text() });
        self.click(r)
    }

    /// Icon button with its name written under the icon (so people can tell what it does).
    pub fn icon_button_cap(&mut self, r: Rect, ic: Icon, cap: &str, active: bool) -> bool {
        let s = self.s();
        let hov = self.hover(r);
        if active {
            round_rect(r, 4.0 * s, Theme::accent());
        } else if hov {
            round_rect(r, 4.0 * s, Theme::widget_hover());
        }
        let col = if active { Theme::on_accent() } else { Theme::text() };
        let cap_h = (r.h * 0.3).min(13.0 * s);
        icon(ic, vec2(r.center().x, r.y + (r.h - cap_h) * 0.52), (r.h - cap_h).min(r.w) * 0.58, col);
        let fs = (cap_h * 0.82).max(6.0);
        let w = self.fonts.width(cap, fs).min(r.w - 2.0);
        self.fonts.draw_fit(cap, r.center().x - w / 2.0, r.y + r.h - cap_h * 0.62, fs, r.w - 2.0, if active { Theme::on_accent() } else { Theme::text_dim() });
        self.click(r)
    }

    pub fn checkbox(&mut self, r: Rect, label: &str, val: bool) -> bool {
        let s = self.s();
        let b = Rect::new(r.x, r.y + (r.h - 16.0 * s) / 2.0, 16.0 * s, 16.0 * s);
        round_rect(b, 3.0 * s, if val { Theme::accent() } else { Theme::widget() });
        if val {
            let t = 2.0 * s;
            draw_line(b.x + 3.5 * s, b.y + 8.5 * s, b.x + 6.5 * s, b.y + 11.5 * s, t, Theme::on_accent());
            draw_line(b.x + 6.5 * s, b.y + 11.5 * s, b.x + 12.5 * s, b.y + 4.5 * s, t, Theme::on_accent());
        }
        self.fonts.draw(label, b.x + b.w + 6.0 * s, r.y + r.h / 2.0, self.fs(), Theme::text());
        self.click(r)
    }

    /// Blender-style number field: drag horizontally to change, tap the ends to step.
    #[allow(clippy::too_many_arguments)]
    pub fn field(&mut self, id: &str, r: Rect, label: &str, val: f32, drag_step: f32, tap_step: f32, decimals: usize, suffix: &str, min: f32, max: f32, tint: Option<Color>) -> Option<f32> {
        let s = self.s();
        let hov = self.hover(r);
        let mut bg = tint.unwrap_or(Theme::field());
        // Readable text on tinted (keyed / animated) fields in light themes too.
        let lum = |c: Color| 0.3 * c.r + 0.59 * c.g + 0.11 * c.b;
        let (txt, txt_dim) = if lum(bg) < 0.4 { (hex(0xeeeeee), hex(0xb4b4b4)) } else { (Theme::text(), Theme::text_dim()) };
        if hov {
            bg = lighten(bg, 0.04);
        }
        let dragging = matches!(&self.drag, Drag::Field { id: fid, .. } if fid == id);
        if dragging {
            bg = lighten(bg, 0.08);
        }
        round_rect(r, 4.0 * s, bg);
        let fs = self.fs();
        if hov || self.ptr.touch {
            let c = with_alpha(txt_dim, if hov { 1.0 } else { 0.5 });
            let ah = r.h * 0.18;
            let lx = r.x + 7.0 * s;
            draw_triangle(vec2(lx, r.center().y), vec2(lx + ah, r.center().y - ah), vec2(lx + ah, r.center().y + ah), c);
            let rx = r.x + r.w - 7.0 * s;
            draw_triangle(vec2(rx, r.center().y), vec2(rx - ah, r.center().y - ah), vec2(rx - ah, r.center().y + ah), c);
        }
        let text = format!("{} {}", fmt_num(val, decimals), suffix).trim_end().to_string();
        if !label.is_empty() {
            self.fonts.draw(label, r.x + 16.0 * s, r.center().y, fs, txt_dim);
            self.fonts.draw_right(&text, r.x + r.w - 16.0 * s, r.center().y, fs, txt);
        } else {
            self.fonts.draw_centered(&text, r.center().x, r.center().y, fs, txt);
        }

        if self.press_in(r) {
            self.field_press = Some(FieldPress { id: id.to_string() });
            if matches!(self.drag, Drag::None) {
                self.drag = Drag::Pending { origin: PanelId::Other, hit_selected: false };
            }
        }
        let mine = self.field_press.as_ref().map_or(false, |f| f.id == id);
        if mine && self.ptr.moved && matches!(self.drag, Drag::Pending { .. }) {
            let d = self.ptr.pos - self.ptr.press_pos;
            if d.x.abs() > d.y.abs() {
                self.push_undo();
                self.drag = Drag::Field { id: id.to_string(), start_val: val, start_x: self.ptr.press_pos.x };
            }
        }
        if let Drag::Field { id: fid, start_val, start_x } = &self.drag {
            if fid == id {
                let fine = if is_key_down(KeyCode::LeftShift) { 0.1 } else { 1.0 };
                let nv = (*start_val + (self.ptr.pos.x - *start_x) / s * drag_step * fine).clamp(min, max);
                return if (nv - val).abs() > 0.0 { Some(nv) } else { None };
            }
        }
        if mine && self.click(r) {
            let rel = (self.ptr.press_pos.x - r.x) / r.w;
            let nv = if rel < 0.33 {
                val - tap_step
            } else if rel > 0.67 {
                val + tap_step
            } else {
                return None;
            };
            self.push_undo();
            return Some(nv.clamp(min, max));
        }
        None
    }

    /// Collapsible panel header; returns whether the panel is open.
    pub fn panel_header(&mut self, r: Rect, title: &'static str) -> bool {
        let s = self.s();
        let open = !self.collapsed.contains(title);
        round_rect(r, 4.0 * s, if self.hover(r) { lighten(Theme::panel_head(), 0.03) } else { Theme::panel_head() });
        let c = vec2(r.x + 12.0 * s, r.center().y);
        let a = 4.0 * s;
        if open {
            draw_triangle(c + vec2(-a, -a * 0.6), c + vec2(a, -a * 0.6), c + vec2(0.0, a * 0.8), Theme::text_dim());
        } else {
            draw_triangle(c + vec2(-a * 0.6, -a), c + vec2(-a * 0.6, a), c + vec2(a * 0.8, 0.0), Theme::text_dim());
        }
        self.fonts.draw(title, r.x + 24.0 * s, r.center().y, self.fs(), Theme::text());
        if self.click(r) {
            if open {
                self.collapsed.insert(title);
            } else {
                self.collapsed.remove(title);
            }
        }
        open
    }

    pub fn color_swatch_row(&mut self, x: f32, y: &mut f32, w: f32, id: &str, col: Color) -> Option<Color> {
        let s = self.s();
        let mut out = None;
        let rh = 22.0 * s;
        let label_w = (w * 0.36).min(110.0 * s);
        self.fonts.draw_right("Color", x + label_w - 8.0 * s, *y + rh / 2.0, self.fs(), Theme::text_dim());
        let fx = x + label_w;
        let fw = w - label_w;
        round_rect(Rect::new(fx, *y, fw, rh), 4.0 * s, col);
        *y += rh + 6.0 * s;
        // Palette
        let cols = 8;
        let cw = (fw - (cols as f32 - 1.0) * 4.0 * s) / cols as f32;
        let ch = (cw * 0.8).min(26.0 * s).max(16.0 * s);
        for (i, c) in PALETTE.iter().enumerate() {
            let r = Rect::new(fx + (i % cols) as f32 * (cw + 4.0 * s), *y + (i / cols) as f32 * (ch + 4.0 * s), cw, ch);
            round_rect(r, 3.0 * s, hex(*c));
            if self.hover(r) {
                round_rect_outline(r, 3.0 * s, 1.5 * s, Theme::text());
            }
            if self.click(r) {
                self.push_undo();
                out = Some(hex(*c));
            }
        }
        *y += 2.0 * (ch + 4.0 * s) + 4.0 * s;
        let mut c = out.unwrap_or(col);
        let mut changed = out.is_some();
        for (k, lbl) in ["R", "G", "B"].iter().enumerate() {
            let v = [c.r, c.g, c.b][k];
            let r = Rect::new(fx, *y, fw, rh);
            if let Some(nv) = self.field(&format!("{id}.{lbl}"), r, lbl, v, 0.004, 0.05, 3, "", 0.0, 1.0, None) {
                match k {
                    0 => c.r = nv,
                    1 => c.g = nv,
                    _ => c.b = nv,
                }
                changed = true;
            }
            *y += rh + 2.0 * s;
        }
        *y += 4.0 * s;
        if changed {
            Some(c)
        } else {
            None
        }
    }

    // ------------------------------------------------------------------ menus

    pub fn menu_items(&self, id: MenuId) -> Vec<MenuItem> {
        use MenuItem::*;
        match id {
            MenuId::File => {
                let mut v = vec![
                    Item("New", "Ctrl N", Action::New),
                    Item("Open...", "Ctrl O", Action::Open),
                    Item("Open Demo Scene", "", Action::Demo),
                    Item("New Game (Lava Obby template)", "", Action::NewGame),
                    Sep,
                    Item("Save", "Ctrl S", Action::Save),
                    Item("Save As...", "Shift Ctrl S", Action::SaveAs),
                    Item("Export OBJ", "Ctrl E", Action::ExportObj),
                    Item("Export to Roblox (.rbxm)", "", Action::ExportRoblox),
                    Item("Export glTF (.glb)", "", Action::ExportGlb),
                    Item("Import Model (.rbxm .glb .obj)...", "", Action::ImportModel),
                    Sep,
                    Item("Multiplayer...", "", Action::Team),
                    Item("Preferences...", "", Action::Prefs),
                ];
                if !IS_MOBILE {
                    v.push(Sep);
                    v.push(Item("Quit", "Ctrl Q", Action::Quit));
                }
                v
            }
            MenuId::Edit => vec![
                Item("Undo", "Ctrl Z", Action::Undo),
                Item("Redo", "Shift Ctrl Z", Action::Redo),
                Sep,
                Item("Duplicate", "Shift D", Action::Duplicate),
                Item("Delete", "X", Action::Delete),
                Sep,
                Item("Insert Keyframe", "I", Action::InsertKey),
                Item("Clear Keyframes", "", Action::ClearKeys),
                Item("Toggle Auto Keying", "", Action::ToggleAutokey),
            ],
            MenuId::Render => vec![
                Item("Render Image", "F12", Action::Render),
                Sep,
                Item("Look Through Camera", "Numpad 0", Action::ViewCamera),
                Item("Align Camera to View", "Ctrl Alt Num 0", Action::AlignCamera),
            ],
            MenuId::Window => {
                let mut v = vec![Header("Workspace")];
                v.push(Item("Layout", "", Action::Ws(Workspace::Layout)));
                v.push(Item("Modeling", "", Action::Ws(Workspace::Modeling)));
                v.push(Item("Shading", "", Action::Ws(Workspace::Shading)));
                v.push(Item("Animation", "", Action::Ws(Workspace::Animation)));
                v.push(Sep);
                v.push(Item("Toggle Side Panels", "N", Action::ToggleSide));
                v.push(Item("Larger Interface", "", Action::UiBigger));
                v.push(Item("Smaller Interface", "", Action::UiSmaller));
                v.push(Header("Theme"));
                v.extend(self.menu_items(MenuId::Theme));
                v.push(Header("Editors"));
                v.extend(self.menu_items(MenuId::AnimEditor));
                v
            }
            MenuId::Help => vec![
                Item("Find a Tool", "F3", Action::Tools),
                Item("Splash Screen", "", Action::Splash),
                Item("Shortcuts & Gestures", "", Action::Shortcuts),
                Item("Copy Crash Report", "", Action::CopyCrashReport),
            ],
            MenuId::Main => {
                let mut v = vec![Header("File")];
                v.extend(self.menu_items(MenuId::File));
                for (t, id) in [("Edit", MenuId::Edit), ("View", MenuId::View), ("Select", MenuId::Select), ("Render", MenuId::Render)] {
                    v.push(Header(t));
                    v.extend(self.menu_items(id));
                }
                v.push(Header("Online"));
                v.push(Item("Multiplayer", "", Action::Team));
                v.push(Header("Window"));
                v.extend(self.menu_items(MenuId::Window).into_iter().skip(1));
                v.push(Header("Help"));
                v.extend(self.menu_items(MenuId::Help));
                v
            }
            MenuId::Workspace => Workspace::ALL.iter().map(|w| Item(w.label(), "", Action::Ws(*w))).collect(),
            MenuId::More => {
                let mut v = vec![Header("Render")];
                v.extend(self.menu_items(MenuId::Render));
                v.push(Header("Window"));
                v.extend(self.menu_items(MenuId::Window).into_iter().skip(1));
                v.push(Header("Help"));
                v.extend(self.menu_items(MenuId::Help));
                v
            }
            MenuId::View => vec![
                Item("Frame All", "Home", Action::FrameAll),
                Item("Frame Selected", "Numpad .", Action::FrameSel),
                Sep,
                Item("Front", "Numpad 1", Action::ViewAxis(vec3(0.0, -1.0, 0.0))),
                Item("Right", "Numpad 3", Action::ViewAxis(vec3(1.0, 0.0, 0.0))),
                Item("Top", "Numpad 7", Action::ViewAxis(vec3(0.0, 0.0, 1.0))),
                Item("Camera", "Numpad 0", Action::ViewCamera),
                Item("Perspective / Orthographic", "Numpad 5", Action::TogglePersp),
                Sep,
                Item("Animator (pose & animate)", if self.animator.is_some() { "✓" } else { "" }, Action::Animator),
                Item("AI Output", "", Action::AiOutput),
                Item("Joystick (move around)", if self.joystick_on { "✓" } else { "" }, Action::Joystick),
                Item("Play Animation", "Space", Action::Play),
            ],
            MenuId::Select => vec![
                Item("All", "A", Action::SelAll),
                Item("None", "Alt A", Action::SelNone),
                Item("Invert", "Ctrl I", Action::SelInvert),
            ],
            MenuId::Add => vec![
                Header("New"),
                Item("Mesh Generator (rocks, trees, swords...)", "", Action::MeshGen),
                Item("Roblox UI (menus, shops, HUDs)...", "", Action::UiCreator),
                Item("Image (picture, logo, terrain)", "", Action::ImportImage),
                Header("Mesh"),
                Item("Plane", "", Action::Add(Kind::Plane)),
                Item("Cube", "", Action::Add(Kind::Cube)),
                Item("Circle", "", Action::Add(Kind::Circle)),
                Item("UV Sphere", "", Action::Add(Kind::UvSphere)),
                Item("Ico Sphere", "", Action::Add(Kind::IcoSphere)),
                Item("Cylinder", "", Action::Add(Kind::Cylinder)),
                Item("Cone", "", Action::Add(Kind::Cone)),
                Item("Torus", "", Action::Add(Kind::Torus)),
                Sep,
                Item("Empty", "", Action::Add(Kind::Empty)),
                Item("Light", "", Action::Add(Kind::Light)),
                Item("Camera", "", Action::Add(Kind::Camera)),
                Header("Builds (whole models)"),
                Item("House (furnished)", "", Action::AddBuild("house", "{}")),
                Item("2-Storey House", "", Action::AddBuild("house", r#"{"floors":2}"#)),
                Item("Living Room", "", Action::AddBuild("room", r#"{"type":"living_room"}"#)),
                Item("Bedroom", "", Action::AddBuild("room", r#"{"type":"bedroom"}"#)),
                Item("Kitchen", "", Action::AddBuild("room", r#"{"type":"kitchen"}"#)),
                Item("Bathroom", "", Action::AddBuild("room", r#"{"type":"bathroom"}"#)),
                Item("Office", "", Action::AddBuild("room", r#"{"type":"office"}"#)),
                Item("Tree", "", Action::AddBuild("tree", "{}")),
                Item("Pine Tree", "", Action::AddBuild("pine", "{}")),
                Item("Car", "", Action::AddBuild("car", "{}")),
                Item("Sports Car", "", Action::AddBuild("sports_car", "{}")),
                Item("Truck", "", Action::AddBuild("truck", "{}")),
                Item("Airplane", "", Action::AddBuild("airplane", "{}")),
                Item("Helicopter", "", Action::AddBuild("helicopter", "{}")),
                Item("Boat", "", Action::AddBuild("boat", "{}")),
                Item("Rocket", "", Action::AddBuild("rocket", "{}")),
                Item("Person", "", Action::AddBuild("person", "{}")),
                Item("Robot", "", Action::AddBuild("robot", "{}")),
                Item("Dog", "", Action::AddBuild("dog", "{}")),
                Item("Skyscraper", "", Action::AddBuild("skyscraper", "{}")),
                Item("Road", "", Action::AddBuild("road", "{}")),
                Item("Campfire", "", Action::AddBuild("campfire", "{}")),
                Item("Mountain", "", Action::AddBuild("mountain", "{}")),
                Item("Street Lamp", "", Action::AddBuild("street_lamp", "{}")),
                Item("Fence", "", Action::AddBuild("fence", "{}")),
                Item("Castle", "", Action::AddBuild("castle", "{}")),
                Item("Obby Course", "", Action::AddBuild("obby", "{}")),
                Item("Stack of Blocks", "", Action::AddBuild("stack", r#"{"count":6}"#)),
                Item("Brick Wall", "", Action::AddBuild("brick_wall", "{}")),
                Header("Armature"),
                Item("Single Bone", "", Action::Add(Kind::Armature)),
                Item("Human Rig", "", Action::AddHumanRig),
                Item("Roblox R6 Character", "", Action::AddRobloxRig(false)),
                Header("Roblox Parts"),
                Item("Wedge", "", Action::AddRobloxPart(0)),
                Item("Corner Wedge", "", Action::AddRobloxPart(1)),
                Item("Spawn Location", "", Action::AddRobloxPart(2)),
                Item("Seat", "", Action::AddRobloxPart(3)),
                Item("Truss", "", Action::AddRobloxPart(4)),
                Header("Physics (F5 to playtest)"),
                Item("Part", "", Action::AddPart(Part::Part)),
                Item("Bouncy Ball", "", Action::AddPart(Part::Ball)),
                Item("Jelly Cube (squishy)", "", Action::AddPart(Part::JellyCube)),
                Item("Squishy Ball", "", Action::AddPart(Part::SquishyBall)),
                Item("Metal Crate", "", Action::AddPart(Part::MetalCrate)),
                Item("Bomb", "", Action::AddPart(Part::Bomb)),
                Item("Fireball", "", Action::AddPart(Part::Fireball)),
                Item("Platform (anchored)", "", Action::AddPart(Part::Platform)),
                Item("Ramp (anchored)", "", Action::AddPart(Part::Ramp)),
                Header("Game"),
            ]
            .into_iter()
            .chain(crate::game::GamePart::ALL.iter().map(|g| Item(g.label(), "", Action::AddGamePart(*g))))
            .collect(),
            MenuId::Armature => vec![
                Item("Extrude Bone", "E", Action::BoneExtrude),
                Item("Add Bone", "Shift A", Action::BoneAdd),
                Item("Delete Bones", "X", Action::Delete),
                Sep,
                Item("Select All", "A", Action::SelAll),
                Item("Pose Mode", "Ctrl Tab", Action::SetMode(Mode::Pose)),
                Item("Object Mode", "Tab", Action::SetMode(Mode::Object)),
            ],
            MenuId::Snap => vec![
                Header("Snap"),
                Item("Cursor to Selected", "", Action::Snap(0)),
                Item("Selection to Cursor", "", Action::Snap(1)),
                Item("Cursor to World Origin", "", Action::Snap(2)),
                Item("Selection to Grid", "", Action::Snap(3)),
            ],
            MenuId::Apply => vec![
                Header("Apply Transform"),
                Item("All Transforms", "", Action::ApplyXform(0)),
                Item("Location", "", Action::ApplyXform(1)),
                Item("Rotation", "", Action::ApplyXform(2)),
                Item("Scale", "", Action::ApplyXform(3)),
                Item("Rotation & Scale", "", Action::ApplyXform(4)),
            ],
            MenuId::ObjTools => vec![
                Header("Set Origin"),
                Item("Origin to Geometry", "", Action::SetOrigin(0)),
                Item("Origin to 3D Cursor", "", Action::SetOrigin(1)),
                Item("Origin to Bottom", "", Action::SetOrigin(3)),
                Item("Geometry to Origin", "", Action::SetOrigin(2)),
                Sep,
                Header("Boolean (active = target)"),
                Item("Difference (cut)", "", Action::Boolean(1)),
                Item("Union", "", Action::Boolean(0)),
                Item("Intersect", "", Action::Boolean(2)),
                Item("Join", "Ctrl J", Action::JoinObjects),
            ],
            MenuId::Pose => vec![
                Item("Insert Keyframe", "I", Action::InsertKey),
                Sep,
                Item("Clear Location", "Alt G", Action::ClearLoc),
                Item("Clear Rotation", "Alt R", Action::ClearRot),
                Item("Clear Scale", "Alt S", Action::ClearScale),
                Item("Clear Pose (all)", "", Action::ClearPose),
                Sep,
                Item("Select All", "A", Action::SelAll),
                Item("Edit Bones", "Tab", Action::SetMode(Mode::Edit)),
                Item("Object Mode", "Ctrl Tab", Action::SetMode(Mode::Object)),
            ],
            MenuId::Mode => vec![
                Item("Object Mode", "", Action::SetMode(Mode::Object)),
                Item("Edit Mode", "Tab", Action::SetMode(Mode::Edit)),
                Item("Sculpt Mode", "", Action::SetMode(Mode::Sculpt)),
                Item("Texture Paint", "", Action::SetMode(Mode::Paint)),
                Item("Pose Mode", "Ctrl Tab", Action::SetMode(Mode::Pose)),
            ],
            MenuId::Sculpt => vec![
                Header("Brushes"),
                Item("Draw", "X", Action::Sculpt(SculptBrush::Draw)),
                Item("Inflate", "I", Action::Sculpt(SculptBrush::Inflate)),
                Item("Smooth", "S", Action::Sculpt(SculptBrush::Smooth)),
                Item("Grab", "G", Action::Sculpt(SculptBrush::Grab)),
                Item("Flatten", "F", Action::Sculpt(SculptBrush::Flatten)),
                Item("Pinch", "P", Action::Sculpt(SculptBrush::Pinch)),
                Sep,
                Item(if self.brushes.invert { "Brush Direction: Subtract" } else { "Brush Direction: Add" }, "Ctrl", Action::ToggleInvert),
                Item(if self.brushes.symmetry_x { "X Symmetry: On" } else { "X Symmetry: Off" }, "", Action::ToggleSymmetry),
                Item("Add Detail (Subdivide)", "Shift D", Action::SculptDetail),
                Sep,
                Item("Shade Smooth", "", Action::ShadeSmooth(true)),
                Item("Shade Flat", "", Action::ShadeSmooth(false)),
            ],
            MenuId::Paint => vec![
                Header("Brushes"),
                Item("Draw", "D", Action::Paint(PaintBrush::Draw)),
                Item("Soften", "S", Action::Paint(PaintBrush::Soften)),
                Item("Erase", "E", Action::Paint(PaintBrush::Erase)),
                Item("Fill", "F", Action::Paint(PaintBrush::Fill)),
                Sep,
                Item("New Texture", "", Action::NewTexture),
                Item("Save Texture as PNG", "", Action::SaveTexture),
            ],
            MenuId::AnimPresets => {
                let mut v = vec![Header("Start from a preset (at the playhead)")];
                for (k, n) in crate::animator::PRESET_NAMES.iter().enumerate() {
                    v.push(Item(n, "", Action::AnimPreset(k as u8)));
                }
                v
            }
            MenuId::AnimEase => {
                let mut v = vec![Header("Easing into the next key")];
                for ip in Interp::ALL {
                    v.push(Item(crate::animator::ease_name(ip), "", Action::AnimEase(ip)));
                }
                v
            }
            MenuId::AnimVideo => {
                let mut v = vec![Header("Reference video")];
                if crate::videoref::can_pick() {
                    v.push(Item(if cfg!(target_os = "ios") { "Pick a video from Files..." } else { "Pick a video from your phone..." }, "", Action::AnimVideoPick));
                }
                v.push(Item("Paste a video link", "", Action::AnimVideoLink));
                let files = self.animator.as_ref().map(|a| a.video_files.clone()).unwrap_or_default();
                if !files.is_empty() {
                    v.push(Header("In your Zalinius folder"));
                    for (k, f) in files.iter().enumerate().take(8) {
                        v.push(Item(crate::animator::intern(f), "", Action::AnimVideoFile(k as u8)));
                    }
                } else if !crate::videoref::can_pick() {
                    v.push(Header("Or put .gif / .mp4 files in your Zalinius folder"));
                }
                if self.animator.as_ref().is_some_and(|a| a.video.is_some()) {
                    let (view, alpha) = self.animator.as_ref().map(|a| (a.video_view, a.video_alpha)).unwrap();
                    v.push(Sep);
                    v.push(Header("Show it"));
                    for (k, vv) in [crate::animator::VideoView::Over, crate::animator::VideoView::Behind, crate::animator::VideoView::Corner].iter().enumerate() {
                        v.push(Item(vv.label(), if view == *vv { "✓" } else { "" }, Action::AnimVideoView(k as u8)));
                    }
                    for (k, (l, a)) in [("See-through: 30%", 0.3), ("See-through: 50%", 0.5), ("See-through: 75%", 0.75), ("Solid", 1.0)].iter().enumerate() {
                        v.push(Item(l, if (alpha - a).abs() < 0.01 { "✓" } else { "" }, Action::AnimVideoAlpha(k as u8)));
                    }
                    v.push(Item("Start the video at the playhead", "", Action::AnimVideoStartHere));
                    v.push(Item("Remove the video", "", Action::AnimVideoRemove));
                }
                v
            }
            MenuId::AnimEditor => vec![
                Item("Timeline", "", Action::Anim(AnimView::Timeline)),
                Item("Dope Sheet", "", Action::Anim(AnimView::DopeSheet)),
                Item("Graph Editor", "", Action::Anim(AnimView::Graph)),
            ],
            MenuId::Keys => {
                let mut v = vec![Header("Interpolation")];
                for ip in Interp::ALL {
                    v.push(Item(ip.label(), "", Action::KeyInterp(ip)));
                }
                v.push(Sep);
                v.push(Item("Select All Keyframes", "A", Action::SelectAllKeys));
                v.push(Item("Insert Keyframe", "I", Action::InsertKey));
                v.push(Item("Delete Keyframes", "X", Action::DeleteKeys));
                v
            }
            MenuId::Theme => crate::gfx::THEMES.iter().enumerate().map(|(i, t)| Item(t.name, if i == crate::gfx::theme_index() { "✓" } else { "" }, Action::Theme(i as u8))).collect(),
            MenuId::Mesh => vec![
                Header("Select Mode"),
                Item("Vertex", "1", Action::SelMode(SelMode::Vert)),
                Item("Edge", "2", Action::SelMode(SelMode::Edge)),
                Item("Face", "3", Action::SelMode(SelMode::Face)),
                Sep,
                Item("Extrude", "E", Action::Edit(EditOp::Extrude)),
                Item("Subdivide", "", Action::Edit(EditOp::Subdivide)),
                Item("Fill / Make Face", "F", Action::Edit(EditOp::Fill)),
                Item("Merge at Center", "M", Action::Edit(EditOp::Merge)),
                Item("Inset Faces", "I", Action::Edit(EditOp::Inset)),
                Item("Inset Individual", "Shift I", Action::Edit(EditOp::InsetIndividual)),
                Item("Bevel", "Ctrl B", Action::Edit(EditOp::Bevel)),
                Item("Loop Cut", "Ctrl R", Action::Edit(EditOp::LoopCut)),
                Item("Bridge Edge Loops", "V", Action::Edit(EditOp::Bridge)),
                Item("Spin (around 3D cursor)", "", Action::Edit(EditOp::Spin)),
                Item("Poke Faces", "", Action::Edit(EditOp::Poke)),
                Item("Duplicate", "Shift D", Action::Edit(EditOp::Duplicate)),
                Item("Separate Selection", "P", Action::Edit(EditOp::Separate)),
                Sep,
                Item("Merge by Distance", "", Action::Edit(EditOp::MergeDistance)),
                Item("Smooth Vertices", "", Action::Edit(EditOp::SmoothVerts)),
                Item("Randomize", "", Action::Edit(EditOp::Randomize)),
                Item("Triangulate", "Ctrl T", Action::Edit(EditOp::Triangulate)),
                Item("Tris to Quads", "Alt J", Action::Edit(EditOp::TrisToQuads)),
                Item("Flip Normals", "Alt N", Action::Edit(EditOp::Flip)),
                Item("Recalculate Normals", "Shift N", Action::Edit(EditOp::RecalcNormals)),
                Sep,
                Header("Select"),
                Item("Select Linked", "Ctrl L", Action::Edit(EditOp::SelectLinked)),
                Item("Select Edge Loop", "Alt click", Action::Edit(EditOp::SelectLoop)),
                Item("Select More", "Ctrl +", Action::Edit(EditOp::SelectMore)),
                Item("Select Less", "Ctrl -", Action::Edit(EditOp::SelectLess)),
                Sep,
                Item("Delete Vertices", "X", Action::Edit(EditOp::Delete)),
                Item("Delete Faces", "", Action::Edit(EditOp::DeleteFaces)),
                Item("Dissolve Faces", "", Action::Edit(EditOp::DissolveFaces)),
                Item("Dissolve Vertices", "", Action::Edit(EditOp::DissolveVerts)),
                Sep,
                Item("3D Cursor to Selected", "Shift S", Action::Snap(0)),
                Item("Selection to 3D Cursor", "Shift S", Action::Snap(1)),
                Sep,
                Item("Shade Smooth", "", Action::ShadeSmooth(true)),
                Item("Shade Flat", "", Action::ShadeSmooth(false)),
            ],
            MenuId::AddModifier => {
                let mut v = vec![Header("Generate / Deform")];
                for (i, k) in crate::mesh::Modifier::KINDS.iter().enumerate() {
                    v.push(Item(crate::mesh::Modifier::default_of(k).map(|m| m.label()).unwrap_or("?"), "", Action::AddModifier(i as u8)));
                }
                v
            }
            MenuId::Object => vec![
                Item("Edit Mode", "Tab", Action::ToggleEdit),
                Item("Rename", "F2", Action::Rename),
                Item("Shade Smooth", "", Action::ShadeSmooth(true)),
                Item("Shade Flat", "", Action::ShadeSmooth(false)),
                Item("Apply Modifiers", "", Action::ConvertToMesh),
                Sep,
                Header("Modeling"),
                Item("Boolean Difference (cut)", "", Action::Boolean(1)),
                Item("Boolean Union", "", Action::Boolean(0)),
                Item("Boolean Intersect", "", Action::Boolean(2)),
                Item("Join", "Ctrl J", Action::JoinObjects),
                Item("Set Origin...", "", Action::OpenMenu(MenuId::ObjTools)),
                Item("Apply Transform...", "Ctrl A", Action::OpenMenu(MenuId::Apply)),
                Item("Snap...", "Shift S", Action::OpenMenu(MenuId::Snap)),
                Sep,
                Item("Parent to Active Object", "", Action::ParentToActive),
                Item("Parent to Armature (Auto Weights)", "Ctrl P", Action::ParentArmature),
                Item("Clear Parent", "Alt P", Action::ClearParent),
                Sep,
                Item("Play Game", "F5", Action::GamePlay),
                Item("Play Physics Test", "F8", Action::PhysPlay),
                Item("Enable Physics", "", Action::PhysEnable),
                Item("Remove Physics", "", Action::PhysRemove),
                Sep,
                Item("Duplicate Objects", "Shift D", Action::Duplicate),
                Item("Delete", "X", Action::Delete),
                Sep,
                Item("Clear Location", "Alt G", Action::ClearLoc),
                Item("Clear Rotation", "Alt R", Action::ClearRot),
                Item("Clear Scale", "Alt S", Action::ClearScale),
                Sep,
                Item("Hide Selected", "H", Action::Hide),
                Item("Show Hidden", "Alt H", Action::UnhideAll),
                Sep,
                Item("Insert Keyframe", "I", Action::InsertKey),
                Item("Clear Keyframes", "", Action::ClearKeys),
            ],
        }
    }

    pub fn draw_menu(&mut self) {
        let Some((id, anchor)) = self.menu else {
            self.menu_rect = None;
            self.scroll.remove(&(PanelId::Menu as u8));
            return;
        };
        let s = self.s();
        let fs = self.fs();
        let items = self.menu_items(id);
        let row = if self.ptr.touch || self.mobile { 36.0 } else { 24.0 } * s;
        let mut w: f32 = 170.0 * s;
        let mut h = 8.0 * s;
        for it in &items {
            match it {
                MenuItem::Item(l, k, _) => {
                    w = w.max(self.fonts.width(l, fs) + self.fonts.width(k, fs * 0.9) + 56.0 * s);
                    h += row;
                }
                MenuItem::Header(_) => h += 24.0 * s,
                MenuItem::Sep => h += 9.0 * s,
            }
        }
        let (sw, sh) = (screen_width(), screen_height());
        w = w.min(sw - 8.0 * s);
        let beside_rail = self.lay.phone && anchor.x >= self.lay.rail.x - 1.0;
        let x = if beside_rail { self.lay.rail.x - w - 6.0 * s } else { anchor.x.min(sw - w - 4.0 * s).max(4.0 * s) };
        let mut y = anchor.y;
        if beside_rail {
            y = y.min(sh - h - 4.0 * s).max(4.0 * s);
        } else if y + h > sh - 4.0 * s {
            y = (anchor.y - h).max(4.0 * s);
        }
        let r = Rect::new(x, y, w, h.min(sh - 8.0 * s));
        self.menu_rect = Some(r);
        round_rect(Rect::new(r.x + 2.0 * s, r.y + 3.0 * s, r.w, r.h), 6.0 * s, Color::new(0.0, 0.0, 0.0, 0.35));
        round_rect(r, 6.0 * s, Theme::menu());
        round_rect_outline(r, 6.0 * s, 1.0, Theme::panel());
        let offset = self.scroll_area(PanelId::Menu, r, h);
        clip(Some(r));
        let mut cy = r.y + 4.0 * s - offset;
        let mut action = None;
        for it in &items {
            match it {
                MenuItem::Item(l, k, a) => {
                    let rr = Rect::new(r.x + 4.0 * s, cy, r.w - 8.0 * s, row);
                    let checked = matches!(a, Action::Ws(ws) if *ws == self.ws)
                        || (matches!(a, Action::ToggleAutokey) && self.autokey);
                    if self.hover(rr) {
                        round_rect(rr, 4.0 * s, Theme::accent());
                    }
                    if checked {
                        draw_circle(rr.x + 8.0 * s, rr.center().y, 3.0 * s, Theme::text());
                    }
                    self.fonts.draw(l, rr.x + 18.0 * s, rr.center().y, fs, Theme::text());
                    self.fonts.draw_right(k, rr.x + rr.w - 8.0 * s, rr.center().y, fs * 0.9, Theme::text_dim());
                    if self.click(rr) {
                        action = Some(*a);
                    }
                    cy += row;
                }
                MenuItem::Header(t) => {
                    self.fonts.draw(t, r.x + 12.0 * s, cy + 12.0 * s, fs * 0.92, Theme::text_dim());
                    cy += 24.0 * s;
                }
                MenuItem::Sep => {
                    draw_line(r.x + 8.0 * s, cy + 4.5 * s, r.x + r.w - 8.0 * s, cy + 4.5 * s, 1.0, Theme::row_hover());
                    cy += 9.0 * s;
                }
            }
        }
        clip(None);
        if let Some(a) = action {
            self.act(a);
            self.menu_rect = None;
        }
    }

    pub(crate) fn open_menu(&mut self, id: MenuId, anchor: Vec2) {
        self.scroll.remove(&(PanelId::Menu as u8));
        self.menu = Some((id, anchor));
    }

    // ------------------------------------------------------------------ top bar

    pub fn draw_top_bar(&mut self) {
        if self.lay.phone {
            return self.draw_phone_bar();
        }
        let s = self.s();
        let r = self.lay.top;
        draw_rectangle(r.x, r.y, r.w, r.h, Theme::header());
        let fs = self.fs();
        let pad = 6.0 * s;
        // Logo
        let ls = r.h - 6.0 * s;
        draw_texture_ex(&self.logo_small, r.x + pad, r.y + 3.0 * s, WHITE, DrawTextureParams { dest_size: Some(vec2(ls, ls)), ..Default::default() });
        let logo_r = Rect::new(r.x + pad, r.y, ls, r.h);
        if self.click(logo_r) {
            self.modal = Modal::Splash;
        }
        let mut x = r.x + pad + ls + 6.0 * s;
        let bs = r.h - 6.0 * s;
        let play_w = bs * 1.6;
        let right_reserved = 3.0 * bs + 2.0 * s + pad + 8.0 * s + play_w + 14.0 * s + bs * 0.9 + 40.0 * s;
        let all = [("File", MenuId::File), ("Edit", MenuId::Edit), ("Render", MenuId::Render), ("Window", MenuId::Window), ("Help", MenuId::Help)];
        let all_w: f32 = all.iter().map(|(l, _)| self.fonts.width(l, fs) + 14.0 * s).sum();
        let compact = x + all_w > r.x + r.w - right_reserved;
        let menus: &[(&str, MenuId)] = if compact { &all[..2] } else { &all[..] };
        for &(label, id) in menus {
            let w = self.fonts.width(label, fs) + 14.0 * s;
            let br = Rect::new(x, r.y + 3.0 * s, w, r.h - 6.0 * s);
            let open = matches!(self.menu, Some((m, _)) if m == id);
            if self.text_button(br, label, open) {
                self.open_menu(id, vec2(br.x, r.y + r.h));
            }
            // Slide between menus while one is open (desktop).
            if !self.ptr.touch && self.menu.is_some() && !open && hit(br, self.ptr.pos) && matches!(self.menu, Some((m, _)) if matches!(m, MenuId::File | MenuId::Edit | MenuId::Render | MenuId::Window | MenuId::Help)) {
                self.open_menu(id, vec2(br.x, r.y + r.h));
            }
            x += w;
        }
        if compact {
            // Everything else lives in a "more" menu on small screens.
            let br = Rect::new(x, r.y + 3.0 * s, bs * 1.2, bs);
            let open = matches!(self.menu, Some((MenuId::More, _)));
            if self.icon_button(br, Icon::Menu, open, true) {
                self.open_menu(MenuId::More, vec2(br.x, r.y + r.h));
            }
            x += br.w;
        }
        // Right side: undo / redo
        let mut rx = r.x + r.w - pad - bs;
        if self.icon_button(Rect::new(rx, r.y + 3.0 * s, bs, bs), Icon::Redo, false, true) {
            self.act(Action::Redo);
        }
        rx -= bs + 2.0 * s;
        if self.icon_button(Rect::new(rx, r.y + 3.0 * s, bs, bs), Icon::Undo, false, true) {
            self.act(Action::Undo);
        }
        // Physics playtest (like a game engine's Play button).
        rx -= play_w + 8.0 * s;
        let pr = Rect::new(rx, r.y + 4.0 * s, play_w, bs - 2.0 * s);
        let playing = self.phys.is_some() || self.game.is_some();
        round_rect(pr, pr.h / 2.0, if playing { hex(0xc0392b) } else { hex(0x2f9e55) });
        if self.hover(pr) {
            round_rect_outline(pr, pr.h / 2.0, 1.5, WHITE);
        }
        icon(if playing { Icon::Stop } else { Icon::Play }, pr.center(), pr.h * 0.55, WHITE);
        if self.click(pr) {
            if self.phys.is_some() {
                self.act(Action::PhysPlay);
            } else {
                self.act(Action::GamePlay);
            }
        }
        // Multiplayer.
        rx -= bs + 6.0 * s;
        let tr = Rect::new(rx, r.y + 3.0 * s, bs, bs);
        let online = self.net.is_some();
        if self.icon_button(tr, Icon::People, online, true) {
            self.act(Action::Team);
        }
        if let Some(n) = &self.net {
            draw_circle(tr.x + tr.w - 4.0 * s, tr.y + 5.0 * s, 4.0 * s, if n.ready { hex(0x6cc070) } else { hex(0xe0b050) });
        }
        // AI: connect ChatGPT, Claude, Gemini... (glows while an AI link is live).
        let aw = self.fonts.width("AI", fs) + bs * 0.9 + 8.0 * s;
        rx -= aw + 4.0 * s;
        let ar = Rect::new(rx, r.y + 3.0 * s, aw, bs);
        let (_, ai_on) = self.hosted.status();
        let ai_live = ai_on && self.hosted.running();
        round_rect(ar, 6.0 * s, if ai_live { hex(0x6a4fd0) } else if self.hover(ar) { Theme::widget_hover() } else { Theme::widget() });
        icon(Icon::Sparkle, vec2(ar.x + bs * 0.5, ar.center().y), bs * 0.5, if ai_live { WHITE } else { hex(0xb39dff) });
        self.fonts.draw("AI", ar.x + bs * 0.9, ar.center().y, fs, WHITE);
        if self.click(ar) {
            self.act(Action::Ai);
        }
        // Workspace tabs (when there's room)
        x += 12.0 * s;
        let tabs_w: f32 = Workspace::ALL.iter().map(|w| self.fonts.width(w.label(), fs) + 20.0 * s).sum();
        if x + tabs_w < rx - 8.0 * s {
            for w in Workspace::ALL {
                let tw = self.fonts.width(w.label(), fs) + 20.0 * s;
                let tr = Rect::new(x, r.y + 3.0 * s, tw, r.h - 3.0 * s);
                let active = self.ws == w;
                if active {
                    round_rect(Rect::new(tr.x, tr.y, tr.w, tr.h + 4.0 * s), 5.0 * s, Theme::region());
                } else if self.hover(tr) {
                    round_rect(Rect::new(tr.x, tr.y, tr.w, tr.h - 3.0 * s), 5.0 * s, Theme::widget());
                }
                self.fonts.draw_centered(w.label(), tr.center().x, r.y + r.h / 2.0, fs, if active { Theme::text() } else { Theme::text_dim() });
                if self.click(tr) {
                    self.act(Action::Ws(w));
                }
                x += tw;
            }
            // "Scene" selector look-alike
            let sw = 90.0 * s;
            if x + sw + 8.0 * s < rx - 8.0 * s {
                let sr = Rect::new(rx - sw - 8.0 * s, r.y + 4.0 * s, sw, r.h - 8.0 * s);
                round_rect(sr, 4.0 * s, Theme::field());
                icon(Icon::Collection, vec2(sr.x + 11.0 * s, sr.center().y), 12.0 * s, Theme::text_dim());
                self.fonts.draw("Scene", sr.x + 22.0 * s, sr.center().y, fs, Theme::text());
            }
        }
    }

    // ------------------------------------------------------------------ viewport

    /// The sun of a daylight scene (the startup baseplate has one).
    fn sun(&self) -> Option<&Object> {
        self.scene.objects.iter().find(|o| o.kind == Kind::Light && o.visible && o.name.starts_with("Sun"))
    }

    /// Daylight sky in Solid view when the scene has a sun, like Roblox Studio.
    pub fn daylight(&self) -> bool {
        self.sun().is_some()
    }

    fn draw_sky(&self, vp: Rect, rv: &RenderView) {
        let zenith = hex(0x4f8fdc);
        let horizon = hex(0xd3e8f8);
        let below = hex(0xa7bfd2);
        let flat = vec3(rv.fwd.x, rv.fwd.y, 0.0);
        let hy = if rv.ortho {
            if rv.fwd.z < -0.7 { vp.y - 1.0 } else { vp.y + vp.h * 0.5 }
        } else if flat.length() < 1e-3 {
            if rv.fwd.z < 0.0 { vp.y - 1.0 } else { vp.y + vp.h + 1.0 }
        } else {
            match rv.project(rv.eye + flat.normalize() * 5000.0) {
                Some(p) => p.y,
                None => if rv.fwd.z < 0.0 { vp.y - 1.0 } else { vp.y + vp.h + 1.0 },
            }
        };
        let hy = hy.clamp(vp.y - 1.0, vp.y + vp.h + 1.0);
        // The zenith colour sits a fixed height above the horizon, so tilting up deepens the blue.
        let span = vp.h * 0.9;
        let t_top = ((hy - vp.y) / span).clamp(0.0, 1.0);
        let top_col = Color::new(
            horizon.r + (zenith.r - horizon.r) * t_top,
            horizon.g + (zenith.g - horizon.g) * t_top,
            horizon.b + (zenith.b - horizon.b) * t_top,
            1.0,
        );
        vgradient(Rect::new(vp.x, vp.y, vp.w, hy - vp.y), top_col, horizon);
        vgradient(Rect::new(vp.x, hy, vp.w, vp.y + vp.h - hy), horizon, below);
        // The sun: a soft glow and a bright disc in its direction.
        if let Some(sun) = self.sun() {
            let dir = sun.pos.normalize_or_zero();
            if !rv.ortho && dir.dot(rv.fwd) > 0.05 {
                if let Some(p) = rv.project(rv.eye + dir * 5000.0) {
                    let s = self.s();
                    let warm = Color::new(1.0, 0.97, 0.86, 1.0);
                    draw_circle(p.x, p.y, 70.0 * s, with_alpha(warm, 0.10));
                    draw_circle(p.x, p.y, 40.0 * s, with_alpha(warm, 0.22));
                    draw_circle(p.x, p.y, 22.0 * s, with_alpha(warm, 0.55));
                    draw_circle(p.x, p.y, 14.0 * s, Color::new(1.0, 0.99, 0.94, 1.0));
                }
            }
        }
    }

    pub fn draw_viewport(&mut self) {
        let vp = self.lay.viewport;
        let s = self.s();
        clip(Some(vp));
        match self.shading {
            Shading::Material => {
                let top = lighten(self.world_color, 0.08);
                draw_rectangle(vp.x, vp.y, vp.w, vp.h, top);
                draw_rectangle(vp.x, vp.y + vp.h * 0.5, vp.w, vp.h * 0.5, self.world_color);
            }
            _ if self.daylight() => {
                let rv = self.main_render_view();
                self.draw_sky(vp, &rv);
            }
            _ => draw_rectangle(vp.x, vp.y, vp.w, vp.h, Theme::viewport()),
        }
        self.draw_video_ref(true);
        let rv = self.main_render_view();
        clip(None);
        self.draw_scene(&rv, self.shading, true);
        clip(Some(vp));

        // Camera view passepartout
        if self.view.cam_view {
            let fr = self.camera_frame(vp, 0.88);
            let d = Color::new(0.0, 0.0, 0.0, 0.45);
            draw_rectangle(vp.x, vp.y, vp.w, fr.y - vp.y, d);
            draw_rectangle(vp.x, fr.y + fr.h, vp.w, vp.y + vp.h - fr.y - fr.h, d);
            draw_rectangle(vp.x, fr.y, fr.x - vp.x, fr.h, d);
            draw_rectangle(fr.x + fr.w, fr.y, vp.x + vp.w - fr.x - fr.w, fr.h, d);
            draw_rectangle_lines(fr.x, fr.y, fr.w, fr.h, 1.5, hex(0x111111));
        }

        // The 3D cursor
        if let Some(c) = rv.project(self.cursor3d) {
            let r = 9.0 * s;
            for i in 0..8 {
                let a0 = i as f32 / 8.0 * std::f32::consts::TAU;
                let a1 = a0 + std::f32::consts::TAU / 8.0;
                arc(c, r, a0, a1, 1.6 * s, if i % 2 == 0 { hex(0xff3333) } else { WHITE });
            }
            draw_line(c.x - r * 1.7, c.y, c.x - r * 0.5, c.y, 1.0, BLACK);
            draw_line(c.x + r * 0.5, c.y, c.x + r * 1.7, c.y, 1.0, BLACK);
            draw_line(c.x, c.y - r * 1.7, c.x, c.y - r * 0.5, 1.0, BLACK);
            draw_line(c.x, c.y + r * 0.5, c.x, c.y + r * 1.7, 1.0, BLACK);
        }
        if self.in_edit() {
            self.draw_edit_2d(&rv);
        }
        self.draw_rig_2d(&rv);
        self.draw_presence(&rv);
        // Origins of selected objects
        for (i, o) in self.scene.objects.iter().enumerate() {
            if o.selected && o.visible && !self.in_edit() && !self.in_rig() {
                if let Some(p) = rv.project(o.pos) {
                    let col = if self.scene.active == Some(i) { Theme::active() } else { Theme::sel() };
                    draw_circle(p.x, p.y, 3.5 * s, BLACK);
                    draw_circle(p.x, p.y, 2.5 * s, col);
                }
            }
        }

        if self.animator.is_some() {
            self.draw_video_ref(false);
            self.draw_anim_overlay(&rv);
        } else {
            self.draw_gizmo(&rv);
        }
        self.draw_video_progress();
        self.draw_animate_pill(vp);
        self.draw_brush_cursor(&rv);
        self.draw_view_info(vp);
        self.draw_adjust_last(vp);
        self.draw_ai_feed(vp);
        clip(None);
        if !self.lay.phone {
            self.draw_viewport_header(vp);
        }
        self.draw_toolbar(vp);
        // The floating panel covers the right of the view: keep the navigation beside it.
        let nav_vp = match self.phone_panel {
            Some(_) if self.lay.phone => Rect::new(vp.x, vp.y, (self.lay.props.x - 4.0 * s - vp.x).max(80.0 * s), vp.h),
            _ => vp,
        };
        self.draw_nav(nav_vp);
        self.draw_joystick(nav_vp);
    }

    /// On-screen joystick (bottom right of the 3D view): drag the stick to walk the
    /// view around like a game camera; hold the arrows to go up and down.
    fn draw_joystick(&mut self, vp: Rect) {
        let dt = get_frame_time().min(0.05);
        let speed = (self.view.dist * 0.8).clamp(3.0, 60.0);
        let rv = self.main_render_view();
        let fwd = vec3(rv.fwd.x, rv.fwd.y, 0.0).normalize_or_zero();
        let right = vec3(rv.right.x, rv.right.y, 0.0).normalize_or_zero();
        // What the view should be doing now (world units per second).
        let mut want = Vec3::ZERO;
        // Computers: hold the right mouse button (or the middle one) and fly with WASD, Q/E down/up, Shift faster.
        let fly = !self.mobile && self.modal == Modal::None && self.rmb_fly.is_some() && is_mouse_button_down(MouseButton::Right);
        if fly {
            let k = |c| is_key_down(c);
            let mut d = Vec3::ZERO;
            if k(KeyCode::W) { d += fwd; }
            if k(KeyCode::S) { d -= fwd; }
            if k(KeyCode::D) { d += right; }
            if k(KeyCode::A) { d -= right; }
            if k(KeyCode::E) { d += Vec3::Z; }
            if k(KeyCode::Q) { d -= Vec3::Z; }
            if d != Vec3::ZERO {
                let fast = if k(KeyCode::LeftShift) { 2.5 } else { 1.0 };
                want = d.normalize() * speed * fast;
                if let Some(f) = &mut self.rmb_fly {
                    f.1 = true;
                }
            }
            // Turn the view by moving the mouse while flying.
            if self.rmb_fly.is_some_and(|f| f.1) && self.ptr.delta != Vec2::ZERO {
                let d = self.ptr.delta;
                self.orbit_view(d * 0.6);
            }
        }
        let show = self.joystick_on && self.modal == Modal::None && self.edit.is_none();
        let s = self.s();
        let r = 52.0 * s;
        let c = vec2(self.toolbar_right.max(vp.x) + r + 18.0 * s, vp.y + vp.h - r - 18.0 * s);
        let fits = c.x + r + 60.0 * s <= vp.x + vp.w - 100.0 * s && c.y - r >= vp.y + 160.0 * s;
        if !show || !fits {
            self.joy_hold = None;
            self.joy_origin = None;
        } else {
            let base = Rect::new(c.x - r, c.y - r, r * 2.0, r * 2.0);
            // A bigger area than the drawn stick catches the thumb.
            let grab = Rect::new(c.x - r * 1.5, c.y - r * 1.5, r * 3.0, r * 3.0);
            let bs = 34.0 * s;
            let up = Rect::new(c.x + r + 12.0 * s, c.y - bs - 3.0 * s, bs, bs);
            let down = Rect::new(up.x, c.y + 3.0 * s, bs, bs);
            for rr in [base, up, down] {
                self.overlay(rr);
            }
            if self.ptr.pressed && self.input_layer(self.ptr.pos) == 0 {
                if hit(up, self.ptr.pos) {
                    self.joy_hold = Some(1);
                } else if hit(down, self.ptr.pos) {
                    self.joy_hold = Some(2);
                } else if hit(grab, self.ptr.pos) && self.ptr.pos.distance(c) <= r * 1.5 {
                    self.joy_hold = Some(0);
                    self.joy_origin = Some(c);
                }
            }
            if !self.ptr.down {
                self.joy_hold = None;
                self.joy_origin = None;
            }
            let mut knob = c;
            let mut o = self.joy_origin.unwrap_or(c);
            let mut sprint = false;
            match self.joy_hold {
                Some(0) => {
                    let d = self.ptr.pos - o;
                    // Past the rim the base slides after the thumb, so it never "runs out".
                    if d.length() > r * 1.6 {
                        o = self.ptr.pos - d.normalize() * r * 1.6;
                        self.joy_origin = Some(o);
                    }
                    let d = self.ptr.pos - o;
                    sprint = d.length() > r * 1.15;
                    let v = d.clamp_length_max(r);
                    knob = o + v;
                    let m = v / r;
                    let mag = ((m.length() - 0.12) / 0.88).clamp(0.0, 1.0);
                    let dir = (right * m.x - fwd * m.y).normalize_or_zero();
                    want = dir * mag.powf(1.4) * speed * if sprint { 2.2 } else { 1.0 };
                    self.ptr.cancel = true;
                }
                Some(1) => want = Vec3::Z * speed * 0.6,
                Some(2) => want = -Vec3::Z * speed * 0.6,
                _ => {}
            }
            let held = self.joy_hold.is_some();
            draw_poly(o.x, o.y, 48, r, 0.0, Color::new(0.08, 0.09, 0.11, if held { 0.55 } else { 0.38 }));
            draw_poly_lines(o.x, o.y, 48, r, 0.0, 2.0 * s, if sprint { Color::new(0.35, 0.9, 0.55, 0.9) } else { Color::new(1.0, 1.0, 1.0, 0.35) });
            // Direction marks.
            for k in 0..4 {
                let a = k as f32 * std::f32::consts::FRAC_PI_2;
                let (dx, dy) = (a.cos(), a.sin());
                let p = vec2(o.x + dx * r * 0.78, o.y + dy * r * 0.78);
                let t = vec2(-dy, dx) * 4.0 * s;
                draw_triangle(p + vec2(dx, dy) * 5.0 * s, p - t, p + t, Color::new(1.0, 1.0, 1.0, 0.3));
            }
            draw_poly(knob.x, knob.y, 36, r * 0.42, 0.0, Color::new(1.0, 1.0, 1.0, if self.joy_hold == Some(0) { 0.88 } else { 0.6 }));
            if sprint {
                self.fonts.draw_centered("Fast", o.x, o.y - r - 12.0 * s, self.fs() * 0.9, Color::new(0.35, 0.9, 0.55, 1.0));
            }
            for (rr, upward, id) in [(up, true, 1u8), (down, false, 2u8)] {
                round_rect(rr, 8.0 * s, Color::new(0.08, 0.09, 0.11, if self.joy_hold == Some(id) { 0.75 } else { 0.45 }));
                let m = rr.center();
                let k = 7.0 * s * if upward { 1.0 } else { -1.0 };
                draw_triangle(vec2(m.x, m.y - k), vec2(m.x - 7.0 * s, m.y + k * 0.6), vec2(m.x + 7.0 * s, m.y + k * 0.6), Color::new(1.0, 1.0, 1.0, 0.85));
            }
        }
        // Glide: speed up and slow down smoothly instead of jerking.
        let rate = if want.length() > self.joy_vel.length() { 10.0 } else { 7.0 };
        self.joy_vel += (want - self.joy_vel) * (1.0 - (-rate * dt).exp());
        if self.joy_vel.length() < 0.01 && want == Vec3::ZERO {
            self.joy_vel = Vec3::ZERO;
        } else {
            self.view.target += self.joy_vel * dt;
            self.view.cam_view = false;
        }
    }

    fn draw_gizmo(&self, rv: &RenderView) {
        let Some(o) = self.gizmo_target() else { return };
        let Some(c) = rv.project(o) else { return };
        let s = self.s();
        let l = self.gizmo_len(rv, o);
        let (drag_axis, dragging) = match &self.drag {
            Drag::Transform(td) => (td.axis, true),
            _ => (None, false),
        };
        let hov = if !self.ptr.touch && !dragging { self.gizmo_hit(rv, self.ptr.pos) } else { None };
        let cols = [Theme::x(), Theme::y(), Theme::z()];
        let axes = [Vec3::X, Vec3::Y, Vec3::Z];
        let t = 2.2 * s;
        let show = |i: Option<usize>| !dragging || drag_axis == i;
        match self.tool {
            Tool::Move | Tool::Scale => {
                for i in 0..3 {
                    if !show(Some(i)) {
                        continue;
                    }
                    let Some(tip) = rv.project(o + axes[i] * l) else { continue };
                    let d = tip - c;
                    if d.length() < 4.0 {
                        continue;
                    }
                    let n = d.normalize();
                    let col = if hov == Some(Some(i)) || dragging { lighten(cols[i], 0.25) } else { cols[i] };
                    let start = c + d * 0.2;
                    draw_line(start.x, start.y, tip.x, tip.y, t, col);
                    let perp = vec2(-n.y, n.x);
                    if self.tool == Tool::Move {
                        let hs = 7.0 * s;
                        draw_triangle(tip + n * hs * 1.6, tip + perp * hs * 0.7, tip - perp * hs * 0.7, col);
                    } else {
                        let b = 5.0 * s;
                        draw_rectangle(tip.x - b, tip.y - b, b * 2.0, b * 2.0, col);
                    }
                }
                if show(None) {
                    let col = if hov == Some(None) { WHITE } else { Color::new(1.0, 1.0, 1.0, 0.8) };
                    draw_circle_lines(c.x, c.y, 8.0 * s, 1.6 * s, col);
                }
            }
            Tool::Rotate => {
                for i in 0..3 {
                    if !show(Some(i)) {
                        continue;
                    }
                    let col = if hov == Some(Some(i)) || dragging { lighten(cols[i], 0.25) } else { cols[i] };
                    let pts = self.ring_points(rv, o, i, l * 0.9);
                    for w in pts.windows(2) {
                        draw_line(w[0].x, w[0].y, w[1].x, w[1].y, t, col);
                    }
                }
                if show(None) {
                    let rr = 1.15 * l / rv.wpp(o);
                    let col = if hov == Some(None) { WHITE } else { Color::new(1.0, 1.0, 1.0, 0.6) };
                    draw_circle_lines(c.x, c.y, rr, 1.4 * s, col);
                }
            }
            Tool::Select => {}
        }
    }

    /// Adjust Last Operation (like Blender's F9 panel): change the settings of the
    /// last mesh tool and see it update.
    fn draw_adjust_last(&mut self, vp: Rect) {
        let Some(last) = self.edit.as_ref().and_then(|e| e.last.as_ref()) else { return };
        if !matches!(self.drag, Drag::None) {
            return;
        }
        let (op, amount, count) = (last.op, last.amount, last.count);
        let (pa, pc) = op.params();
        let s = self.s();
        let rh = if self.ptr.touch || self.mobile { 30.0 } else { 22.0 } * s;
        let rows = pa.is_some() as usize + pc.is_some() as usize;
        let w = 230.0 * s;
        let h = rh * (rows as f32 + 1.0) + 12.0 * s;
        let x = self.toolbar_right.max(vp.x) + 10.0 * s;
        let y = vp.y + vp.h - h - 34.0 * s;
        let r = Rect::new(x, y, w, h);
        self.overlay(r);
        round_rect(r, 6.0 * s, Theme::menu());
        round_rect_outline(r, 6.0 * s, 1.0, Theme::outline());
        self.fonts.draw(&format!("Adjust: {}", op.label()), x + 8.0 * s, y + 6.0 * s + rh / 2.0, self.fs(), Theme::text());
        let close = Rect::new(x + w - rh - 4.0 * s, y + 6.0 * s, rh, rh);
        if self.button(close, "x", false) {
            if let Some(e) = &mut self.edit {
                e.last = None;
            }
            return;
        }
        let mut yy = y + 6.0 * s + rh;
        let bw = rh * 1.2;
        let mut na = amount;
        let mut nc = count;
        for (name, is_amount) in [(pa, true), (pc, false)] {
            let Some(name) = name else { continue };
            self.fonts.draw(name, x + 8.0 * s, yy + rh / 2.0, self.fs() * 0.95, Theme::text_dim());
            let val = if is_amount {
                if op == EditOp::Spin { format!("{:.0}°", amount) } else if op == EditOp::SmoothVerts { format!("{:.2}", amount) } else { format!("{:.3} m", amount) }
            } else {
                format!("{}", count)
            };
            let vx = x + w - 8.0 * s - bw * 2.0 - 70.0 * s;
            self.fonts.draw_centered(&val, vx + 35.0 * s, yy + rh / 2.0, self.fs(), Theme::text());
            let minus = Rect::new(x + w - 8.0 * s - bw * 2.0 - 2.0 * s, yy + 2.0 * s, bw, rh - 4.0 * s);
            let plus = Rect::new(x + w - 8.0 * s - bw, yy + 2.0 * s, bw, rh - 4.0 * s);
            let dn = self.button(minus, "-", false);
            let up = self.button(plus, "+", false);
            if is_amount && (dn || up) {
                na = match op {
                    EditOp::Spin => (amount + if up { 15.0 } else { -15.0 }).clamp(-360.0, 360.0),
                    EditOp::SmoothVerts => (amount + if up { 0.1 } else { -0.1 }).clamp(0.0, 1.0),
                    _ => (amount * if up { 1.25 } else { 0.8 }).max(0.0001),
                };
            }
            if !is_amount && (dn || up) {
                let max = if op == EditOp::Subdivide { 3 } else if op == EditOp::Spin { 128 } else { 32 };
                nc = if up { (count + 1).min(max) } else { count.saturating_sub(1).max(1) };
            }
            yy += rh;
        }
        if na != amount || nc != count {
            self.adjust_last(na, nc);
        }
    }

    fn draw_view_info(&self, vp: Rect) {
        let s = self.s();
        let fs = self.fs() * 0.95;
        let x = self.toolbar_right + 10.0 * s;
        let y = vp.y + self.vp_head() + 14.0 * s;
        let title = if self.view.cam_view {
            "Camera Perspective".to_string()
        } else {
            let p = if self.view.ortho { "Orthographic" } else { "Perspective" };
            format!("{} {}", self.view.axis_name.unwrap_or("User"), p)
        };
        let shadow = Color::new(0.0, 0.0, 0.0, 0.6);
        let name = self.scene.active_obj().map(|o| o.name.clone()).unwrap_or_default();
        let line2 = format!("({}) Collection | {}  |  {} FPS", self.frame, name, get_fps());
        for (i, t) in [title, line2].iter().enumerate() {
            let yy = y + i as f32 * 17.0 * s;
            self.fonts.draw(t, x + 1.0, yy + 1.0, fs, shadow);
            self.fonts.draw(t, x, yy, fs, Theme::text());
        }
        // Live AI progress: what the AI is doing right now.
        if let Some(t) = self.ai_progress_line() {
            let yy = y + 2.0 * 17.0 * s;
            let pulse = 0.6 + 0.4 * (get_time() as f32 * 5.0).sin().abs();
            draw_circle(x + 4.0 * s, yy - 1.0 * s, 4.0 * s, Color::new(0.45, 0.8, 1.0, pulse));
            self.fonts.draw(&t, x + 13.0 * s + 1.0, yy + 1.0, fs, shadow);
            self.fonts.draw(&t, x + 13.0 * s, yy, fs, hex(0x8fd0ff));
        }
        // Transform feedback like Blender's header text.
        if let Drag::Transform(td) = &self.drag {
            if let Some(o) = self.scene.active_obj() {
                let start = td.starts.iter().find(|(i, ..)| Some(*i) == self.scene.active);
                let txt = match (td.tool, start) {
                    (Tool::Rotate, Some((_, _, r0, _))) => {
                        let d = o.rot - *r0;
                        format!("Rotation: {:.1}°  {:.1}°  {:.1}°", d.x, d.y, d.z)
                    }
                    (Tool::Scale, _) => format!("Scale: {:.3}  {:.3}  {:.3}", o.scale.x, o.scale.y, o.scale.z),
                    (_, Some((_, p0, _, _))) => {
                        let d = o.pos - *p0;
                        format!("D: {:.3} m  {:.3} m  {:.3} m", d.x, d.y, d.z)
                    }
                    _ => String::new(),
                };
                let yy = vp.y + vp.h - 18.0 * s;
                self.fonts.draw(&txt, vp.x + 12.0 * s + 1.0, yy + 1.0, fs, shadow);
                self.fonts.draw(&txt, vp.x + 12.0 * s, yy, fs, Theme::text());
            }
        }
    }

    fn draw_viewport_header(&mut self, vp: Rect) {
        let s = self.s();
        let fs = self.fs();
        let h = 30.0 * s;
        let r = Rect::new(vp.x, vp.y, vp.w, h);
        self.overlay(r);
        draw_rectangle(r.x, r.y, r.w, r.h, with_alpha(Theme::header(), 0.96));
        let bh = h - 8.0 * s;
        // Right side controls first, so the left can adapt to what's left.
        let mut rx = r.x + r.w - 6.0 * s;
        let bw = if self.lay.narrow { bh } else { bh * 1.15 };
        let gap = if self.lay.narrow { 4.0 * s } else { 8.0 * s };
        rx -= bw;
        if self.icon_button(Rect::new(rx, r.y + 4.0 * s, bw, bh), Icon::Panel, self.side_visible, true) {
            self.act(Action::ToggleSide);
        }
        rx -= gap;
        for (ic, mode) in [(Icon::Material, Shading::Material), (Icon::Solid, Shading::Solid), (Icon::Wire, Shading::Wire)] {
            rx -= bw;
            if self.icon_button(Rect::new(rx, r.y + 4.0 * s, bw, bh), ic, self.shading == mode, false) {
                self.act(Action::Shade(mode));
            }
        }
        rx -= gap + bw;
        if self.icon_button(Rect::new(rx, r.y + 4.0 * s, bw, bh), Icon::Magnet, self.snap, true) {
            self.act(Action::ToggleSnap);
        }
        let limit = rx - 6.0 * s;

        let mut x = r.x + 6.0 * s;
        let edit = self.in_edit();
        let mode = self.mode();
        let menus: Vec<(&str, MenuId)> = match mode {
            Mode::Edit if self.in_rig() => vec![("View", MenuId::View), ("Select", MenuId::Select), ("Armature", MenuId::Armature)],
            Mode::Edit => vec![("View", MenuId::View), ("Select", MenuId::Select), ("Mesh", MenuId::Mesh)],
            Mode::Sculpt => vec![("View", MenuId::View), ("Sculpt", MenuId::Sculpt)],
            Mode::Paint => vec![("View", MenuId::View), ("Paint", MenuId::Paint)],
            Mode::Pose => vec![("View", MenuId::View), ("Select", MenuId::Select), ("Pose", MenuId::Pose)],
            Mode::Object => vec![("View", MenuId::View), ("Select", MenuId::Select), ("Add", MenuId::Add), ("Object", MenuId::Object)],
        };
        // Mode selector (full label when there's room, icon-only otherwise).
        let mode_label = mode.label();
        let mode_icon = match mode {
            Mode::Edit => Icon::Mesh,
            Mode::Sculpt => Icon::Sculpt,
            Mode::Paint => Icon::Paint,
            Mode::Pose => Icon::Bone,
            Mode::Object => Icon::Object,
        };
        let full_w = self.fonts.width("Texture Paint", fs) + 34.0 * s;
        let mode_w = if self.lay.narrow { bh * 1.3 } else { full_w };
        {
            let mr = Rect::new(x, r.y + 4.0 * s, mode_w, bh);
            let open = matches!(self.menu, Some((MenuId::Mode, _)));
            let hov = self.hover(mr);
            round_rect(mr, 4.0 * s, if open { Theme::active() } else if hov { lighten(Theme::widget(), 0.08) } else { Theme::widget() });
            icon(mode_icon, vec2(mr.x + 11.0 * s, mr.center().y), 12.0 * s, if open { Theme::text() } else { Theme::active() });
            if !self.lay.narrow {
                self.fonts.draw(mode_label, mr.x + 22.0 * s, mr.center().y, fs, Theme::text());
            }
            if self.click(mr) {
                self.open_menu(MenuId::Mode, vec2(mr.x, r.y + h));
            }
            x += mode_w + 6.0 * s;
        }
        let menus_w: f32 = menus.iter().map(|(l, _)| self.fonts.width(l, fs) + if self.lay.narrow { 10.0 } else { 14.0 } * s).sum();
        // On narrow screens the menus matter more than the select-mode buttons (also in the Mesh menu).
        if edit && !self.in_rig() && x + bh * 3.0 + 6.0 * s + menus_w <= limit {
            let sel_mode = self.edit.as_ref().map(|e| e.mode);
            for (ic, m) in [(Icon::SelVert, SelMode::Vert), (Icon::SelEdge, SelMode::Edge), (Icon::SelFace, SelMode::Face)] {
                if x + bh > limit {
                    break;
                }
                if self.icon_button(Rect::new(x, r.y + 4.0 * s, bh, bh), ic, sel_mode == Some(m), false) {
                    self.act(Action::SelMode(m));
                }
                x += bh;
            }
            x += 6.0 * s;
        }
        for (label, id) in menus {
            let w = self.fonts.width(label, fs) + if self.lay.narrow { 10.0 } else { 14.0 } * s;
            if x + w > limit {
                break;
            }
            let br = Rect::new(x, r.y + 4.0 * s, w, bh);
            let open = matches!(self.menu, Some((m, _)) if m == id);
            if self.text_button(br, label, open) {
                self.open_menu(id, vec2(br.x, r.y + h));
            }
            if !self.ptr.touch && self.menu.is_some() && !open && hit(br, self.ptr.pos) && matches!(self.menu, Some((m, _)) if matches!(m, MenuId::View | MenuId::Select | MenuId::Add | MenuId::Object | MenuId::Mesh | MenuId::Sculpt | MenuId::Paint | MenuId::Armature | MenuId::Pose)) {
                self.open_menu(id, vec2(br.x, r.y + h));
            }
            x += w;
        }
    }

    fn draw_toolbar(&mut self, vp: Rect) {
        if self.in_brush_mode() {
            self.draw_brush_toolbar(vp);
            return;
        }
        let s = self.s();
        let b = if self.lay.phone { 38.0 } else if self.ptr.touch || self.mobile { 42.0 } else { 34.0 } * s;
        // Buttons are taller than wide: the name of each tool is written under its icon.
        let bh = b + 9.0 * s;
        let x = vp.x + 6.0 * s;
        let mut y = vp.y + self.vp_head() + 8.0 * s;
        let tools = [(Icon::Select, Tool::Select, "Select"), (Icon::Move, Tool::Move, "Move"), (Icon::Rotate, Tool::Rotate, "Rotate"), (Icon::Scale, Tool::Scale, "Scale")];
        let gap = 2.0 * s;
        let total = tools.len() as f32 * (bh + gap) + 10.0 * s + 5.0 * (bh + gap);
        let avail = vp.h - self.vp_head() - 16.0 * s;
        let one_column = total <= avail;
        let h1 = tools.len() as f32 * (bh + gap) - gap + 6.0 * s;
        let bg = Rect::new(x - 3.0 * s, y - 3.0 * s, b + 6.0 * s, h1);
        round_rect(bg, 6.0 * s, with_alpha(Theme::header(), 0.92));
        self.overlay(bg);
        let tools_y = y;
        for (ic, t, cap) in tools {
            if self.icon_button_cap(Rect::new(x, y, b, bh), ic, cap, self.tool == t) {
                self.act(Action::Tool(t));
            }
            y += bh + gap;
        }
        let acts: Vec<(Icon, Option<Action>, &str)> = if self.in_rig_edit() {
            vec![(Icon::Extrude, Some(Action::BoneExtrude), "Extrude"), (Icon::Plus, Some(Action::BoneAdd), "Bone"), (Icon::Trash, Some(Action::Delete), "Delete"), (Icon::Object, Some(Action::SetMode(Mode::Object)), "Done")]
        } else if self.in_pose() {
            vec![(Icon::Key, Some(Action::InsertKey), "Key"), (Icon::Undo, Some(Action::ClearPose), "Reset"), (Icon::Object, Some(Action::SetMode(Mode::Object)), "Done")]
        } else if self.in_edit() {
            vec![(Icon::Extrude, Some(Action::Edit(EditOp::Extrude)), "Extrude"), (Icon::Wrench, Some(Action::OpenMenu(MenuId::Mesh)), "Tools"), (Icon::Trash, Some(Action::Delete), "Delete"), (Icon::Object, Some(Action::ToggleEdit), "Done")]
        } else {
            vec![(Icon::Plus, None, "Add"), (Icon::Duplicate, Some(Action::Duplicate), "Copy"), (Icon::Wrench, Some(Action::OpenMenu(MenuId::ObjTools)), "Tools"), (Icon::Trash, Some(Action::Delete), "Delete"), (Icon::Key, Some(Action::InsertKey), "Key")]
        };
        let (ax, mut ay) = if one_column { (x, y + 10.0 * s) } else { (x + b + 12.0 * s, tools_y) };
        let bg = Rect::new(ax - 3.0 * s, ay - 3.0 * s, b + 6.0 * s, acts.len() as f32 * (bh + gap) - gap + 6.0 * s);
        self.toolbar_right = x + b + 3.0 * s;
        if bg.y + bg.h > vp.y + vp.h {
            return;
        }
        self.toolbar_right = bg.x + bg.w;
        round_rect(bg, 6.0 * s, with_alpha(Theme::header(), 0.92));
        self.overlay(bg);
        for (ic, a, cap) in acts {
            let br = Rect::new(ax, ay, b, bh);
            let open = a.is_none() && matches!(self.menu, Some((MenuId::Add, _)));
            if self.icon_button_cap(br, ic, cap, open) {
                match a {
                    Some(a) => self.act(a),
                    None => self.open_menu(MenuId::Add, vec2(br.x + br.w + 4.0 * s, br.y)),
                }
            }
            ay += bh + gap;
        }
    }

    /// Left toolbar in Sculpt / Texture Paint: brushes, then stroke options.
    fn draw_brush_toolbar(&mut self, vp: Rect) {
        let s = self.s();
        let b = if self.ptr.touch || self.mobile { 40.0 } else { 32.0 } * s;
        let gap = 2.0 * s;
        let x = vp.x + 6.0 * s;
        let y0 = vp.y + self.vp_head() + 8.0 * s;
        let sculpt = self.sculpt_obj.is_some();
        let brushes: Vec<(Icon, Action, bool)> = if sculpt {
            SculptBrush::ALL.iter().map(|&br| (br.icon(), Action::Sculpt(br), self.brushes.sculpt == br)).collect()
        } else {
            PaintBrush::ALL.iter().map(|&br| (br.icon(), Action::Paint(br), self.brushes.paint == br)).collect()
        };
        let opts: Vec<(Icon, Action, bool)> = if sculpt {
            vec![
                (Icon::Minus, Action::ToggleInvert, self.brushes.invert),
                (Icon::Mirror, Action::ToggleSymmetry, self.brushes.symmetry_x),
                (Icon::Grid, Action::SculptDetail, false),
                (Icon::Object, Action::SetMode(Mode::Object), false),
            ]
        } else {
            vec![(Icon::Palette, Action::NewTexture, false), (Icon::Save, Action::SaveTexture, false), (Icon::Object, Action::SetMode(Mode::Object), false)]
        };
        let avail = vp.h - 46.0 * s;
        // Shrink the buttons on short viewports so every brush stays reachable.
        let most = brushes.len().max(opts.len()) as f32;
        let b = b.min(((avail - 6.0 * s) / most - gap).max(18.0 * s));
        let col_h = |n: usize| n as f32 * (b + gap) - gap + 6.0 * s;
        let one_column = col_h(brushes.len()) + 10.0 * s + col_h(opts.len()) <= avail;
        let mut groups = vec![(x, y0, brushes)];
        if one_column {
            groups.push((x, y0 + col_h(groups[0].2.len()) + 10.0 * s, opts));
        } else {
            groups.push((x + b + 12.0 * s, y0, opts));
        }
        self.toolbar_right = x + b + 3.0 * s;
        for (gx, gy, items) in groups {
            let bg = Rect::new(gx - 3.0 * s, gy - 3.0 * s, b + 6.0 * s, col_h(items.len()));
            if bg.y + bg.h > vp.y + vp.h {
                continue;
            }
            self.toolbar_right = self.toolbar_right.max(bg.x + bg.w);
            round_rect(bg, 6.0 * s, with_alpha(Theme::header(), 0.92));
            self.overlay(bg);
            let mut y = gy;
            for (ic, a, on) in items {
                if self.icon_button(Rect::new(gx, y, b, b), ic, on, true) {
                    self.act(a);
                }
                y += b + gap;
            }
        }
    }

    fn draw_nav(&mut self, vp: Rect) {
        let s = self.s();
        let rad = if self.lay.narrow { 36.0 } else { 40.0 } * s;
        let c = vec2(vp.x + vp.w - rad - 10.0 * s, vp.y + self.vp_head() + rad + 8.0 * s);
        let area = Rect::new(c.x - rad, c.y - rad, rad * 2.0, rad * 2.0);
        self.overlay(area);
        let rv = self.main_render_view();
        let hov_area = self.hover(area) && (self.ptr.pos - c).length() < rad;
        if hov_area || matches!(self.drag, Drag::NavOrbit) {
            draw_circle(c.x, c.y, rad, Color::new(1.0, 1.0, 1.0, 0.12));
        }
        // Axis balls sorted back to front.
        let axes = [
            (Vec3::X, Theme::x(), "X"),
            (Vec3::Y, Theme::y(), "Y"),
            (Vec3::Z, Theme::z(), "Z"),
            (-Vec3::X, Theme::x(), ""),
            (-Vec3::Y, Theme::y(), ""),
            (-Vec3::Z, Theme::z(), ""),
        ];
        let mut balls: Vec<(f32, Vec2, Vec3, Color, &str)> = axes
            .iter()
            .map(|(a, col, l)| {
                let p = c + vec2(a.dot(rv.right), -a.dot(rv.up)) * rad * 0.72;
                (a.dot(rv.fwd), p, *a, *col, *l)
            })
            .collect();
        balls.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
        let br = 9.5 * s;
        let mut clicked_axis = None;
        for (_, p, a, col, label) in &balls {
            let positive = !label.is_empty();
            if positive {
                draw_line(c.x, c.y, p.x, p.y, 2.0 * s, *col);
            }
            let hov = !self.ptr.touch && (self.ptr.pos - *p).length() < br && hov_area;
            if positive {
                draw_circle(p.x, p.y, br, if hov { lighten(*col, 0.3) } else { *col });
                self.fonts.draw_centered(label, p.x, p.y, 11.0 * s, hex(0x111111));
            } else {
                draw_circle(p.x, p.y, br * 0.8, with_alpha(*col, if hov { 0.7 } else { 0.35 }));
                draw_circle_lines(p.x, p.y, br * 0.8, 1.2 * s, *col);
            }
            let hr = Rect::new(p.x - br * 1.3, p.y - br * 1.3, br * 2.6, br * 2.6);
            if self.click(hr) {
                clicked_axis = Some(*a);
            }
        }
        if let Some(a) = clicked_axis {
            self.view_axis(a);
        }
        if self.press_in(area) && matches!(self.drag, Drag::None) {
            self.drag = Drag::Pending { origin: PanelId::Other, hit_selected: false };
            self.nav_press = 1;
        }

        // Navigation buttons below the gizmo.
        let bs = if self.ptr.touch || self.mobile { 34.0 } else { 28.0 } * s;
        let mut y = c.y + rad + 8.0 * s;
        let items: &[(Icon, u8)] = if self.lay.phone {
            &[(Icon::Zoom, 2u8), (Icon::Hand, 3u8), (Icon::CameraView, 4u8), (Icon::Persp, 5u8), (Icon::Frame, 6u8)]
        } else {
            &[(Icon::Zoom, 2u8), (Icon::Hand, 3u8), (Icon::CameraView, 4u8), (Icon::Grid, 5u8)]
        };
        for &(ic, id) in items {
            if y + bs > vp.y + vp.h - 4.0 * s {
                break;
            }
            let r = Rect::new(c.x - bs / 2.0, y, bs, bs);
            self.overlay(r);
            let active = match id {
                2 => matches!(self.drag, Drag::NavZoom),
                3 => matches!(self.drag, Drag::NavPan),
                4 => self.view.cam_view,
                6 => false,
                _ => self.view.ortho,
            };
            let hov = self.hover(r);
            if self.lay.phone {
                // One joined bar: a dark pill behind all the buttons.
                if id == items[0].1 {
                    let n = items.iter().filter(|it| it.1 >= id).count() as f32;
                    let full = (n * (bs + 6.0 * s) - 6.0 * s).min(vp.y + vp.h - 4.0 * s - y);
                    round_rect(Rect::new(r.x - 3.0 * s, y - 3.0 * s, bs + 6.0 * s, full + 6.0 * s), (bs + 6.0 * s) / 2.0, Color::new(0.0, 0.0, 0.0, 0.32));
                }
                if active || hov {
                    draw_circle(r.center().x, r.center().y, bs / 2.0, if active { Theme::accent() } else { Color::new(1.0, 1.0, 1.0, 0.18) });
                }
            } else {
                draw_circle(r.center().x, r.center().y, bs / 2.0, if active { Theme::accent() } else if hov { Color::new(1.0, 1.0, 1.0, 0.25) } else { Color::new(0.0, 0.0, 0.0, 0.25) });
            }
            icon(ic, r.center(), bs * 0.5, Theme::text());
            // Name to the left of the button.
            let cap = match id {
                2 => "Zoom",
                3 => "Pan",
                4 => "Camera",
                6 => "Focus",
                _ => if self.view.ortho { "Flat" } else { "3D" },
            };
            let cfs = 10.0 * s;
            let cw = self.fonts.width(cap, cfs);
            let cr = Rect::new(r.x - cw - 14.0 * s, r.center().y - 8.0 * s, cw + 8.0 * s, 16.0 * s);
            round_rect(cr, 4.0 * s, Color::new(0.0, 0.0, 0.0, 0.4));
            self.fonts.draw(cap, cr.x + 4.0 * s, cr.center().y, cfs, Theme::text_dim());
            if self.press_in(r) && matches!(self.drag, Drag::None) {
                self.drag = Drag::Pending { origin: PanelId::Other, hit_selected: false };
                self.nav_press = id;
            }
            if self.click(r) {
                match id {
                    2 => self.zoom_view(1.0),
                    3 => self.act(Action::FrameSel),
                    4 => self.act(Action::ViewCamera),
                    6 => self.act(Action::FrameSel),
                    _ => self.act(Action::TogglePersp),
                }
            }
            y += bs + 6.0 * s;
        }
        // Convert a pending press on the nav widgets into a drag once it moves.
        if self.ptr.moved && matches!(self.drag, Drag::Pending { origin: PanelId::Other, .. }) && self.field_press.is_none() {
            match self.nav_press {
                1 => self.drag = Drag::NavOrbit,
                2 => self.drag = Drag::NavZoom,
                3 => self.drag = Drag::NavPan,
                _ => {}
            }
        }
        if !self.ptr.down {
            self.nav_press = 0;
        }
    }

    // ------------------------------------------------------------------ side panels

    pub fn draw_panels(&mut self) {
        if self.lay.phone {
            return self.draw_phone_panel();
        }
        if !self.side_visible {
            return;
        }
        let s = self.s();
        if self.lay.narrow {
            let b = self.lay.bottom;
            if b.h <= 0.0 {
                return;
            }
            round_rect(b, 6.0 * s, Theme::region());
            let tab_h = 30.0 * s;
            let tabs = [("Outliner", PanelId::Outliner, Icon::Collection), ("Properties", PanelId::Props, Icon::Object)];
            let tw = b.w / 2.0;
            for (i, (label, id, ic)) in tabs.iter().enumerate() {
                let tr = Rect::new(b.x + i as f32 * tw, b.y, tw, tab_h);
                let active = self.narrow_tab == *id;
                round_rect(Rect::new(tr.x + 3.0 * s, tr.y + 3.0 * s, tr.w - 6.0 * s, tr.h - 5.0 * s), 5.0 * s, if active { Theme::panel() } else { Theme::header() });
                let w = self.fonts.width(label, self.fs()) + 20.0 * s;
                icon(*ic, vec2(tr.center().x - w / 2.0 + 6.0 * s, tr.center().y), 13.0 * s, if active { Theme::text() } else { Theme::text_dim() });
                self.fonts.draw(label, tr.center().x - w / 2.0 + 18.0 * s, tr.center().y, self.fs(), if active { Theme::text() } else { Theme::text_dim() });
                if self.click(tr) {
                    self.narrow_tab = *id;
                }
            }
            if self.narrow_tab == PanelId::Outliner {
                self.draw_outliner(self.lay.outliner, false);
            } else {
                self.draw_properties(self.lay.props, false);
            }
        } else {
            let o = self.lay.outliner;
            if o.w > 0.0 {
                round_rect(o, 6.0 * s, Theme::region());
                self.draw_outliner(o, true);
                let p = self.lay.props;
                round_rect(p, 6.0 * s, Theme::region());
                self.draw_properties(p, true);
            }
        }
    }

    fn scroll_area(&mut self, id: PanelId, area: Rect, content_h: f32) -> f32 {
        let key = id as u8;
        let max = (content_h - area.h).max(0.0);
        let mut sc = *self.scroll.get(&key).unwrap_or(&0.0);
        if self.press_in(area) && matches!(self.drag, Drag::None) {
            self.drag = Drag::Pending { origin: id, hit_selected: false };
        }
        if let Drag::Pending { origin, .. } = self.drag {
            if origin == id && self.ptr.moved {
                let d = self.ptr.pos - self.ptr.press_pos;
                let field_wants = self.field_press.is_some() && d.x.abs() > d.y.abs();
                if !field_wants {
                    self.drag = Drag::Scroll(id);
                    sc -= d.y;
                }
            }
        }
        if let Drag::Scroll(pid) = self.drag {
            if pid == id {
                sc -= self.ptr.delta.y;
            }
        }
        if self.ptr.wheel != 0.0 && hit(area, self.ptr.pos) && self.input_layer(self.ptr.pos) == self.layer {
            sc -= self.ptr.wheel * 40.0 * self.s();
        }
        sc = sc.clamp(0.0, max);
        self.scroll.insert(key, sc);
        if max > 0.0 {
            let s = self.s();
            let th = (area.h * area.h / content_h).max(20.0 * s);
            let ty = area.y + (area.h - th) * (sc / max);
            round_rect(Rect::new(area.x + area.w - 5.0 * s, ty, 3.0 * s, th), 1.5 * s, Color::new(1.0, 1.0, 1.0, 0.18));
        }
        sc
    }

    fn editor_header(&mut self, r: Rect, ic: Icon, title: &str) {
        let s = self.s();
        draw_rectangle(r.x + 3.0 * s, r.y + r.h - 1.0, r.w - 6.0 * s, 1.0, Theme::gap());
        icon(ic, vec2(r.x + 14.0 * s, r.center().y), 13.0 * s, Theme::text_dim());
        self.fonts.draw(title, r.x + 28.0 * s, r.center().y, self.fs(), Theme::text());
    }

    pub(crate) fn draw_outliner(&mut self, area: Rect, header: bool) {
        let s = self.s();
        let mut content = area;
        if header {
            let hr = Rect::new(area.x, area.y, area.w, 28.0 * s);
            self.editor_header(hr, Icon::Collection, "Outliner");
            content = Rect::new(area.x, area.y + hr.h, area.w, area.h - hr.h);
        }
        let row = if self.ptr.touch || self.mobile { 30.0 } else { 22.0 } * s;
        let n = self.scene.objects.len();
        let content_h = (n as f32 + 2.0) * row + 8.0 * s;
        let sc = self.scroll_area(PanelId::Outliner, content, content_h);
        clip(Some(content));
        self.clip_r = Some(content);
        let fs = self.fs();
        let mut y = content.y + 4.0 * s - sc;
        let x = content.x + 4.0 * s;
        let w = content.w - 12.0 * s;
        // Scene Collection / Collection rows
        icon(Icon::Collection, vec2(x + 12.0 * s, y + row / 2.0), 13.0 * s, Theme::text());
        self.fonts.draw("Scene Collection", x + 26.0 * s, y + row / 2.0, fs, Theme::text());
        y += row;
        icon(Icon::Collection, vec2(x + 30.0 * s, y + row / 2.0), 13.0 * s, Theme::text());
        self.fonts.draw("Collection", x + 44.0 * s, y + row / 2.0, fs, Theme::text());
        y += row;
        let mut select: Option<usize> = None;
        let mut toggle_vis: Option<usize> = None;
        for i in 0..n {
            // Only rows on screen cost anything (builds have hundreds of parts).
            if y + row < content.y || y > content.y + content.h {
                y += row;
                continue;
            }
            let r = Rect::new(x, y, w, row);
            let o = &self.scene.objects[i];
            let active = self.scene.active == Some(i);
            if active && o.selected {
                round_rect(r, 3.0 * s, with_alpha(Theme::accent(), 0.6));
            } else if o.selected {
                round_rect(r, 3.0 * s, with_alpha(Theme::accent(), 0.35));
            } else if i % 2 == 1 {
                draw_rectangle(r.x, r.y, r.w, r.h, Color::new(1.0, 1.0, 1.0, 0.02));
            }
            let (ic, col) = kind_icon(o.kind);
            let alpha = if o.visible { 1.0 } else { 0.4 };
            draw_line(x + 30.0 * s, y, x + 30.0 * s, y + row / 2.0, 1.0, Color::new(1.0, 1.0, 1.0, 0.12));
            icon(ic, vec2(x + 48.0 * s, y + row / 2.0), 13.0 * s, with_alpha(col, alpha));
            let name = o.name.clone();
            let keys = !o.keys.is_empty();
            let visible = o.visible;
            let eye = Rect::new(r.x + r.w - row, y, row, row);
            self.fonts.draw_fit(&name, x + 62.0 * s, y + row / 2.0, fs, w - 62.0 * s - row - 16.0 * s, with_alpha(Theme::text(), alpha));
            if keys {
                diamond(vec2(eye.x - 8.0 * s, y + row / 2.0), 4.0 * s, Theme::key());
            }
            icon(if visible { Icon::Eye } else { Icon::EyeOff }, eye.center(), 14.0 * s, if visible { Theme::text() } else { Theme::text_dim() });
            if self.click(eye) {
                toggle_vis = Some(i);
            } else if self.click(r) {
                select = Some(i);
            }
            y += row;
        }
        clip(None);
        self.clip_r = None;
        if let Some(i) = toggle_vis {
            let o = &mut self.scene.objects[i];
            o.visible = !o.visible;
            if !o.visible {
                o.selected = false;
            }
        }
        if let Some(i) = select {
            let shift = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::LeftControl);
            if !shift {
                self.scene.deselect_all();
            }
            let o = &mut self.scene.objects[i];
            o.selected = true;
            self.scene.active = Some(i);
        }
    }

    pub(crate) fn draw_properties(&mut self, area: Rect, header: bool) {
        let s = self.s();
        let mut area = area;
        if header {
            let hr = Rect::new(area.x, area.y, area.w, 28.0 * s);
            let name = self.scene.active_obj().map(|o| o.name.clone()).unwrap_or_else(|| "Scene".into());
            self.editor_header(hr, Icon::Object, &format!("Properties  ›  {}", name));
            area = Rect::new(area.x, area.y + hr.h, area.w, area.h - hr.h);
        }
        // Vertical tab column
        let tab_w = if self.ptr.touch || self.mobile { 38.0 } else { 30.0 } * s;
        let col = Rect::new(area.x, area.y, tab_w, area.h);
        draw_rectangle(col.x + 2.0 * s, col.y + 2.0 * s, col.w - 2.0 * s, col.h - 6.0 * s, Theme::row());
        let data_icon = match self.scene.active_obj().map(|o| o.kind) {
            Some(Kind::Light) => Icon::Light,
            Some(Kind::Camera) => Icon::Camera,
            Some(Kind::Empty) => Icon::Empty,
            Some(Kind::Armature) => Icon::Bone,
            _ => Icon::Sphere,
        };
        let mut tabs = vec![(PropTab::Render, Icon::Render, hex(0xb0b0b0)), (PropTab::World, Icon::World, hex(0xd65a5a)), (PropTab::Object, Icon::Object, hex(0xf2994a)), (PropTab::Modifiers, Icon::Wrench, hex(0x5f9bd6)), (PropTab::Data, data_icon, hex(0xe06666))];
        let arm = self.scene.active_obj().map_or(false, |o| o.armature.is_some());
        if arm {
            tabs.retain(|t| t.0 != PropTab::Modifiers);
            tabs.push((PropTab::Bone, Icon::Bone, hex(0x7fb0e0)));
        } else if self.prop_tab == PropTab::Bone {
            self.prop_tab = PropTab::Object;
        }
        tabs.push((PropTab::Physics, Icon::Physics, hex(0x4fc3a1)));
        tabs.push((PropTab::Game, Icon::Play, hex(0x6bcf63)));
        if self.in_brush_mode() {
            tabs.insert(0, (PropTab::Tool, if self.sculpt_obj.is_some() { Icon::Sculpt } else { Icon::Paint }, hex(0xd9a35f)));
        } else if self.prop_tab == PropTab::Tool {
            self.prop_tab = PropTab::Object;
        }
        let mut ty = area.y + 6.0 * s;
        for (t, ic, c) in tabs {
            let r = Rect::new(col.x + 4.0 * s, ty, tab_w - 6.0 * s, tab_w - 6.0 * s);
            if self.prop_tab == t {
                round_rect(r, 4.0 * s, Theme::panel());
            } else if self.hover(r) {
                round_rect(r, 4.0 * s, Theme::row_hover());
            }
            icon(ic, r.center(), r.w * 0.5, c);
            if self.click(r) {
                self.prop_tab = t;
            }
            ty += r.h + 4.0 * s;
        }
        let content = Rect::new(area.x + tab_w + 2.0 * s, area.y, area.w - tab_w - 2.0 * s, area.h);
        let key = PanelId::Props as u8;
        let prev_total = *self.scroll.get(&(key + 100)).unwrap_or(&content.h);
        let sc = self.scroll_area(PanelId::Props, content, prev_total);
        clip(Some(content));
        self.clip_r = Some(content);
        let x = content.x + 6.0 * s;
        let w = content.w - 14.0 * s;
        let mut y = content.y + 6.0 * s - sc;
        let y0 = y;
        match self.prop_tab {
            PropTab::Object => self.props_object(x, &mut y, w),
            PropTab::Data => self.props_data(x, &mut y, w),
            PropTab::Modifiers => self.props_modifiers(x, &mut y, w),
            PropTab::Tool => self.props_tool(x, &mut y, w),
            PropTab::Bone => self.props_bone(x, &mut y, w),
            PropTab::Physics => self.props_physics(x, &mut y, w),
            PropTab::Game => self.props_game(x, &mut y, w),
            PropTab::World => self.props_world(x, &mut y, w),
            PropTab::Render => self.props_render(x, &mut y, w),
        }
        clip(None);
        self.clip_r = None;
        self.scroll.insert(key + 100, y - y0 + 20.0 * s);
    }

    pub fn row_h(&self) -> f32 {
        if self.ptr.touch || self.mobile { 28.0 * self.s() } else { 22.0 * self.s() }
    }

    pub fn label_w(&self, w: f32) -> f32 {
        (w * 0.36).min(110.0 * self.s())
    }

    fn props_object(&mut self, x: f32, y: &mut f32, w: f32) {
        let s = self.s();
        let rh = self.row_h();
        let Some(ai) = self.scene.active else {
            self.fonts.draw("No active object", x + 8.0 * s, *y + rh / 2.0, self.fs(), Theme::text_dim());
            *y += rh;
            return;
        };
        if ai >= self.scene.objects.len() {
            return;
        }
        // Name box
        let nr = Rect::new(x, *y, w, rh);
        round_rect(nr, 4.0 * s, Theme::field());
        icon(Icon::Object, vec2(nr.x + 12.0 * s, nr.center().y), 12.0 * s, Theme::active());
        let name = self.scene.objects[ai].name.clone();
        self.fonts.draw(&name, nr.x + 26.0 * s, nr.center().y, self.fs(), Theme::text());
        *y += rh + 8.0 * s;

        let hh = rh;
        if self.panel_header(Rect::new(x, *y, w, hh), "Transform") {
            *y += hh + 6.0 * s;
            let lw = self.label_w(w);
            let fw = w - lw - 22.0 * s;
            let fx = x + lw;
            let frame = self.frame;
            let animated = !self.scene.objects[ai].keys.is_empty();
            let on_key = self.scene.objects[ai].has_key_at(frame);
            let tint = if on_key { Some(hex(0x6b5f1f)) } else if animated { Some(hex(0x2b5a2b)) } else { None };
            let groups: [(&str, usize); 3] = [("Location", 0), ("Rotation", 1), ("Scale", 2)];
            for (gname, g) in groups {
                for (k, axis) in ["X", "Y", "Z"].iter().enumerate() {
                    let o = &self.scene.objects[ai];
                    let v = match g {
                        0 => o.pos[k],
                        1 => o.rot[k],
                        _ => o.scale[k],
                    };
                    if k == 0 {
                        self.fonts.draw_right(gname, fx - 8.0 * s, *y + rh / 2.0, self.fs(), Theme::text_dim());
                    }
                    let r = Rect::new(fx, *y, fw, rh);
                    let id = format!("obj.{}.{}", g, k);
                    let res = match g {
                        0 => self.field(&id, r, axis, v, 0.01, 0.1, 4, "m", -1e5, 1e5, tint),
                        1 => self.field(&id, r, axis, v, 0.5, 5.0, 1, "°", -1e5, 1e5, tint),
                        _ => self.field(&id, r, axis, v, 0.005, 0.1, 3, "", -1e4, 1e4, tint),
                    };
                    // Keyframe decorator
                    let dc = vec2(fx + fw + 11.0 * s, *y + rh / 2.0);
                    let dr = Rect::new(dc.x - 10.0 * s, *y, 20.0 * s, rh);
                    if on_key {
                        diamond(dc, 5.0 * s, Theme::key());
                    } else {
                        diamond(dc, 5.0 * s, Theme::text_dim());
                        diamond(dc, 3.5 * s, Theme::region());
                    }
                    if self.click(dr) {
                        let was_sel = self.scene.objects[ai].selected;
                        self.scene.objects[ai].selected = true;
                        self.act(Action::InsertKey);
                        self.scene.objects[ai].selected = was_sel;
                    }
                    if let Some(nv) = res {
                        let o = &mut self.scene.objects[ai];
                        match g {
                            0 => o.pos[k] = nv,
                            1 => o.rot[k] = nv,
                            _ => o.scale[k] = nv,
                        }
                        if self.autokey {
                            let f = self.frame;
                            self.scene.objects[ai].insert_key(f);
                        }
                    }
                    *y += rh + 2.0 * s;
                }
                if g == 1 {
                    self.fonts.draw_right("Mode", fx - 8.0 * s, *y + rh / 2.0, self.fs(), Theme::text_dim());
                    round_rect(Rect::new(fx, *y, fw, rh), 4.0 * s, Theme::widget());
                    self.fonts.draw("XYZ Euler", fx + 10.0 * s, *y + rh / 2.0, self.fs(), Theme::text());
                    *y += rh + 2.0 * s;
                }
                *y += 6.0 * s;
            }
        } else {
            *y += hh + 4.0 * s;
        }

        if self.panel_header(Rect::new(x, *y, w, hh), "Visibility") {
            *y += hh + 6.0 * s;
            let vis = self.scene.objects[ai].visible;
            if self.checkbox(Rect::new(x + self.label_w(w), *y, w - self.label_w(w), rh), "Show in Viewports", vis) {
                let o = &mut self.scene.objects[ai];
                o.visible = !o.visible;
            }
            *y += rh + 8.0 * s;
        } else {
            *y += hh + 4.0 * s;
        }

        if self.panel_header(Rect::new(x, *y, w, hh), "Animation") {
            *y += hh + 6.0 * s;
            let bw = (w - 6.0 * s) / 2.0;
            if self.button(Rect::new(x, *y, bw, rh), "Insert Keyframe", false) {
                let was = self.scene.objects[ai].selected;
                self.scene.objects[ai].selected = true;
                self.act(Action::InsertKey);
                self.scene.objects[ai].selected = was;
            }
            if self.button(Rect::new(x + bw + 6.0 * s, *y, bw, rh), "Clear Keyframes", false) {
                self.push_undo();
                self.scene.objects[ai].keys.clear();
            }
            *y += rh + 6.0 * s;
            let n = self.scene.objects[ai].keys.len();
            self.fonts.draw(&format!("Keyframes: {}", n), x + 8.0 * s, *y + rh / 2.0, self.fs(), Theme::text_dim());
            *y += rh;
            let ak = self.autokey;
            if self.checkbox(Rect::new(x + 4.0 * s, *y, w, rh), "Auto Keying", ak) {
                self.act(Action::ToggleAutokey);
            }
            *y += rh + 8.0 * s;
        } else {
            *y += hh + 4.0 * s;
        }
    }

    fn props_data(&mut self, x: f32, y: &mut f32, w: f32) {
        let s = self.s();
        let rh = self.row_h();
        let Some(ai) = self.scene.active.filter(|&i| i < self.scene.objects.len()) else {
            self.fonts.draw("No active object", x + 8.0 * s, *y + rh / 2.0, self.fs(), Theme::text_dim());
            *y += rh;
            return;
        };
        let kind = self.scene.objects[ai].kind;
        let lw = self.label_w(w);
        let fx = x + lw;
        let fw = w - lw;
        match kind {
            Kind::Armature => self.props_armature(ai, x, y, w),
            Kind::Empty => {
                self.fonts.draw("Empties have no data", x + 8.0 * s, *y + rh / 2.0, self.fs(), Theme::text_dim());
                *y += rh;
            }
            Kind::Camera => {
                if self.panel_header(Rect::new(x, *y, w, rh), "Lens") {
                    *y += rh + 6.0 * s;
                    self.fonts.draw_right("Type", fx - 8.0 * s, *y + rh / 2.0, self.fs(), Theme::text_dim());
                    round_rect(Rect::new(fx, *y, fw, rh), 4.0 * s, Theme::widget());
                    self.fonts.draw("Perspective", fx + 10.0 * s, *y + rh / 2.0, self.fs(), Theme::text());
                    *y += rh + 2.0 * s;
                    self.fonts.draw_right("Focal Length", fx - 8.0 * s, *y + rh / 2.0, self.fs(), Theme::text_dim());
                    let v = self.scene.objects[ai].lens;
                    if let Some(nv) = self.field("cam.lens", Rect::new(fx, *y, fw, rh), "", v, 0.2, 5.0, 0, "mm", 4.0, 400.0, None) {
                        self.scene.objects[ai].lens = nv;
                    }
                    *y += rh + 8.0 * s;
                } else {
                    *y += rh + 4.0 * s;
                }
                if self.panel_header(Rect::new(x, *y, w, rh), "Camera") {
                    *y += rh + 6.0 * s;
                    if self.button(Rect::new(x, *y, w, rh), "Look Through Camera", self.view.cam_view) {
                        self.act(Action::ViewCamera);
                    }
                    *y += rh + 4.0 * s;
                    if self.button(Rect::new(x, *y, w, rh), "Align Camera to View", false) {
                        self.act(Action::AlignCamera);
                    }
                    *y += rh + 4.0 * s;
                    if self.button(Rect::new(x, *y, w, rh), "Render Image", false) {
                        self.act(Action::Render);
                    }
                    *y += rh + 8.0 * s;
                } else {
                    *y += rh + 4.0 * s;
                }
            }
            Kind::Light => {
                if self.panel_header(Rect::new(x, *y, w, rh), "Light") {
                    *y += rh + 6.0 * s;
                    self.fonts.draw_right("Type", fx - 8.0 * s, *y + rh / 2.0, self.fs(), Theme::text_dim());
                    round_rect(Rect::new(fx, *y, fw, rh), 4.0 * s, Theme::widget());
                    self.fonts.draw("Point", fx + 10.0 * s, *y + rh / 2.0, self.fs(), Theme::text());
                    *y += rh + 6.0 * s;
                    let c = self.scene.objects[ai].color;
                    if let Some(nc) = self.color_swatch_row(x, y, w, "light", c) {
                        self.scene.objects[ai].color = nc;
                    }
                    self.fonts.draw_right("Power", fx - 8.0 * s, *y + rh / 2.0, self.fs(), Theme::text_dim());
                    let v = self.scene.objects[ai].energy;
                    if let Some(nv) = self.field("light.power", Rect::new(fx, *y, fw, rh), "", v, 5.0, 100.0, 0, "W", 0.0, 100000.0, None) {
                        self.scene.objects[ai].energy = nv;
                    }
                    *y += rh + 2.0 * s;
                    self.fonts.draw_right("Radius", fx - 8.0 * s, *y + rh / 2.0, self.fs(), Theme::text_dim());
                    let v = self.scene.objects[ai].radius;
                    if let Some(nv) = self.field("light.radius", Rect::new(fx, *y, fw, rh), "", v, 0.005, 0.05, 2, "m", 0.0, 50.0, None) {
                        self.scene.objects[ai].radius = nv;
                    }
                    *y += rh + 8.0 * s;
                } else {
                    *y += rh + 4.0 * s;
                }
            }
            _ => {
                if self.panel_header(Rect::new(x, *y, w, rh), "Geometry") {
                    *y += rh + 6.0 * s;
                    let (nv, nf) = self.scene.objects[ai].mesh.as_ref().map(|m| (m.verts.len(), m.faces.len())).unwrap_or((0, 0));
                    self.fonts.draw(&format!("{} vertices · {} faces", nv, nf), x + 8.0 * s, *y + rh / 2.0, self.fs(), Theme::text_dim());
                    *y += rh + 2.0 * s;
                    let sm = self.scene.objects[ai].smooth;
                    if self.checkbox(Rect::new(x + 4.0 * s, *y, w, rh), "Shade Smooth", sm) {
                        self.act(Action::ShadeSmooth(!sm));
                    }
                    *y += rh + 4.0 * s;
                    let label = if self.in_edit() { "Back to Object Mode" } else { "Edit Mesh (Tab)" };
                    if self.button(Rect::new(x, *y, w, rh), label, self.in_edit()) {
                        self.act(Action::ToggleEdit);
                    }
                    *y += rh + 8.0 * s;
                } else {
                    *y += rh + 4.0 * s;
                }
                // Material slot
                let sr = Rect::new(x, *y, w, rh);
                round_rect(sr, 4.0 * s, Theme::field());
                icon(Icon::Sphere, vec2(sr.x + 12.0 * s, sr.center().y), 12.0 * s, self.scene.objects[ai].color);
                let mname = format!("Material.{}", self.scene.objects[ai].name);
                self.fonts.draw_fit(&mname, sr.x + 26.0 * s, sr.center().y, self.fs(), sr.w - 30.0 * s, Theme::text());
                *y += rh + 8.0 * s;
                if self.panel_header(Rect::new(x, *y, w, rh), "Surface") {
                    *y += rh + 6.0 * s;
                    self.fonts.draw_right("Surface", fx - 8.0 * s, *y + rh / 2.0, self.fs(), Theme::text_dim());
                    round_rect(Rect::new(fx, *y, fw, rh), 4.0 * s, Theme::widget());
                    icon(Icon::Sphere, vec2(fx + 11.0 * s, *y + rh / 2.0), 11.0 * s, hex(0x5fb86b));
                    self.fonts.draw("Principled BSDF", fx + 22.0 * s, *y + rh / 2.0, self.fs(), Theme::text());
                    *y += rh + 8.0 * s;
                    let c = self.scene.objects[ai].color;
                    if let Some(nc) = self.color_swatch_row(x, y, w, "mat", c) {
                        self.scene.objects[ai].color = nc;
                    }
                    self.fonts.draw_right("Metallic", fx - 8.0 * s, *y + rh / 2.0, self.fs(), Theme::text_dim());
                    let v = self.scene.objects[ai].metallic;
                    if let Some(nv) = self.field("mat.metal", Rect::new(fx, *y, fw, rh), "", v, 0.004, 0.1, 3, "", 0.0, 1.0, None) {
                        self.scene.objects[ai].metallic = nv;
                    }
                    *y += rh + 2.0 * s;
                    self.fonts.draw_right("Roughness", fx - 8.0 * s, *y + rh / 2.0, self.fs(), Theme::text_dim());
                    let v = self.scene.objects[ai].roughness;
                    if let Some(nv) = self.field("mat.rough", Rect::new(fx, *y, fw, rh), "", v, 0.004, 0.1, 3, "", 0.0, 1.0, None) {
                        self.scene.objects[ai].roughness = nv;
                    }
                    *y += rh + 2.0 * s;
                    self.fonts.draw_right("Emission", fx - 8.0 * s, *y + rh / 2.0, self.fs(), Theme::text_dim());
                    let v = self.scene.objects[ai].emission;
                    if let Some(nv) = self.field("mat.emit", Rect::new(fx, *y, fw, rh), "", v, 0.02, 0.5, 2, "", 0.0, 100.0, None) {
                        self.scene.objects[ai].emission = nv;
                    }
                    *y += rh + 8.0 * s;
                    if self.shading != Shading::Material {
                        if self.button(Rect::new(x, *y, w, rh), "Preview in Material Mode", false) {
                            self.act(Action::Shade(Shading::Material));
                        }
                        *y += rh + 8.0 * s;
                    }
                } else {
                    *y += rh + 4.0 * s;
                }
            }
        }
    }

    fn props_modifiers(&mut self, x: f32, y: &mut f32, w: f32) {
        let s = self.s();
        let rh = self.row_h();
        let Some(ai) = self.scene.active.filter(|&i| i < self.scene.objects.len() && self.scene.objects[i].mesh.is_some()) else {
            self.fonts.draw("Select a mesh object", x + 8.0 * s, *y + rh / 2.0, self.fs(), Theme::text_dim());
            *y += rh;
            return;
        };
        let br = Rect::new(x, *y, w, rh * 1.15);
        let open = matches!(self.menu, Some((MenuId::AddModifier, _)));
        if self.button(br, "+  Add Modifier", open) {
            self.open_menu(MenuId::AddModifier, vec2(br.x, br.y + br.h));
        }
        *y += br.h + 8.0 * s;
        let lw = self.label_w(w);
        let fx = x + lw;
        let fw = w - lw;
        let n = self.scene.objects[ai].modifiers.len();
        if n == 0 {
            self.fonts.draw_fit("Modifiers change the mesh without destroying it.", x + 8.0 * s, *y + rh / 2.0, self.fs(), w - 12.0 * s, Theme::text_dim());
            *y += rh;
        }
        let mut remove = None;
        let mut apply = None;
        let mut swap = None;
        let mut changed = false;
        for mi in 0..n {
            let slot = self.scene.objects[ai].modifiers[mi].clone();
            // Header row: enable toggle, name, up/apply/remove
            let hr = Rect::new(x, *y, w, rh);
            round_rect(hr, 4.0 * s, Theme::panel());
            icon(Icon::Wrench, vec2(hr.x + 12.0 * s, hr.center().y), 12.0 * s, hex(0x5f9bd6));
            let small = rh;
            let rem_r = Rect::new(hr.x + hr.w - small, hr.y, small, small);
            let app_r = Rect::new(rem_r.x - small, hr.y, small, small);
            let up_r = Rect::new(app_r.x - small, hr.y, small, small);
            let en_r = Rect::new(up_r.x - small, hr.y, small, small);
            self.fonts.draw_fit(slot.modifier.label(), hr.x + 24.0 * s, hr.center().y, self.fs(), en_r.x - hr.x - 26.0 * s, Theme::text());
            if self.icon_button(en_r, if slot.enabled { Icon::Eye } else { Icon::EyeOff }, false, true) {
                self.push_undo();
                self.scene.objects[ai].modifiers[mi].enabled = !slot.enabled;
                changed = true;
            }
            if mi > 0 && self.icon_button(up_r, Icon::PrevKey, false, true) {
                swap = Some(mi);
            }
            if self.icon_button(app_r, Icon::Duplicate, false, true) {
                apply = Some(mi);
            }
            if self.icon_button(rem_r, Icon::Trash, false, true) {
                remove = Some(mi);
            }
            *y += rh + 4.0 * s;
            let id = |k: &str| format!("mod{mi}.{k}");
            let mut m = slot.modifier.clone();
            let row = |this: &mut Self, y: &mut f32, label: &str| {
                this.fonts.draw_right(label, fx - 8.0 * s, *y + rh / 2.0, this.fs(), Theme::text_dim());
            };
            match &mut m {
                crate::mesh::Modifier::Subsurf { levels } => {
                    row(self, y, "Levels");
                    if let Some(v) = self.field(&id("lv"), Rect::new(fx, *y, fw, rh), "", *levels as f32, 0.05, 1.0, 0, "", 0.0, 4.0, None) {
                        *levels = v.round() as u32;
                    }
                    *y += rh + 2.0 * s;
                }
                crate::mesh::Modifier::Mirror { x: mx, y: my, z: mz } => {
                    row(self, y, "Axis");
                    let bw = (fw - 8.0 * s) / 3.0;
                    for (i, (l, v)) in [("X", mx), ("Y", my), ("Z", mz)].into_iter().enumerate() {
                        if self.button(Rect::new(fx + i as f32 * (bw + 4.0 * s), *y, bw, rh), l, *v) {
                            *v = !*v;
                        }
                    }
                    *y += rh + 2.0 * s;
                }
                crate::mesh::Modifier::Array { count, offset } => {
                    row(self, y, "Count");
                    if let Some(v) = self.field(&id("cnt"), Rect::new(fx, *y, fw, rh), "", *count as f32, 0.1, 1.0, 0, "", 1.0, 100.0, None) {
                        *count = v.round() as u32;
                    }
                    *y += rh + 2.0 * s;
                    row(self, y, "Offset");
                    for (k, l) in ["X", "Y", "Z"].into_iter().enumerate() {
                        if let Some(v) = self.field(&id(l), Rect::new(fx, *y, fw, rh), l, offset[k], 0.01, 0.25, 2, "", -100.0, 100.0, None) {
                            offset[k] = v;
                        }
                        *y += rh + 2.0 * s;
                    }
                }
                crate::mesh::Modifier::Solidify { thickness } => {
                    row(self, y, "Thickness");
                    if let Some(v) = self.field(&id("th"), Rect::new(fx, *y, fw, rh), "", *thickness, 0.002, 0.02, 3, "m", -10.0, 10.0, None) {
                        *thickness = v;
                    }
                    *y += rh + 2.0 * s;
                }
                crate::mesh::Modifier::Smooth { factor, repeat } => {
                    row(self, y, "Factor");
                    if let Some(v) = self.field(&id("f"), Rect::new(fx, *y, fw, rh), "", *factor, 0.005, 0.1, 2, "", -2.0, 2.0, None) {
                        *factor = v;
                    }
                    *y += rh + 2.0 * s;
                    row(self, y, "Repeat");
                    if let Some(v) = self.field(&id("r"), Rect::new(fx, *y, fw, rh), "", *repeat as f32, 0.1, 1.0, 0, "", 0.0, 50.0, None) {
                        *repeat = v.round() as u32;
                    }
                    *y += rh + 2.0 * s;
                }
                crate::mesh::Modifier::Displace { strength, scale, seed } => {
                    for (lab, key, val, step, lo, hi) in [("Strength", "ds", strength, 0.01f32, -10.0f32, 10.0f32), ("Scale", "dc", scale, 0.05, 0.01, 100.0), ("Seed", "dd", seed, 1.0, 0.0, 9999.0)] {
                        row(self, y, lab);
                        if let Some(v) = self.field(&id(key), Rect::new(fx, *y, fw, rh), "", *val, step * 0.1, step, 2, "", lo, hi, None) {
                            *val = v;
                        }
                        *y += rh + 2.0 * s;
                    }
                }
                crate::mesh::Modifier::Taper { factor, axis } => {
                    row(self, y, "Factor");
                    if let Some(v) = self.field(&id("tf"), Rect::new(fx, *y, fw, rh), "", *factor, 0.005, 0.1, 2, "", -5.0, 5.0, None) {
                        *factor = v;
                    }
                    *y += rh + 2.0 * s;
                    row(self, y, "Axis (0 X, 1 Y, 2 Z)");
                    if let Some(v) = self.field(&id("ta"), Rect::new(fx, *y, fw, rh), "", *axis as f32, 0.05, 1.0, 0, "", 0.0, 2.0, None) {
                        *axis = v.round() as u32;
                    }
                    *y += rh + 2.0 * s;
                }
                crate::mesh::Modifier::Inflate { amount } => {
                    row(self, y, "Amount");
                    if let Some(v) = self.field(&id("ia"), Rect::new(fx, *y, fw, rh), "", *amount, 0.002, 0.05, 3, " m", -10.0, 10.0, None) {
                        *amount = v;
                    }
                    *y += rh + 2.0 * s;
                }
                crate::mesh::Modifier::Decimate { ratio } => {
                    row(self, y, "Ratio");
                    if let Some(v) = self.field(&id("dr"), Rect::new(fx, *y, fw, rh), "", *ratio, 0.005, 0.05, 2, "", 0.02, 1.0, None) {
                        *ratio = v;
                    }
                    *y += rh + 2.0 * s;
                }
                crate::mesh::Modifier::Bevel { width, angle } => {
                    row(self, y, "Width");
                    if let Some(v) = self.field(&id("bw"), Rect::new(fx, *y, fw, rh), "", *width, 0.002, 0.02, 3, " m", 0.0, 10.0, None) {
                        *width = v;
                    }
                    *y += rh + 2.0 * s;
                    row(self, y, "Angle");
                    if let Some(v) = self.field(&id("ba"), Rect::new(fx, *y, fw, rh), "", *angle, 0.5, 5.0, 0, "°", 0.0, 180.0, None) {
                        *angle = v;
                    }
                    *y += rh + 2.0 * s;
                }
                crate::mesh::Modifier::Wireframe { thickness } => {
                    row(self, y, "Thickness");
                    if let Some(v) = self.field(&id("wt"), Rect::new(fx, *y, fw, rh), "", *thickness, 0.002, 0.01, 3, " m", 0.001, 10.0, None) {
                        *thickness = v;
                    }
                    *y += rh + 2.0 * s;
                }
                crate::mesh::Modifier::Weld { distance } => {
                    row(self, y, "Distance");
                    if let Some(v) = self.field(&id("wd"), Rect::new(fx, *y, fw, rh), "", *distance, 0.0005, 0.005, 4, " m", 0.0, 10.0, None) {
                        *distance = v;
                    }
                    *y += rh + 2.0 * s;
                }
                crate::mesh::Modifier::Triangulate => {
                    row(self, y, "No settings");
                    *y += rh + 2.0 * s;
                }
                crate::mesh::Modifier::Twist { angle } => {
                    row(self, y, "Angle");
                    if let Some(v) = self.field(&id("a"), Rect::new(fx, *y, fw, rh), "", *angle, 0.5, 15.0, 0, "°", -3600.0, 3600.0, None) {
                        *angle = v;
                    }
                    *y += rh + 2.0 * s;
                }
            }
            if m != slot.modifier {
                self.scene.objects[ai].modifiers[mi].modifier = m;
                changed = true;
            }
            *y += 8.0 * s;
        }
        if let Some(mi) = swap {
            self.push_undo();
            self.scene.objects[ai].modifiers.swap(mi, mi - 1);
            changed = true;
        }
        if let Some(mi) = remove {
            self.push_undo();
            self.scene.objects[ai].modifiers.remove(mi);
            changed = true;
        }
        if let Some(mi) = apply {
            self.push_undo();
            self.edit = None;
            let o = &mut self.scene.objects[ai];
            // Apply this modifier (and every one above it, as Blender requires it to be first).
            let upto: Vec<_> = o.modifiers.drain(..=mi).collect();
            let m = crate::mesh::apply_modifiers(o.mesh.as_ref().unwrap(), &upto);
            o.mesh = Some(m);
            o.kind = Kind::Mesh;
            changed = true;
            self.toast("Modifier applied");
        }
        if changed {
            self.scene.objects[ai].touch();
        }
    }

    fn props_world(&mut self, x: f32, y: &mut f32, w: f32) {
        let s = self.s();
        let rh = self.row_h();
        let lw = self.label_w(w);
        if self.panel_header(Rect::new(x, *y, w, rh), "Surface") {
            *y += rh + 6.0 * s;
            let c = self.world_color;
            if let Some(nc) = self.color_swatch_row(x, y, w, "world", c) {
                self.world_color = nc;
            }
            self.fonts.draw_right("Strength", x + lw - 8.0 * s, *y + rh / 2.0, self.fs(), Theme::text_dim());
            let v = self.world_strength;
            if let Some(nv) = self.field("world.strength", Rect::new(x + lw, *y, w - lw, rh), "", v, 0.01, 0.1, 2, "", 0.0, 10.0, None) {
                self.world_strength = nv;
            }
            *y += rh + 8.0 * s;
        } else {
            *y += rh + 4.0 * s;
        }
    }

    fn props_render(&mut self, x: f32, y: &mut f32, w: f32) {
        let s = self.s();
        let rh = self.row_h();
        let lw = self.label_w(w);
        let fx = x + lw;
        let fw = w - lw;
        if self.panel_header(Rect::new(x, *y, w, rh), "Render") {
            *y += rh + 6.0 * s;
            self.fonts.draw_right("Engine", fx - 8.0 * s, *y + rh / 2.0, self.fs(), Theme::text_dim());
            let bw = (fw - 4.0 * s) / 2.0;
            if self.button(Rect::new(fx, *y, bw, rh), "Path Tracer", self.engine_pt) {
                self.engine_pt = true;
            }
            if self.button(Rect::new(fx + bw + 4.0 * s, *y, bw, rh), "Raster", !self.engine_pt) {
                self.engine_pt = false;
            }
            *y += rh + 6.0 * s;
            if self.engine_pt {
                self.fonts.draw_right("Samples", fx - 8.0 * s, *y + rh / 2.0, self.fs(), Theme::text_dim());
                let v = self.pt_samples as f32;
                if let Some(nv) = self.field("pt.samples", Rect::new(fx, *y, fw, rh), "", v, 0.5, 8.0, 0, "", 1.0, 4096.0, None) {
                    self.pt_samples = nv.round() as u32;
                }
                *y += rh + 2.0 * s;
                self.fonts.draw_right("Bounces", fx - 8.0 * s, *y + rh / 2.0, self.fs(), Theme::text_dim());
                let v = self.pt_bounces as f32;
                if let Some(nv) = self.field("pt.bounces", Rect::new(fx, *y, fw, rh), "", v, 0.1, 1.0, 0, "", 1.0, 16.0, None) {
                    self.pt_bounces = nv.round() as u32;
                }
                *y += rh + 2.0 * s;
                self.fonts.draw_right("Resolution %", fx - 8.0 * s, *y + rh / 2.0, self.fs(), Theme::text_dim());
                let v = self.res_pct;
                if let Some(nv) = self.field("pt.pct", Rect::new(fx, *y, fw, rh), "", v, 0.5, 5.0, 0, "%", 5.0, 100.0, None) {
                    self.res_pct = nv.round();
                }
                *y += rh + 6.0 * s;
            }
            if self.button(Rect::new(x, *y, w, rh * 1.25), "Render Image", true) {
                self.act(Action::Render);
            }
            *y += rh * 1.25 + 8.0 * s;
        } else {
            *y += rh + 4.0 * s;
        }
        if self.panel_header(Rect::new(x, *y, w, rh), "Format") {
            *y += rh + 6.0 * s;
            self.fonts.draw_right("Resolution", fx - 8.0 * s, *y + rh / 2.0, self.fs(), Theme::text_dim());
            let (rx, ry) = self.res;
            if let Some(v) = self.field("res.x", Rect::new(fx, *y, fw, rh), "X", rx, 4.0, 10.0, 0, "px", 16.0, 8192.0, None) {
                self.res.0 = v.round();
            }
            *y += rh + 2.0 * s;
            if let Some(v) = self.field("res.y", Rect::new(fx, *y, fw, rh), "Y", ry, 4.0, 10.0, 0, "px", 16.0, 8192.0, None) {
                self.res.1 = v.round();
            }
            *y += rh + 6.0 * s;
            let presets = [("16:9", (1920.0, 1080.0)), ("1:1", (1080.0, 1080.0)), ("9:16", (1080.0, 1920.0)), ("4:3", (1440.0, 1080.0))];
            let bw = (fw - 3.0 * 4.0 * s) / 4.0;
            for (i, (l, r)) in presets.iter().enumerate() {
                if self.button(Rect::new(fx + i as f32 * (bw + 4.0 * s), *y, bw, rh), l, self.res == *r) {
                    self.res = *r;
                }
            }
            *y += rh + 8.0 * s;
        } else {
            *y += rh + 4.0 * s;
        }
        if self.panel_header(Rect::new(x, *y, w, rh), "Frame Range") {
            *y += rh + 6.0 * s;
            let fs_ = self.frame_start as f32;
            self.fonts.draw_right("Frame Start", fx - 8.0 * s, *y + rh / 2.0, self.fs(), Theme::text_dim());
            if let Some(v) = self.field("fr.start", Rect::new(fx, *y, fw, rh), "", fs_, 0.25, 1.0, 0, "", -9999.0, 99999.0, None) {
                self.frame_start = (v.round() as i32).min(self.frame_end - 1);
            }
            *y += rh + 2.0 * s;
            let fe = self.frame_end as f32;
            self.fonts.draw_right("End", fx - 8.0 * s, *y + rh / 2.0, self.fs(), Theme::text_dim());
            if let Some(v) = self.field("fr.end", Rect::new(fx, *y, fw, rh), "", fe, 0.25, 1.0, 0, "", -9999.0, 99999.0, None) {
                self.frame_end = (v.round() as i32).max(self.frame_start + 1);
            }
            *y += rh + 2.0 * s;
            self.fonts.draw_right("Frame Rate", fx - 8.0 * s, *y + rh / 2.0, self.fs(), Theme::text_dim());
            let fps = self.fps;
            if let Some(v) = self.field("fr.fps", Rect::new(fx, *y, fw, rh), "", fps, 0.1, 1.0, 0, "fps", 1.0, 240.0, None) {
                self.fps = v.round();
            }
            *y += rh + 8.0 * s;
        } else {
            *y += rh + 4.0 * s;
        }
    }

    // ------------------------------------------------------------------ timeline

    pub fn draw_timeline(&mut self) {
        let r = self.lay.timeline;
        if r.h <= 1.0 {
            return;
        }
        let s = self.s();
        round_rect(r, 6.0 * s, Theme::region());
        let hh = 30.0 * s;
        let fs = self.fs();
        let bh = hh - 8.0 * s;
        let bw = bh * 1.2;
        // Header: editor type, autokey + insert key on the left
        let mut x = r.x + 6.0 * s;
        {
            let er = Rect::new(x, r.y + 4.0 * s, bw * 1.5, bh);
            let open = matches!(self.menu, Some((MenuId::AnimEditor, _)));
            round_rect(er, 4.0 * s, if open { Theme::active() } else if self.hover(er) { Theme::widget_hover() } else { Theme::widget() });
            icon(self.anim_view.icon(), vec2(er.x + bh * 0.55, er.center().y), bh * 0.6, if open { Theme::on_accent() } else { Theme::text() });
            // little dropdown chevron
            let cx = er.x + er.w - bh * 0.35;
            let cy = er.center().y;
            draw_triangle(vec2(cx - 3.5 * s, cy - 2.0 * s), vec2(cx + 3.5 * s, cy - 2.0 * s), vec2(cx, cy + 2.5 * s), Theme::text_dim());
            if self.click(er) {
                self.open_menu(MenuId::AnimEditor, vec2(er.x, r.y + hh));
            }
            x += er.w + 4.0 * s;
            if self.anim_view != AnimView::Timeline && r.w >= 420.0 * s {
                let label = "Key";
                let kw = self.fonts.width(label, fs) + 14.0 * s;
                let kr = Rect::new(x, r.y + 4.0 * s, kw, bh);
                let open = matches!(self.menu, Some((MenuId::Keys, _)));
                if self.text_button(kr, label, open) {
                    self.open_menu(MenuId::Keys, vec2(kr.x, r.y + hh));
                }
                x += kw + 4.0 * s;
            }
        }
        let rec = Rect::new(x, r.y + 4.0 * s, bw, bh);
        let ak = self.autokey;
        round_rect(rec, 4.0 * s, if ak { hex(0x7a2a2a) } else if self.hover(rec) { Theme::widget_hover() } else { Theme::widget() });
        icon(Icon::Record, rec.center(), bh * 0.6, if ak { hex(0xff5050) } else { Theme::text() });
        if self.click(rec) {
            self.act(Action::ToggleAutokey);
        }
        x += bw + 4.0 * s;
        if self.icon_button(Rect::new(x, r.y + 4.0 * s, bw, bh), Icon::Key, false, false) {
            self.act(Action::InsertKey);
        }
        // Transport in the centre
        let transport = [Icon::JumpStart, Icon::PrevKey, if self.playing { Icon::Pause } else { Icon::Play }, Icon::NextKey, Icon::JumpEnd];
        let tw = transport.len() as f32 * (bw + 2.0 * s);
        let narrow = r.w < 520.0 * s;
        let mut tx = if narrow { x + bw + 10.0 * s } else { r.x + (r.w - tw) / 2.0 };
        for ic in transport {
            let br = Rect::new(tx, r.y + 4.0 * s, bw, bh);
            if self.icon_button(br, ic, ic == Icon::Pause, true) {
                match ic {
                    Icon::JumpStart => self.set_frame(self.frame_start),
                    Icon::JumpEnd => self.set_frame(self.frame_end),
                    Icon::Play | Icon::Pause => self.act(Action::Play),
                    Icon::PrevKey | Icon::NextKey => {
                        let mut frames: Vec<i32> = self.scene.objects.iter().filter(|o| o.selected || self.scene.selected_count() == 0).flat_map(|o| o.keys.iter().map(|k| k.frame)).collect();
                        frames.sort();
                        frames.dedup();
                        let f = self.frame;
                        let t = if ic == Icon::PrevKey { frames.iter().rev().find(|&&k| k < f).copied() } else { frames.iter().find(|&&k| k > f).copied() };
                        match t {
                            Some(t) => self.set_frame(t),
                            None => self.toast("No more keyframes"),
                        }
                    }
                    _ => {}
                }
            }
            tx += bw + 2.0 * s;
        }
        // Right: current frame, start, end
        let fw = 92.0 * s;
        let mut rx = r.x + r.w - 6.0 * s;
        let show_range = !narrow || r.w > tx - r.x + 3.0 * fw + 20.0 * s;
        if show_range {
            rx -= fw;
            let fe = self.frame_end as f32;
            if let Some(v) = self.field("tl.end", Rect::new(rx, r.y + 4.0 * s, fw, bh), "End", fe, 0.25, 1.0, 0, "", -9999.0, 99999.0, None) {
                self.frame_end = (v.round() as i32).max(self.frame_start + 1);
            }
            rx -= fw + 2.0 * s;
            let fs_ = self.frame_start as f32;
            if let Some(v) = self.field("tl.start", Rect::new(rx, r.y + 4.0 * s, fw, bh), "Start", fs_, 0.25, 1.0, 0, "", -9999.0, 99999.0, None) {
                self.frame_start = (v.round() as i32).min(self.frame_end - 1);
            }
            rx -= 8.0 * s;
        }
        let cw = 58.0 * s;
        rx -= cw;
        if rx > tx {
            let cur = self.frame as f32;
            if let Some(v) = self.field("tl.cur", Rect::new(rx, r.y + 4.0 * s, cw, bh), "", cur, 0.25, 1.0, 0, "", -9999.0, 99999.0, Some(Theme::accent())) {
                self.undo.pop();
                self.set_frame(v.round() as i32);
            }
        }

        // Body
        let body = Rect::new(r.x + 4.0 * s, r.y + hh, r.w - 8.0 * s, r.h - hh - 4.0 * s);
        if body.h < 8.0 {
            return;
        }
        match self.anim_view {
            AnimView::DopeSheet => return self.draw_dopesheet(body),
            AnimView::Graph => return self.draw_graph(body),
            AnimView::Timeline => {}
        }
        clip(Some(body));
        draw_rectangle(body.x, body.y, body.w, body.h, Theme::row());
        let a = (self.frame_start - 3) as f32;
        let b = (self.frame_end + 3) as f32;
        let pad = 10.0 * s;
        let fx = |f: f32| body.x + pad + (f - a) / (b - a) * (body.w - 2.0 * pad);
        // Out-of-range shading
        draw_rectangle(body.x, body.y, fx(self.frame_start as f32) - body.x, body.h, Color::new(0.0, 0.0, 0.0, 0.25));
        let ex = fx(self.frame_end as f32);
        draw_rectangle(ex, body.y, body.x + body.w - ex, body.h, Color::new(0.0, 0.0, 0.0, 0.25));
        // Ruler
        let ruler_h = 18.0 * s;
        draw_rectangle(body.x, body.y, body.w, ruler_h, Theme::row_hover());
        let px_per_frame = (body.w - 2.0 * pad) / (b - a);
        let step = [1, 2, 5, 10, 20, 25, 50, 100, 250, 500, 1000].iter().copied().find(|st| *st as f32 * px_per_frame >= 38.0 * s).unwrap_or(1000);
        let first = ((a / step as f32).ceil() as i32) * step;
        let mut f = first;
        while (f as f32) <= b {
            let xx = fx(f as f32);
            draw_line(xx, body.y + ruler_h, xx, body.y + body.h, 1.0, Color::new(1.0, 1.0, 1.0, 0.05));
            self.fonts.draw_centered(&f.to_string(), xx, body.y + ruler_h / 2.0, fs * 0.85, Theme::text_dim());
            f += step;
        }
        // Keyframes: summary row + one row per selected object
        let row_h = 18.0 * s;
        let mut ry = body.y + ruler_h + 4.0 * s;
        let mut summary: Vec<(i32, bool)> = Vec::new();
        for o in &self.scene.objects {
            for k in &o.keys {
                summary.push((k.frame, o.selected));
            }
        }
        summary.sort_by_key(|k| (k.0, !k.1));
        summary.dedup_by_key(|k| k.0);
        draw_rectangle(body.x, ry, body.w, row_h, Color::new(1.0, 1.0, 1.0, 0.03));
        self.fonts.draw("Summary", body.x + 6.0 * s, ry + row_h / 2.0, fs * 0.85, Theme::text_dim());
        for (kf, sel) in &summary {
            let c = vec2(fx(*kf as f32), ry + row_h / 2.0);
            diamond(c, 5.5 * s, BLACK);
            diamond(c, 4.5 * s, if *sel { Theme::key() } else { hex(0xdddddd) });
        }
        ry += row_h + 2.0 * s;
        // Sounds row: a bar per timeline sound, as long as the sound.
        let clips: Vec<(String, i32, f32)> = self.scene.objects.iter().filter_map(|o| o.sfx.as_ref().map(|c| (c.preset.clone(), c.frame, c.duration()))).collect();
        if !clips.is_empty() && ry + row_h <= body.y + body.h {
            self.fonts.draw("Sounds", body.x + 6.0 * s, ry + row_h / 2.0, fs * 0.85, Theme::text_dim());
            for (label, f, dur) in &clips {
                let x0 = fx(*f as f32);
                let x1 = fx(*f as f32 + dur * self.fps).max(x0 + 6.0 * s);
                draw_rectangle(x0, ry + 3.0 * s, x1 - x0, row_h - 6.0 * s, Color::new(1.0, 0.72, 0.2, 0.55));
                draw_line(x0, ry + 2.0 * s, x0, ry + row_h - 2.0 * s, 2.0 * s, Color::new(1.0, 0.8, 0.3, 1.0));
                if x1 - x0 > 40.0 * s {
                    self.fonts.draw(label, x0 + 4.0 * s, ry + row_h / 2.0, fs * 0.75, BLACK);
                }
            }
            ry += row_h + 2.0 * s;
        }
        let sel_objs: Vec<(String, Vec<i32>)> = self.scene.objects.iter().filter(|o| o.selected && !o.keys.is_empty()).map(|o| (o.name.clone(), o.keys.iter().map(|k| k.frame).collect())).collect();
        for (name, keys) in sel_objs {
            if ry + row_h > body.y + body.h {
                break;
            }
            self.fonts.draw(&name, body.x + 6.0 * s, ry + row_h / 2.0, fs * 0.85, Theme::text_dim());
            for kf in keys {
                let c = vec2(fx(kf as f32), ry + row_h / 2.0);
                diamond(c, 5.0 * s, BLACK);
                diamond(c, 4.0 * s, Theme::key());
            }
            ry += row_h + 2.0 * s;
        }
        // Playhead
        let px = fx(self.frame as f32);
        draw_line(px, body.y, px, body.y + body.h, 2.0 * s, Theme::playhead());
        let label = self.frame.to_string();
        let lw = self.fonts.width(&label, fs * 0.9) + 12.0 * s;
        round_rect(Rect::new(px - lw / 2.0, body.y + 1.0 * s, lw, ruler_h - 2.0 * s), 4.0 * s, Theme::playhead());
        self.fonts.draw_centered(&label, px, body.y + ruler_h / 2.0, fs * 0.9, WHITE);
        clip(None);

        // Scrubbing
        if self.press_in(body) && matches!(self.drag, Drag::None) {
            self.drag = Drag::Scrub;
            self.playing = false;
        }
        if matches!(self.drag, Drag::Scrub) {
            let t = ((self.ptr.pos.x - body.x - pad) / (body.w - 2.0 * pad)).clamp(0.0, 1.0);
            let f = (a + t * (b - a)).round() as i32;
            self.set_frame(f);
        }
        if self.ptr.wheel != 0.0 && hit(r, self.ptr.pos) && self.input_layer(self.ptr.pos) == 0 {
            self.set_frame(self.frame + self.ptr.wheel.signum() as i32);
        }
    }

    // ------------------------------------------------------------------ status bar & toast

    pub fn draw_status(&mut self) {
        let r = self.lay.status;
        if r.h <= 1.0 {
            return;
        }
        let s = self.s();
        draw_rectangle(r.x, r.y, r.w, r.h, Theme::header());
        let fs = self.fs() * 0.92;
        let hints = if self.phys.is_some() && self.ptr.touch {
            "PLAYTEST    Drag parts to throw them    Red button: stop"
        } else if self.phys.is_some() {
            "PLAYTEST    Drag parts to throw them    F5 / Esc / Stop button: back to editing"
        } else if self.ptr.touch {
            "Tap: Select    Drag: Orbit    Two fingers: Pan / Zoom"
        } else {
            "LMB: Select / Orbit    MMB: Rotate View    Shift MMB: Pan    RMB: Context Menu"
        };
        self.fonts.draw(hints, r.x + 10.0 * s, r.center().y, fs, Theme::text_dim());
        let name = self.scene.active_obj().map(|o| o.name.clone()).unwrap_or_default();
        let info = if self.in_edit() {
            let (sel, total) = self.edit_sel_count();
            format!("{}  |  Verts {}/{}  |  Edit Mode  |  Zalinius {}", name, sel, total, VERSION)
        } else {
            let (verts, faces) = self.scene.objects.iter().filter(|o| o.visible).filter_map(|o| self.eval(o)).fold((0, 0), |a, e| (a.0 + e.nverts, a.1 + e.nfaces));
            format!(
                "{}  |  Verts {}  |  Faces {}  |  Objects {}/{}  |  Zalinius {}",
                name,
                verts,
                faces,
                self.scene.selected_count(),
                self.scene.objects.len(),
                VERSION
            )
        };
        let iw = self.fonts.width(&info, fs);
        if iw + self.fonts.width(hints, fs) + 40.0 * s < r.w {
            self.fonts.draw_right(&info, r.x + r.w - 10.0 * s, r.center().y, fs, Theme::text_dim());
        }
    }

    /// Android: after an export, a card says where the file went, with a Share button
    /// (Save to Drive, send to Discord...). Nothing leaves the app unless it is tapped.
    fn draw_export_card(&mut self) {
        if let Some(n) = crate::share::take_new_export() {
            self.export_card = Some((n, get_time()));
        }
        let Some((name, t0)) = self.export_card.clone() else { return };
        let age = get_time() - t0;
        if age > 12.0 {
            self.export_card = None;
            return;
        }
        let s = self.s();
        let fs = self.fs();
        let (sw, sh) = (screen_width(), screen_height());
        let w = (440.0 * s).min(sw - 24.0 * s);
        let h = 56.0 * s;
        let r = Rect::new((sw - w) / 2.0, sh - self.safe[3] - h - 64.0 * s, w, h);
        let saved_layer = self.layer;
        self.layer = if self.modal != Modal::None { 2 } else if self.menu.is_some() { 1 } else { 0 };
        self.overlay(r);
        round_rect(r, 10.0 * s, Color::new(0.09, 0.10, 0.12, 0.96));
        draw_rectangle(r.x, r.y + 10.0 * s, 3.0 * s, r.h - 20.0 * s, hex(0x2fbf6b));
        let bw = 84.0 * s;
        let close = Rect::new(r.x + r.w - 34.0 * s, r.y + (h - 30.0 * s) / 2.0, 30.0 * s, 30.0 * s);
        let share = Rect::new(close.x - bw - 6.0 * s, r.y + (h - 36.0 * s) / 2.0, bw, 36.0 * s);
        let tw = share.x - r.x - 22.0 * s;
        self.fonts.draw_fit(&format!("Exported {name}"), r.x + 14.0 * s, r.y + 19.0 * s, fs, tw, WHITE);
        self.fonts.draw_fit("Saved in Downloads/Zalinius (Files app)", r.x + 14.0 * s, r.y + 38.0 * s, fs * 0.8, tw, hex(0xa8b0bc));
        let mut done = false;
        if crate::share::can_share() {
            if self.button(share, "Share", true) {
                crate::share::share_last();
                done = true;
            }
        }
        icon(Icon::Minus, close.center(), 12.0 * s, Theme::text_dim());
        if self.click(close) {
            done = true;
        }
        if done {
            self.export_card = None;
        }
        self.layer = saved_layer;
    }

    pub fn draw_toast(&mut self) {
        self.draw_export_card();
        let Some((msg, t0)) = self.toast.clone() else { return };
        let age = get_time() - t0;
        if age > 2.5 {
            self.toast = None;
            return;
        }
        let alpha = if age > 2.0 { (2.5 - age) as f32 * 2.0 } else { 1.0 };
        let s = self.s();
        let fs = self.fs();
        let w = self.fonts.width(&msg, fs) + 28.0 * s;
        let vp = self.lay.viewport;
        let r = Rect::new(vp.x + (vp.w - w) / 2.0, vp.y + vp.h - 46.0 * s, w, 30.0 * s);
        round_rect(r, 8.0 * s, Color::new(0.08, 0.08, 0.08, 0.92 * alpha));
        self.fonts.draw_centered(&msg, r.center().x, r.center().y, fs, with_alpha(hex(0xeeeeee), alpha));
    }

    // ------------------------------------------------------------------ modals

    pub fn draw_modal(&mut self) {
        // The tap that opened a window must not also press a button inside it.
        if self.prev_modal != self.modal && self.ptr.released {
            self.ptr.cancel = true;
        }
        match self.modal {
            Modal::None => {}
            Modal::Splash => self.draw_splash(),
            Modal::Render => self.draw_render(),
            Modal::Shortcuts => self.draw_shortcuts(),
            Modal::TextInput => self.draw_text_input(),
            Modal::Open => self.draw_open(),
            Modal::Prefs => self.draw_prefs(),
            Modal::Team => self.draw_team(),
            Modal::Script => self.draw_script_editor(),
            Modal::Tools => self.draw_tools(),
            Modal::ImportImage => self.draw_import_image(),
            Modal::MeshGen => self.draw_meshgen(),
            Modal::ImportModel => self.draw_import_model(),
            Modal::RobloxCheck => self.draw_roblox_check(),
            Modal::UiCreator => self.draw_ui_creator(),
        }
    }

    /// Starts the scrolling part of a window (drag or wheel to scroll). Returns the offset.
    pub fn modal_scroll_begin(&mut self, r: Rect, top: f32) -> f32 {
        let s = self.s();
        if self.prev_modal != self.modal {
            self.modal_scroll = 0.0;
            self.modal_content_h = 0.0;
        }
        let area = Rect::new(r.x, r.y + top, r.w, r.h - top - 4.0 * s);
        let max = (self.modal_content_h - area.h).max(0.0);
        if self.ptr.down && self.ptr.moved && hit(area, self.ptr.press_pos) {
            self.modal_scroll -= self.ptr.delta.y;
        }
        if hit(area, self.ptr.pos) && self.ptr.wheel != 0.0 {
            self.modal_scroll -= self.ptr.wheel * 40.0 * s;
        }
        self.modal_scroll = self.modal_scroll.clamp(0.0, max);
        clip(Some(area));
        self.clip_r = Some(area);
        if max > 0.0 {
            // Scroll bar.
            let bh = (area.h * area.h / self.modal_content_h).max(24.0 * s);
            let by = area.y + (area.h - bh) * self.modal_scroll / max;
            round_rect(Rect::new(area.x + area.w - 5.0 * s, by, 3.0 * s, bh), 1.5 * s, Color::new(1.0, 1.0, 1.0, 0.25));
        }
        self.modal_scroll
    }

    /// Ends the scrolling part; `content_h` is how tall the content was.
    pub fn modal_scroll_end(&mut self, content_h: f32) {
        clip(None);
        self.clip_r = None;
        self.modal_content_h = content_h;
    }

    pub fn modal_box(&mut self, w: f32, h: f32) -> Rect {
        let (sw, sh) = (screen_width(), screen_height());
        draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.0, 0.0, 0.55));
        let r = Rect::new((sw - w) / 2.0, (sh - h) / 2.0, w, h);
        round_rect(Rect::new(r.x + 3.0, r.y + 5.0, r.w, r.h), 10.0 * self.s(), Color::new(0.0, 0.0, 0.0, 0.4));
        round_rect(r, 10.0 * self.s(), Theme::row());
        // Click outside closes.
        if self.prev_modal == self.modal && self.ptr.released && !self.ptr.moved && !hit(r, self.ptr.press_pos) && !hit(r, self.ptr.pos) {
            self.modal = Modal::None;
        }
        r
    }

    /// The home screen: a page of its own (not over the editor) to start new
    /// projects, open saved ones, play with friends or connect an AI.
    fn draw_splash(&mut self) {
        let s = self.s();
        let (sw, sh) = (screen_width(), screen_height());
        let fs = self.fs();
        if self.prev_modal != Modal::Splash || self.home_files.is_none() {
            self.home_files = Some(crate::files::list_files());
        }
        vgradient(Rect::new(0.0, 0.0, sw, sh), hex(0x151821), hex(0x1f2433));
        let sa = self.safe;
        let safe = Rect::new(sa[0], sa[1], sw - sa[0] - sa[2], sh - sa[1] - sa[3]);
        let pad = 18.0 * s;
        let area = Rect::new(safe.x + pad, safe.y + pad, safe.w - pad * 2.0, safe.h - pad * 2.0);
        let wide = area.w > area.h * 1.15 && area.w > 620.0 * s;
        // Brand column (left when wide, top when tall).
        let (brand, main) = if wide {
            let bw = (area.w * 0.36).min(420.0 * s);
            (Rect::new(area.x, area.y, bw, area.h), Rect::new(area.x + bw + pad, area.y, area.w - bw - pad, area.h))
        } else {
            let bh = (area.h * 0.24).clamp(120.0 * s, 210.0 * s);
            (Rect::new(area.x, area.y, area.w, bh), Rect::new(area.x, area.y + bh + 8.0 * s, area.w, area.h - bh - 8.0 * s))
        };
        let logo_sz = if wide { (brand.w * 0.5).min(brand.h * 0.32) } else { (brand.h * 0.52).min(110.0 * s) };
        let has_work = !self.undo.is_empty() || self.current_file.is_some();
        let bh = 40.0 * s;
        // Wide: logo, name and buttons centred as one block in the column.
        let block = logo_sz + 80.0 * s + (3.0 + if has_work { 1.0 } else { 0.0 }) * (bh + 8.0 * s);
        let lc = if wide {
            vec2(brand.center().x, brand.y + ((brand.h - block) / 2.0).max(0.0) + logo_sz / 2.0)
        } else {
            vec2(brand.center().x, brand.y + logo_sz * 0.55)
        };
        draw_poly(lc.x, lc.y, 72, logo_sz * 0.66, 0.0, Color::new(0.1, 0.55, 1.0, 0.06));
        draw_texture_ex(&self.logo, lc.x - logo_sz / 2.0, lc.y - logo_sz / 2.0, WHITE, DrawTextureParams { dest_size: Some(vec2(logo_sz, logo_sz)), ..Default::default() });
        let ty = lc.y + logo_sz * 0.5 + 22.0 * s;
        self.fonts.draw_centered("Zalinius", brand.center().x, ty, fs * if wide { 2.5 } else { 2.0 }, WHITE);
        self.fonts.draw_centered(&format!("Build, model and make games  ·  v{VERSION}"), brand.center().x, ty + 26.0 * s, fs * 0.85, Theme::text_dim());
        // Side buttons: multiplayer, AI, help.
        let side: [(&str, Icon, u32, Action); 3] = [
            ("Multiplayer", Icon::People, 0x2a9d8f, Action::Team),
            ("Connect AI", Icon::Ai, 0x6a4fd0, Action::Ai),
            ("Gestures & shortcuts", Icon::List, 0x5a6275, Action::Shortcuts),
        ];
        let mut pressed: Option<Action> = None;
        if wide {
            let mut y = ty + 52.0 * s;
            if has_work {
                if self.button(Rect::new(brand.x + 10.0 * s, y, brand.w - 20.0 * s, bh), "Back to my project", true) {
                    self.modal = Modal::None;
                    return;
                }
                y += bh + 8.0 * s;
            }
            for (label, ic, col, act) in side {
                let r = Rect::new(brand.x + 10.0 * s, y, brand.w - 20.0 * s, bh);
                if self.home_pill(r, label, ic, col) {
                    pressed = Some(act);
                }
                y += bh + 8.0 * s;
            }
        }
        // Main column: new project cards, then recent projects.
        let mut y = main.y + 4.0 * s;
        self.fonts.draw("Start something new", main.x, y + 10.0 * s, fs * 1.15, WHITE);
        y += 28.0 * s;
        let cards: [(&str, &str, Icon, u32, Action); 4] = [
            ("Baseplate", "Grey plate, sky and sun", Icon::Object, 0x1b8ff0, Action::New),
            ("Game", "Obby with coins and a goal", Icon::Play, 0x2f9e55, Action::NewGame),
            ("Demo", "See what it can do", Icon::Sparkle, 0xc27c2c, Action::Demo),
            ("Open file", "Every saved project", Icon::Folder, 0x8a6d3b, Action::Open),
        ];
        let gap = 10.0 * s;
        let cols = if main.w > 560.0 * s { 4 } else { 2 };
        let cw = (main.w - gap * (cols - 1) as f32) / cols as f32;
        let ch = (cw * 0.62).clamp(84.0 * s, 120.0 * s).min((main.h * 0.24).max(70.0 * s));
        for (i, (title, sub, ic, col, act)) in cards.into_iter().enumerate() {
            let r = Rect::new(main.x + (i % cols) as f32 * (cw + gap), y + (i / cols) as f32 * (ch + gap), cw, ch);
            let hov = self.hover(r);
            round_rect(r, 12.0 * s, if hov { hex(0x323a4d) } else { hex(0x272d3b) });
            let c = hex(col);
            // A coloured band on top, like a thumbnail.
            let band = Rect::new(r.x, r.y, r.w, r.h * 0.5);
            round_rect(band, 12.0 * s, c);
            draw_rectangle(band.x, band.y + band.h - 12.0 * s, band.w, 12.0 * s, c);
            icon(ic, band.center(), band.h * 0.5, WHITE);
            let tx = r.x + 10.0 * s;
            self.fonts.draw_fit(title, tx, r.y + r.h * 0.5 + 15.0 * s, fs * 1.02, r.w - 20.0 * s, WHITE);
            self.fonts.draw_fit(sub, tx, r.y + r.h * 0.5 + 33.0 * s, fs * 0.78, r.w - 20.0 * s, Theme::text_dim());
            if self.click(r) {
                pressed = Some(act);
            }
        }
        y += ((cards.len() + cols - 1) / cols) as f32 * (ch + gap) + 12.0 * s;
        // Recent projects.
        self.fonts.draw("Recent projects", main.x, y + 10.0 * s, fs * 1.15, WHITE);
        y += 28.0 * s;
        let bottom = if wide { main.y + main.h } else { main.y + main.h - bh - 10.0 * s - if has_work { bh + 8.0 * s } else { 0.0 } };
        let files = self.home_files.clone().unwrap_or_default();
        let row = 46.0 * s;
        let mut open: Option<String> = None;
        if files.is_empty() {
            self.fonts.draw("Projects you save show up here.", main.x + 2.0 * s, y + 12.0 * s, fs * 0.9, Theme::text_dim());
        }
        for f in files.iter() {
            if y + row > bottom {
                break;
            }
            let r = Rect::new(main.x, y, main.w, row - 6.0 * s);
            round_rect(r, 9.0 * s, if self.hover(r) { hex(0x323a4d) } else { hex(0x232836) });
            icon(Icon::Folder, vec2(r.x + 20.0 * s, r.center().y), 16.0 * s, hex(0x8fb8ff));
            let right = crate::files::ago(f.modified);
            let rw = self.fonts.width(&right, fs * 0.8);
            self.fonts.draw_fit(&f.name, r.x + 40.0 * s, r.center().y, fs, r.w - 60.0 * s - rw, WHITE);
            self.fonts.draw_right(&right, r.x + r.w - 12.0 * s, r.center().y, fs * 0.8, Theme::text_dim());
            if self.click(r) {
                open = Some(f.name.clone());
            }
            y += row;
        }
        // Tall screens: the side buttons sit in a row at the bottom.
        if !wide {
            let by = main.y + main.h - bh;
            if has_work {
                if self.button(Rect::new(main.x, by - bh - 8.0 * s, main.w, bh), "Back to my project", true) {
                    self.modal = Modal::None;
                    return;
                }
            }
            let w3 = (main.w - gap * 2.0) / 3.0;
            for (i, (label, ic, col, act)) in side.into_iter().enumerate() {
                let label = if label.starts_with("Gestures") { "Help" } else { label };
                let r = Rect::new(main.x + i as f32 * (w3 + gap), by, w3, bh);
                if self.home_pill(r, label, ic, col) {
                    pressed = Some(act);
                }
            }
        }
        if let Some(n) = open {
            self.modal = Modal::None;
            match self.open_named(&n) {
                Ok(_) => self.toast(format!("Opened \"{n}\"")),
                Err(e) => self.toast(e),
            }
            return;
        }
        if let Some(act) = pressed {
            if matches!(act, Action::Shortcuts) {
                self.modal = Modal::Shortcuts;
                return;
            }
            self.modal = Modal::None;
            // A fresh start already shows a new baseplate.
            if !(matches!(act, Action::New) && self.undo.is_empty() && self.current_file.is_none()) {
                self.act(act);
            }
        }
    }

    /// A rounded home-screen button with a coloured icon.
    fn home_pill(&mut self, r: Rect, label: &str, ic: Icon, col: u32) -> bool {
        let s = self.s();
        let fs = self.fs();
        round_rect(r, r.h / 2.0, if self.hover(r) { hex(0x323a4d) } else { hex(0x272d3b) });
        let c = vec2(r.x + r.h / 2.0, r.center().y);
        draw_circle(c.x, c.y, r.h * 0.34, hex(col));
        icon(ic, c, r.h * 0.4, WHITE);
        self.fonts.draw_fit(label, r.x + r.h + 4.0 * s, r.center().y, fs, r.w - r.h - 12.0 * s, WHITE);
        self.click(r)
    }

    fn draw_shortcuts(&mut self) {
        let s = self.s();
        let (sw, sh) = (screen_width(), screen_height());
        let lines: &[(&str, &str)] = &[
            ("Tap / LMB", "Select object"),
            ("Drag on empty space", "Orbit view"),
            ("Two-finger drag", "Pan view"),
            ("Pinch", "Zoom"),
            ("Drag gizmo arrows / rings", "Move / rotate / scale"),
            ("Drag a selected object", "Free move (Move tool)"),
            ("Tap field ends / drag field", "Change values"),
            ("Navigation gizmo", "Tap axis to align view"),
            ("MMB / Shift MMB", "Orbit / pan"),
            ("Wheel", "Zoom"),
            ("W G R S", "Select / Move / Rotate / Scale tool"),
            ("Tab", "Object / Edit Mode"),
            ("1 2 3 (Edit Mode)", "Vertex / Edge / Face select"),
            ("E / M / F (Edit Mode)", "Extrude / Merge / Fill"),
            ("Ctrl Tab", "Mode menu  /  Pose Mode on armatures"),
            ("Tab (armature)", "Edit bones  /  back to Pose"),
            ("E / Shift A (bones)", "Extrude bone / add bone"),
            ("R / G / S (Pose Mode)", "Rotate / move / scale bones"),
            ("Alt R / Alt G / Alt S", "Clear pose rotation / location / scale"),
            ("Ctrl P / Alt P", "Parent mesh to armature / clear"),
            ("F5 (or green Play button)", "Physics playtest  /  stop"),
            ("Drag a part while playing", "Grab and throw it"),
            ("X I S G F P (Sculpt)", "Draw / Inflate / Smooth / Grab / Flatten / Pinch"),
            ("D S E F (Paint)", "Draw / Soften / Erase / Fill"),
            ("[ ]  /  Ctrl drag", "Brush radius  /  invert brush"),
            ("A / X / T (Dope Sheet, Graph)", "Select all / delete / interpolation"),
            ("Ctrl S / Ctrl O / Ctrl E", "Save / Open / Export OBJ"),
            ("Shift A", "Add menu"),
            ("Shift D", "Duplicate"),
            ("X / Delete", "Delete"),
            ("A / Alt A", "Select all / none"),
            ("H / Alt H", "Hide / show hidden"),
            ("I", "Insert keyframe"),
            ("Space", "Play / pause"),
            ("Numpad 1 3 7 0 5", "Front / Right / Top / Camera / Persp"),
            ("Home / F", "Frame all / selected"),
            ("F12", "Render image"),
            ("Ctrl Z / Shift Ctrl Z", "Undo / redo"),
        ];
        let row = 20.0 * s;
        let w = (560.0 * s).min(sw - 20.0 * s);
        let h = (lines.len() as f32 * row + 70.0 * s).min(sh - 20.0 * s);
        let r = self.modal_box(w, h);
        let fs = self.fs() * 0.95;
        self.fonts.draw("Shortcuts & Gestures", r.x + 14.0 * s, r.y + 20.0 * s, self.fs() * 1.2, Theme::text());
        let close = Rect::new(r.x + r.w - 34.0 * s, r.y + 6.0 * s, 28.0 * s, 28.0 * s);
        if self.button(close, "X", false) {
            self.modal = Modal::None;
        }
        let area = Rect::new(r.x, r.y + 40.0 * s, r.w, r.h - 44.0 * s);
        let offset = self.scroll_area(PanelId::Shortcuts, area, lines.len() as f32 * row + 10.0 * s);
        clip(Some(area));
        let mut y = r.y + 50.0 * s - offset;
        let kx = r.x + 14.0 * s;
        let dx = r.x + r.w * 0.46;
        for (k, d) in lines {
            self.fonts.draw_fit(k, kx, y, fs, dx - kx - 8.0 * s, Theme::active());
            self.fonts.draw_fit(d, dx, y, fs, r.x + r.w - dx - 10.0 * s, Theme::text());
            y += row;
        }
        clip(None);
    }

    fn draw_render(&mut self) {
        let s = self.s();
        let (sw, sh) = (screen_width(), screen_height());
        draw_rectangle(0.0, 0.0, sw, sh, Theme::gap());
        let th = 34.0 * s;
        draw_rectangle(0.0, 0.0, sw, th, Theme::header());
        draw_texture_ex(&self.logo_small, 6.0 * s, 4.0 * s, WHITE, DrawTextureParams { dest_size: Some(vec2(th - 8.0 * s, th - 8.0 * s)), ..Default::default() });
        self.fonts.draw("Zalinius Render", th + 4.0 * s, th / 2.0, self.fs(), Theme::text());
        let close = Rect::new(sw - th - 4.0 * s, 3.0 * s, th, th - 6.0 * s);
        if self.button(close, "X", false) {
            self.close_modal();
            return;
        }
        let area = Rect::new(8.0 * s, th + 8.0 * s, sw - 16.0 * s, sh - th - 40.0 * s);
        if let Some(j) = &self.pt_job {
            // Path-traced image, letterboxed.
            let a = j.width as f32 / j.height as f32;
            let mut fw = area.w;
            let mut fh = fw / a;
            if fh > area.h {
                fh = area.h;
                fw = fh * a;
            }
            let fr = Rect::new(area.x + (area.w - fw) / 2.0, area.y + (area.h - fh) / 2.0, fw, fh);
            draw_texture_ex(&j.texture, fr.x, fr.y, WHITE, DrawTextureParams { dest_size: Some(vec2(fr.w, fr.h)), ..Default::default() });
            let done = j.is_done();
            let info = format!(
                "Frame {}  |  {}x{}  |  Sample {}/{}  |  {:.1}s  |  Nexus Path Tracer{}",
                self.frame, j.width, j.height, j.samples_done(), j.samples, j.elapsed(), if done { "" } else { "  |  rendering..." }
            );
            let prog = j.progress();
            if !done {
                draw_rectangle(0.0, th, sw * prog, 3.0 * s, Theme::accent());
            }
            self.fonts.draw_fit(&info, 10.0 * s, sh - 16.0 * s, self.fs() * 0.9, sw - 140.0 * s, Theme::text_dim());
            let br = Rect::new(sw - 120.0 * s, sh - 30.0 * s, 112.0 * s, 26.0 * s);
            if self.button(br, if done { "Save PNG" } else { "Save so far" }, done) {
                let base = self.current_file.clone().unwrap_or_else(|| "render".into());
                let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                let p = crate::files::docs_dir().join("renders").join(format!("{base}-{stamp}.png"));
                let r = self.pt_job.as_ref().unwrap().save_png(&p);
                match r {
                    Ok(_) => {
                        crate::files::publish_export(std::slice::from_ref(&p));
                        self.toast(format!("Saved {}", crate::files::nice_path(&p)))
                    }
                    Err(e) => self.toast(format!("Save failed: {e}")),
                }
            }
            return;
        }
        let fr = self.camera_frame(area, 1.0);
        // Checker-free "film" background in world colour.
        draw_rectangle(fr.x, fr.y, fr.w, fr.h, self.world_color);
        draw_rectangle(fr.x, fr.y, fr.w, fr.h * 0.5, lighten(self.world_color, 0.06));
        if let Some(rv) = self.camera_render_view(fr, fr) {
            self.draw_scene(&rv, Shading::Material, false);
        }
        let cam = self.scene_camera().map(|c| c.name.clone()).unwrap_or_default();
        let info = format!("Frame {}  |  {}x{}  |  {}  |  Nexus Raster", self.frame, self.res.0 as i32, self.res.1 as i32, cam);
        self.fonts.draw_centered(&info, sw / 2.0, sh - 16.0 * s, self.fs() * 0.95, Theme::text_dim());
    }
}

/// Outliner icon and colour for an object kind.
pub fn kind_icon(k: Kind) -> (Icon, Color) {
    match k {
        Kind::Camera => (Icon::Camera, hex(0x8fc66b)),
        Kind::Light => (Icon::Light, hex(0xf0d060)),
        Kind::Empty => (Icon::Empty, hex(0xd9a35f)),
        Kind::Armature => (Icon::Bone, hex(0x9fc0e0)),
        _ => (Icon::Mesh, hex(0xf2994a)),
    }
}
