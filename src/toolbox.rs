//! Windows that make tools easy to find and use:
//! - Tools: every tool by name, in sections, with a search box (Rail > Tools, F3).
//! - Import Image: pictures from a link (Google), the documents folder or a drop.
//! - Mesh Generator: one-piece models for Roblox, and Roblox mesh export.

use crate::app::{Action, App, MenuId, MenuItem, Modal, Tool};
use crate::gfx::*;
use crate::image_import::{list_images, Projection, Role};
use crate::sculpt::Mode;
use macroquad::prelude::*;

/// One-line explanations for the tools people look for most.
fn hint(label: &str) -> &'static str {
    match label {
        "Select" => "Tap objects to pick them",
        "R6 Character" | "Roblox R6 Character" => "Classic 6-part Roblox body",
        "Wedge" => "Exports as a real WedgePart",
        "UI Creator" => "Animated Roblox menus, shops, HUDs",
        "Corner Wedge" => "Exports as a CornerWedgePart",
        "Spawn Location" => "Where players appear",
        "Seat" => "Players can sit on it",
        "Truss" => "Players can climb it",
        "Snap to Studs" => "Round to whole studs",
        "Roblox Check" => "Find what lags or breaks",
        "Import Model" | "Import Model (.rbxm .glb .obj)..." => ".rbxm .rbxmx .glb .obj",
        "Export glTF (.glb)" => "For Blender, Studio, engines",
        "Animator" | "Animator (pose & animate)" => "Pose by dragging, keys save by themselves, trace a video",
        "Move" => "Drag the arrows to move",
        "Rotate" => "Drag the rings to turn",
        "Scale" => "Drag to make bigger or smaller",
        "Edit Mode" => "Move points, edges and faces",
        "Duplicate Objects" => "Copy the selection",
        "Delete" => "Remove the selection",
        "Shade Smooth" => "Round look, no hard edges",
        "Shade Flat" => "Low-poly look",
        "Apply Modifiers" => "Bake modifiers into the mesh",
        "Parent to Active Object" => "Children follow the last one picked",
        "Play Game" => "Play as a character",
        "Play Physics Test" => "Let things fall and bounce",
        "Insert Keyframe" => "Save this pose at this frame",
        "Extrude" => "Pull new faces out",
        "Inset Faces" => "A smaller face inside (then E)",
        "Inset Individual" => "Inset each face on its own",
        "Bevel" => "Round off the selected edges",
        "Loop Cut" => "Add an edge ring for detail",
        "Bridge Edge Loops" => "Connect two holes with a tube",
        "Spin (around 3D cursor)" => "Lathe a profile: vases, wheels",
        "Poke Faces" => "A point in the middle of faces",
        "Duplicate" => "Copy the selected faces",
        "Separate Selection" => "Selected faces become an object",
        "Merge by Distance" => "Weld points that touch",
        "Smooth Vertices" => "Relax the selected points",
        "Randomize" => "Jitter points: rocks, organic",
        "Triangulate" => "Split faces into triangles",
        "Tris to Quads" => "Clean triangles into quads",
        "Recalculate Normals" => "Fix inside-out faces",
        "Select Linked" => "The whole connected piece",
        "Select Edge Loop" => "A ring of edges (Alt click)",
        "Select More" | "Select Less" => "Grow or shrink the selection",
        "Dissolve Faces" => "Merge faces into one",
        "Dissolve Vertices" => "Remove points, keep the face",
        "Boolean Difference (cut)" | "Difference (cut)" => "Cut holes with other objects",
        "Boolean Union" | "Union" => "Merge overlapping objects",
        "Boolean Intersect" | "Intersect" => "Keep only the overlap",
        "Join" => "Selected objects become one",
        "Set Origin..." => "Move the pivot point",
        "Apply Transform..." => "Bake size and rotation",
        "Snap..." => "3D cursor and snapping",
        "Origin to Geometry" => "Pivot to the centre",
        "Origin to Bottom" => "Pivot to the floor point",
        "Origin to 3D Cursor" => "Pivot to the 3D cursor",
        "Wireframe" => "Edges become beams",
        "Weld" => "Merge close points",
        "Subdivide" => "Split faces for more detail",
        "Merge" | "Merge at Center" => "Weld points together",
        "Fill" => "Make a face between points",
        "Image" => "Picture, logo or terrain from an image",
        "Mesh Generator" => "Rocks, trees, swords... as one mesh",
        "Roblox Mesh (.obj)" => "One MeshPart with its texture",
        "Join into One Mesh" => "Many parts become one mesh",
        "Export to Roblox (.rbxm)" => "Parts and rigs for Studio",
        "Add Shape" => "Cube, sphere, cylinder...",
        "Builds" => "Houses, cars, castles...",
        "Human Rig" => "Bones for a character",
        _ => "",
    }
}

const ROLES: [(Role, &str); 5] = [(Role::Plane, "Picture"), (Role::Reference, "Reference"), (Role::Texture, "On object"), (Role::Extrude, "3D logo"), (Role::Heightmap, "Terrain")];

impl App {
    /// Every tool, for search: (section, label, shortcut, action), no repeats.
    fn all_tools(&self) -> Vec<(&'static str, &'static str, &'static str, Action)> {
        let mut out: Vec<(&'static str, &'static str, &'static str, Action)> = Vec::new();
        let push = |sec: &'static str, items: Vec<MenuItem>, out: &mut Vec<_>| {
            let mut sec = sec;
            for it in items {
                match it {
                    MenuItem::Header(h) => sec = h,
                    MenuItem::Item(l, k, a) => {
                        if !out.iter().any(|(_, ol, _, oa): &(&str, &str, &str, Action)| *ol == l || (*oa == a && !matches!(a, Action::OpenMenu(_)))) {
                            out.push((sec, l, k, a));
                        }
                    }
                    MenuItem::Sep => {}
                }
            }
        };
        push("Create", self.create_tools(), &mut out);
        push("Roblox", self.roblox_tools(), &mut out);
        for (sec, id) in [
            ("Object", MenuId::Object),
            ("Edit Mesh", MenuId::Mesh),
            ("Sculpt", MenuId::Sculpt),
            ("Paint", MenuId::Paint),
            ("Pose", MenuId::Pose),
            ("Bones", MenuId::Armature),
            ("Modifiers", MenuId::AddModifier),
            ("Origin & Boolean", MenuId::ObjTools),
            ("Apply", MenuId::Apply),
            ("Snap", MenuId::Snap),
            ("Add", MenuId::Add),
            ("Select", MenuId::Select),
            ("View", MenuId::View),
            ("Edit", MenuId::Edit),
            ("File", MenuId::File),
            ("Render", MenuId::Render),
            ("Window", MenuId::Window),
            ("Help", MenuId::Help),
        ] {
            push(sec, self.menu_items(id), &mut out);
        }
        out
    }

    fn create_tools(&self) -> Vec<MenuItem> {
        use MenuItem::*;
        vec![
            Item("Add Shape", "Shift A", Action::OpenMenu(MenuId::Add)),
            Item("Builds", "", Action::OpenMenu(MenuId::Add)),
            Item("Mesh Generator", "", Action::MeshGen),
            Item("UI Creator", "", Action::UiCreator),
            Item("Image", "", Action::ImportImage),
            Item("Human Rig", "", Action::AddHumanRig),
        ]
    }

    fn roblox_tools(&self) -> Vec<MenuItem> {
        use MenuItem::*;
        vec![
            Item("R6 Character", "", Action::AddRobloxRig(false)),
            Item("Animator", "", Action::Animator),
            Item("Wedge", "", Action::AddRobloxPart(0)),
            Item("Corner Wedge", "", Action::AddRobloxPart(1)),
            Item("Spawn Location", "", Action::AddRobloxPart(2)),
            Item("Seat", "", Action::AddRobloxPart(3)),
            Item("Truss", "", Action::AddRobloxPart(4)),
            Item("Snap to Studs", "", Action::SnapStuds),
            Item("UI Creator", "", Action::UiCreator),
            Item("Roblox Check", "", Action::RobloxCheck),
            Item("Import Model", "", Action::ImportModel),
            Item("Roblox Mesh (.obj)", "", Action::RobloxMesh),
            Item("Join into One Mesh", "", Action::JoinMeshes),
            Item("Export to Roblox (.rbxm)", "", Action::ExportRoblox),
            Item("Export glTF (.glb)", "", Action::ExportGlb),
        ]
    }

    /// Typing into a window's search box (desktop keys and the phone keyboard).
    fn type_into(&mut self, max: usize) -> bool {
        let mut changed = false;
        let mut erased = false;
        while let Some(c) = get_char_pressed() {
            if c == '\u{8}' || c == '\u{7f}' {
                self.tool_query.pop();
                erased = true;
                changed = true;
            } else if !c.is_control() && self.tool_query.chars().count() < max {
                self.tool_query.push(c);
                changed = true;
            }
        }
        if !erased && (is_key_pressed(KeyCode::Backspace) || is_key_pressed(KeyCode::Delete)) {
            self.tool_query.pop();
            changed = true;
        }
        changed
    }

    /// A grid of big labelled tiles. Returns the clicked action.
    fn tiles(&mut self, items: &[(&'static str, &'static str, Action)], x: f32, y: &mut f32, w: f32) -> Option<Action> {
        let s = self.s();
        let fs = self.fs();
        let cols = ((w / (175.0 * s)).floor() as usize).clamp(1, 5);
        let gap = 6.0 * s;
        let tw = (w - gap * (cols as f32 - 1.0)) / cols as f32;
        let th = 46.0 * s;
        let mut hit_a = None;
        for (k, (label, key, a)) in items.iter().enumerate() {
            let r = Rect::new(x + (k % cols) as f32 * (tw + gap), *y + (k / cols) as f32 * (th + gap), tw, th);
            let hov = self.hover(r);
            round_rect(r, 8.0 * s, if hov { Theme::widget_hover() } else { Theme::widget() });
            // Long "keys" are section names (search results): show them as a second line.
            let (h, key) = match hint(label) {
                "" if key.len() > 9 => (*key, ""),
                h => (h, *key),
            };
            let ty = if h.is_empty() { r.center().y } else { r.y + th * 0.34 };
            let kw = if h.is_empty() && !key.is_empty() { self.fonts.width(key, fs * 0.78) + 10.0 * s } else { 0.0 };
            self.fonts.draw_fit(label, r.x + 10.0 * s, ty, fs, tw - 20.0 * s - kw, Theme::text());
            if !h.is_empty() {
                self.fonts.draw_fit(h, r.x + 10.0 * s, r.y + th * 0.72, fs * 0.78, tw - 20.0 * s, Theme::text_dim());
            } else if !key.is_empty() {
                let kw = self.fonts.width(key, fs * 0.78);
                self.fonts.draw(key, r.x + tw - kw - 8.0 * s, r.center().y, fs * 0.78, Theme::text_dim());
            }
            if self.click(r) && !self.ptr.moved {
                hit_a = Some(*a);
            }
        }
        let rows = (items.len() + cols - 1) / cols;
        *y += rows as f32 * (th + gap);
        hit_a
    }

    fn section(&mut self, title: &str, x: f32, y: &mut f32) {
        let s = self.s();
        self.fonts.draw(title, x, *y + 10.0 * s, self.fs() * 0.9, Theme::accent());
        *y += 24.0 * s;
    }

    pub fn draw_tools(&mut self) {
        let s = self.s();
        let fs = self.fs();
        let w = (screen_width() - 24.0 * s).min(820.0 * s);
        let h = screen_height() - 24.0 * s;
        let r = self.modal_box(w, h);
        icon(Icon::Tools, vec2(r.x + 22.0 * s, r.y + 22.0 * s), 18.0 * s, Theme::accent());
        self.fonts.draw("Tools", r.x + 40.0 * s, r.y + 22.0 * s, fs * 1.1, Theme::text());
        let close = Rect::new(r.x + r.w - 40.0 * s, r.y + 6.0 * s, 32.0 * s, 32.0 * s);
        if self.button(close, "X", false) {
            self.close_tools();
            return;
        }
        // Search box: type to filter every tool in the app.
        let sr = Rect::new(r.x + 110.0 * s, r.y + 7.0 * s, r.w - 160.0 * s, 30.0 * s);
        round_rect(sr, 15.0 * s, Theme::field());
        round_rect_outline(sr, 15.0 * s, 1.0, if self.tool_query.is_empty() { Theme::outline() } else { Theme::accent() });
        self.type_into(40);
        let shown = if self.tool_query.is_empty() { "Search every tool (type a name)".to_string() } else { format!("{}|", self.tool_query) };
        self.fonts.draw_fit(&shown, sr.x + 14.0 * s, sr.center().y, fs, sr.w - 60.0 * s, if self.tool_query.is_empty() { Theme::text_dim() } else { Theme::text() });
        if !self.tool_query.is_empty() {
            let xr = Rect::new(sr.x + sr.w - 30.0 * s, sr.y, 30.0 * s, sr.h);
            self.fonts.draw_centered("x", xr.center().x, xr.center().y, fs, Theme::text_dim());
            if self.click(xr) {
                self.tool_query.clear();
            }
        } else if self.click(sr) && self.mobile {
            macroquad::miniquad::window::show_keyboard(true);
        }
        let x = r.x + 14.0 * s;
        let tw = r.w - 28.0 * s;
        let sc = self.modal_scroll_begin(r, 44.0 * s);
        let top = r.y + 48.0 * s;
        let mut y = top - sc;
        let mut picked = None;
        let q = self.tool_query.trim().to_ascii_lowercase();
        if !q.is_empty() {
            let found: Vec<(&'static str, &'static str, Action)> = self
                .all_tools()
                .into_iter()
                .filter(|(sec, l, _, _)| l.to_ascii_lowercase().contains(&q) || hint(l).to_ascii_lowercase().contains(&q) || sec.to_ascii_lowercase().contains(&q))
                .map(|(sec, l, k, a)| (l, if k.is_empty() { sec } else { k }, a))
                .collect();
            if found.is_empty() {
                self.fonts.draw("No tool with that name. Try: move, mirror, sculpt, image, roblox, rig", x, y + 14.0 * s, fs, Theme::text_dim());
                y += 30.0 * s;
            } else {
                self.section(&format!("{} found", found.len()), x, &mut y);
                picked = picked.or(self.tiles(&found, x, &mut y, tw));
            }
        } else {
            // Modes.
            self.section("Mode", x, &mut y);
            let modes = [(Mode::Object, "Object"), (Mode::Edit, "Edit"), (Mode::Sculpt, "Sculpt"), (Mode::Paint, "Paint"), (Mode::Pose, "Pose")];
            let mw = (tw - 4.0 * 6.0 * s) / 5.0;
            for (k, (m, l)) in modes.iter().enumerate() {
                let br = Rect::new(x + k as f32 * (mw + 6.0 * s), y, mw, 34.0 * s);
                if self.button(br, l, self.mode() == *m) {
                    picked = Some(Action::SetMode(*m));
                }
            }
            y += 44.0 * s;
            if matches!(self.mode(), Mode::Object | Mode::Edit | Mode::Pose) {
                self.section("Transform", x, &mut y);
                let t = [("Select", "W", Action::Tool(Tool::Select)), ("Move", "G", Action::Tool(Tool::Move)), ("Rotate", "R", Action::Tool(Tool::Rotate)), ("Scale", "S", Action::Tool(Tool::Scale))];
                picked = picked.or(self.tiles(&t, x, &mut y, tw));
            }
            // What the current mode can do, from its menu (with its sections).
            let mode_menu = match self.mode() {
                Mode::Edit if self.in_rig() => MenuId::Armature,
                Mode::Edit => MenuId::Mesh,
                Mode::Sculpt => MenuId::Sculpt,
                Mode::Paint => MenuId::Paint,
                Mode::Pose => MenuId::Pose,
                Mode::Object => MenuId::Object,
            };
            let title = match mode_menu {
                MenuId::Mesh => "Edit Mesh",
                MenuId::Sculpt => "Sculpt Brushes",
                MenuId::Paint => "Paint Brushes",
                MenuId::Pose => "Pose",
                MenuId::Snap => "Snap",
                MenuId::Apply => "Apply",
                MenuId::ObjTools => "Origin & Boolean",
                MenuId::Armature => "Bones",
                _ => "Object",
            };
            let mut groups: Vec<(&'static str, Vec<(&'static str, &'static str, Action)>)> = vec![(title, Vec::new())];
            for it in self.menu_items(mode_menu) {
                match it {
                    MenuItem::Header(h) => groups.push((h, Vec::new())),
                    MenuItem::Item(l, k, a) => groups.last_mut().unwrap().1.push((l, k, a)),
                    MenuItem::Sep => {}
                }
            }
            let flat = |v: Vec<MenuItem>| -> Vec<(&'static str, &'static str, Action)> {
                v.into_iter().filter_map(|it| if let MenuItem::Item(l, k, a) = it { Some((l, k, a)) } else { None }).collect()
            };
            groups.push(("Create", flat(self.create_tools())));
            groups.push(("Roblox", flat(self.roblox_tools())));
            if self.mode() == Mode::Object {
                groups.push(("Modeling", flat(self.menu_items(MenuId::ObjTools))));
                groups.push(("Modifiers", flat(self.menu_items(MenuId::AddModifier))));
            }
            for (t, items) in groups {
                if items.is_empty() {
                    continue;
                }
                self.section(t, x, &mut y);
                picked = picked.or(self.tiles(&items, x, &mut y, tw));
                y += 4.0 * s;
            }
            self.fonts.draw("Tip: type to search; every menu item in the app is here.", x, y + 12.0 * s, fs * 0.85, Theme::text_dim());
            y += 30.0 * s;
        }
        self.modal_scroll_end(y + sc - top + 8.0 * s);
        if let Some(a) = picked {
            self.close_tools();
            let anchor = vec2(self.lay.rail.x.max(1.0), self.lay.viewport.y + 40.0 * s);
            match a {
                Action::OpenMenu(id) => self.open_menu(id, anchor),
                a => self.act(a),
            }
        }
    }

    fn close_tools(&mut self) {
        self.modal = Modal::None;
        self.tool_query.clear();
        if self.mobile {
            macroquad::miniquad::window::show_keyboard(false);
        }
    }

    // ------------------------------------------------------------------ Import Image

    pub fn draw_import_image(&mut self) {
        let s = self.s();
        let fs = self.fs();
        let w = (screen_width() - 24.0 * s).min(620.0 * s);
        let h = screen_height() - 24.0 * s;
        let r = self.modal_box(w, h);
        icon(Icon::Plus, vec2(r.x + 22.0 * s, r.y + 22.0 * s), 18.0 * s, hex(0x4fc3a1));
        self.fonts.draw("Import Image", r.x + 40.0 * s, r.y + 22.0 * s, fs * 1.1, Theme::text());
        let close = Rect::new(r.x + r.w - 40.0 * s, r.y + 6.0 * s, 32.0 * s, 32.0 * s);
        if self.button(close, "X", false) {
            self.modal = Modal::None;
            return;
        }
        let x = r.x + 14.0 * s;
        let tw = r.w - 28.0 * s;
        let rh = 34.0 * s;
        let sc = self.modal_scroll_begin(r, 44.0 * s);
        let top = r.y + 48.0 * s;
        let mut y = top - sc;
        self.section("Use the picture as", x, &mut y);
        let bw = (tw - 4.0 * 6.0 * s) / 5.0;
        for (k, (role, l)) in ROLES.iter().enumerate() {
            if self.button(Rect::new(x + k as f32 * (bw + 6.0 * s), y, bw, rh), l, self.import_role == *role) {
                self.import_role = *role;
            }
        }
        y += rh + 6.0 * s;
        let what = match self.import_role {
            Role::Plane => "A standing picture: posters, signs, paintings, decals.",
            Role::Reference => "A big board behind your model: build on top of a blueprint or photo.",
            Role::Texture => "Put the picture on the selected object.",
            Role::Extrude => "The picture's shape as a thick 3D model: logos, emblems, pixel art.",
            Role::Heightmap => "Hills from the picture: brighter is higher.",
        };
        self.fonts.draw_fit(what, x, y + 10.0 * s, fs * 0.9, tw, Theme::text_dim());
        y += 26.0 * s;
        if self.import_role == Role::Texture {
            let pw = (tw - 2.0 * 6.0 * s) / 3.0;
            for (k, (p, l)) in [(Projection::Front, "From the front"), (Projection::Box, "Every side"), (Projection::Wrap, "Wrap around")].iter().enumerate() {
                if self.button(Rect::new(x + k as f32 * (pw + 6.0 * s), y, pw, rh), l, self.import_proj == *p) {
                    self.import_proj = *p;
                }
            }
            y += rh + 8.0 * s;
        }
        if matches!(self.import_role, Role::Extrude | Role::Heightmap) {
            self.fonts.draw("Detail", x, y + rh / 2.0, fs, Theme::text());
            let dw = (tw - 80.0 * s - 4.0 * 6.0 * s) / 5.0;
            for d in 1..=5u32 {
                if self.button(Rect::new(x + 80.0 * s + (d - 1) as f32 * (dw + 6.0 * s), y, dw, rh), &d.to_string(), self.import_detail == d) {
                    self.import_detail = d;
                }
            }
            y += rh + 8.0 * s;
        }
        // From the web.
        self.section("From the web", x, &mut y);
        let big = 44.0 * s;
        let hw = (tw - 8.0 * s) / 2.0;
        let pr = Rect::new(x, y, hw, big);
        round_rect(pr, 8.0 * s, if self.hover(pr) { hex(0x37b565) } else { hex(0x2f9e55) });
        self.fonts.draw_centered("Paste image link", pr.center().x, pr.center().y, fs * 1.05, WHITE);
        if self.click(pr) {
            match crate::clip::paste().map(|t| t.trim().to_string()).filter(|t| t.starts_with("http") || t.starts_with("data:image")) {
                Some(link) => self.start_import(&link),
                None => self.begin_text(crate::files::TextPurpose::ImageLink, String::new()),
            }
            return;
        }
        let gr = Rect::new(x + hw + 8.0 * s, y, hw, big);
        if self.button(gr, "Find on Google Images", false) {
            crate::account::open_url("https://www.google.com/search?tbm=isch&q=");
            self.toast("Long-press a picture > Copy image address, then come back and tap Paste image link");
        }
        y += big + 6.0 * s;
        self.fonts.draw_fit("On Google: open a picture, long-press it, Copy image address. Or ask your AI: it can search and import pictures itself.", x, y + 10.0 * s, fs * 0.82, tw, Theme::text_dim());
        y += 28.0 * s;
        // From the documents folder.
        self.section("Pictures in your Zalinius folder", x, &mut y);
        let files = list_images();
        if files.is_empty() {
            let where_ = if cfg!(target_os = "ios") { "Files app > On My iPhone > Zalinius" } else { "the Zalinius documents folder" };
            self.fonts.draw_fit(&format!("None yet. Put PNG/JPEG/WebP pictures in {where_}."), x, y + 10.0 * s, fs * 0.9, tw, Theme::text_dim());
            y += 26.0 * s;
            self.fonts.draw_fit(&crate::files::docs_dir().display().to_string(), x, y + 10.0 * s, fs * 0.78, tw, Theme::text_dim());
            y += 26.0 * s;
        } else {
            for f in files {
                let fr = Rect::new(x, y, tw, rh);
                if self.button(fr, &f, false) {
                    self.start_import(&f);
                    return;
                }
                y += rh + 4.0 * s;
            }
        }
        if !self.mobile {
            self.fonts.draw("Tip: you can also drop picture files onto the window.", x, y + 12.0 * s, fs * 0.85, Theme::text_dim());
            y += 28.0 * s;
        }
        self.modal_scroll_end(y + sc - top + 8.0 * s);
    }

    /// Imports `src` with the window's choices.
    pub fn start_import(&mut self, src: &str) {
        let target = if self.import_role == Role::Texture {
            match self.scene.active.filter(|&i| self.scene.objects.get(i).map_or(false, |o| o.mesh.is_some())) {
                Some(i) => Some(i),
                None => {
                    self.toast("Select an object first to put the picture on it");
                    return;
                }
            }
        } else {
            None
        };
        self.push_undo();
        match self.import_image(src, self.import_role, self.import_proj, target, None, 0.0) {
            Ok(n) => {
                self.modal = Modal::None;
                self.toast(format!("Importing the picture onto {n}..."));
            }
            Err(e) => {
                self.undo.pop();
                self.toast(format!("Import failed: {e}"));
            }
        }
    }

    /// Picture files dropped on the window (desktop).
    pub fn take_dropped_files(&mut self) {
        let n = macroquad::miniquad::window::dropped_file_count();
        for i in 0..n {
            let Some(p) = macroquad::miniquad::window::dropped_file_path(i) else { continue };
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            if crate::model_import::MODEL_EXTS.contains(&ext.as_str()) {
                self.push_undo();
                match self.import_model(&p.display().to_string()) {
                    Ok(n) => self.toast(format!("Imported {n} from {}", p.file_name().and_then(|f| f.to_str()).unwrap_or("the file"))),
                    Err(e) => {
                        self.undo.pop();
                        self.toast(format!("Import failed: {e}"));
                    }
                }
                continue;
            }
            if ["png", "jpg", "jpeg", "webp", "gif", "bmp"].contains(&ext.as_str()) {
                let role = if self.import_role == Role::Texture && self.scene.active.is_none() { Role::Plane } else { self.import_role };
                let target = if role == Role::Texture { self.scene.active } else { None };
                self.push_undo();
                match self.import_image(&p.display().to_string(), role, self.import_proj, target, None, 0.0) {
                    Ok(n) => self.toast(format!("Importing {} onto {n}", p.file_name().and_then(|f| f.to_str()).unwrap_or("picture"))),
                    Err(e) => self.toast(format!("Import failed: {e}")),
                }
            }
        }
    }

    // ------------------------------------------------------------------ Import Model / Roblox Check

    pub fn draw_import_model(&mut self) {
        let s = self.s();
        let fs = self.fs();
        let w = (screen_width() - 24.0 * s).min(620.0 * s);
        let h = screen_height() - 24.0 * s;
        let r = self.modal_box(w, h);
        icon(Icon::Plus, vec2(r.x + 22.0 * s, r.y + 22.0 * s), 18.0 * s, hex(0x5b9a35));
        self.fonts.draw("Import Model", r.x + 40.0 * s, r.y + 22.0 * s, fs * 1.1, Theme::text());
        let close = Rect::new(r.x + r.w - 40.0 * s, r.y + 6.0 * s, 32.0 * s, 32.0 * s);
        if self.button(close, "X", false) {
            self.modal = Modal::None;
            return;
        }
        let x = r.x + 14.0 * s;
        let tw = r.w - 28.0 * s;
        let rh = 34.0 * s;
        let sc = self.modal_scroll_begin(r, 44.0 * s);
        let top = r.y + 48.0 * s;
        let mut y = top - sc;
        self.fonts.draw_fit("Roblox .rbxm / .rbxmx (parts, wedges, models), glTF .glb and .obj.", x, y + 10.0 * s, fs * 0.9, tw, Theme::text_dim());
        y += 28.0 * s;
        let big = 44.0 * s;
        let pr = Rect::new(x, y, tw, big);
        round_rect(pr, 8.0 * s, if self.hover(pr) { hex(0x6aae40) } else { hex(0x5b9a35) });
        self.fonts.draw_centered("Paste a file link", pr.center().x, pr.center().y, fs * 1.05, WHITE);
        if self.click(pr) {
            match crate::clip::paste().map(|t| t.trim().to_string()).filter(|t| t.starts_with("http")) {
                Some(link) => self.start_model_import(&link),
                None => self.toast("Copy a direct link to a .rbxm, .glb or .obj file first"),
            }
            return;
        }
        y += big + 10.0 * s;
        self.section("Files on this device", x, &mut y);
        let files = crate::model_import::list_models();
        if files.is_empty() {
            let where_ = if cfg!(target_os = "ios") {
                "Files app > On My iPhone > Zalinius".to_string()
            } else if cfg!(target_os = "android") {
                "Download (or Download/Zalinius)".to_string()
            } else {
                crate::files::nice_path(&crate::files::docs_dir())
            };
            self.fonts.draw_fit(&format!("None yet. Put model files in {where_}."), x, y + 10.0 * s, fs * 0.9, tw, Theme::text_dim());
            y += 26.0 * s;
        } else {
            for f in files {
                let fr = Rect::new(x, y, tw, rh);
                let label = std::path::Path::new(&f).file_name().and_then(|n| n.to_str()).unwrap_or(&f).to_string();
                if self.button(fr, &label, false) {
                    self.start_model_import(&f);
                    return;
                }
                y += rh + 4.0 * s;
            }
        }
        if !self.mobile {
            self.fonts.draw("Tip: you can also drop model files onto the window.", x, y + 12.0 * s, fs * 0.85, Theme::text_dim());
            y += 28.0 * s;
        }
        self.modal_scroll_end(y + sc - top + 8.0 * s);
    }

    fn start_model_import(&mut self, src: &str) {
        self.push_undo();
        match self.import_model(src) {
            Ok(n) => {
                self.modal = Modal::None;
                self.act(Action::FrameSel);
                self.toast(format!("Imported {n}"));
            }
            Err(e) => {
                self.undo.pop();
                self.toast(format!("Import failed: {e}"));
            }
        }
    }

    pub fn draw_roblox_check(&mut self) {
        let s = self.s();
        let fs = self.fs();
        let w = (screen_width() - 24.0 * s).min(620.0 * s);
        let h = (screen_height() - 24.0 * s).min(520.0 * s);
        let r = self.modal_box(w, h);
        icon(Icon::Tools, vec2(r.x + 22.0 * s, r.y + 22.0 * s), 18.0 * s, hex(0x5b9a35));
        self.fonts.draw("Roblox Check", r.x + 40.0 * s, r.y + 22.0 * s, fs * 1.1, Theme::text());
        let close = Rect::new(r.x + r.w - 40.0 * s, r.y + 6.0 * s, 32.0 * s, 32.0 * s);
        if self.button(close, "X", false) {
            self.modal = Modal::None;
            return;
        }
        let x = r.x + 14.0 * s;
        let tw = r.w - 28.0 * s;
        let sc = self.modal_scroll_begin(r, 44.0 * s);
        let top = r.y + 48.0 * s;
        let mut y = top - sc;
        for line in self.roblox_check() {
            // Wrap each note over as many lines as it needs.
            let mut cur = String::new();
            for word in line.split(' ') {
                let next = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
                if self.fonts.width(&next, fs * 0.95) > tw - 14.0 * s && !cur.is_empty() {
                    self.fonts.draw(&cur, x + 14.0 * s, y + 10.0 * s, fs * 0.95, Theme::text());
                    y += 22.0 * s;
                    cur = word.to_string();
                } else {
                    cur = next;
                }
            }
            draw_rectangle(x, y + 4.0 * s, 6.0 * s, 6.0 * s, Theme::accent());
            self.fonts.draw(&cur, x + 14.0 * s, y + 10.0 * s, fs * 0.95, Theme::text());
            y += 32.0 * s;
        }
        let bw = (tw - 8.0 * s) / 2.0;
        if self.button(Rect::new(x, y, bw, 36.0 * s), "Export to Roblox (.rbxm)", false) {
            self.modal = Modal::None;
            self.act(Action::ExportRoblox);
            return;
        }
        if self.button(Rect::new(x + bw + 8.0 * s, y, bw, 36.0 * s), "Roblox Mesh (.obj)", false) {
            self.modal = Modal::None;
            self.act(Action::RobloxMesh);
            return;
        }
        y += 44.0 * s;
        self.modal_scroll_end(y + sc - top + 8.0 * s);
    }

    // ------------------------------------------------------------------ Mesh Generator

    pub fn draw_meshgen(&mut self) {
        use crate::meshgen::{Opts, KINDS, ROBLOX_MAX_TRIS};
        let s = self.s();
        let fs = self.fs();
        let w = (screen_width() - 24.0 * s).min(720.0 * s);
        let h = screen_height() - 24.0 * s;
        let r = self.modal_box(w, h);
        icon(Icon::Tools, vec2(r.x + 22.0 * s, r.y + 22.0 * s), 18.0 * s, hex(0xf5a623));
        self.fonts.draw("Mesh Generator", r.x + 40.0 * s, r.y + 22.0 * s, fs * 1.1, Theme::text());
        let close = Rect::new(r.x + r.w - 40.0 * s, r.y + 6.0 * s, 32.0 * s, 32.0 * s);
        if self.button(close, "X", false) {
            self.modal = Modal::None;
            return;
        }
        let x = r.x + 14.0 * s;
        let tw = r.w - 28.0 * s;
        let rh = 34.0 * s;
        let sc = self.modal_scroll_begin(r, 44.0 * s);
        let top = r.y + 48.0 * s;
        let mut y = top - sc;
        self.fonts.draw_fit("Each one is a single mesh with its colours baked in: one Roblox MeshPart.", x, y + 10.0 * s, fs * 0.88, tw, Theme::text_dim());
        y += 26.0 * s;
        self.section("Detail", x, &mut y);
        let dw = (tw - 4.0 * 6.0 * s) / 5.0;
        for d in 1..=5u32 {
            let l = ["1 Blocky", "2", "3", "4", "5 Smooth"][d as usize - 1];
            if self.button(Rect::new(x + (d - 1) as f32 * (dw + 6.0 * s), y, dw, rh), l, self.gen_detail == d) {
                self.gen_detail = d;
            }
        }
        y += rh + 8.0 * s;
        self.section("Tap to make one (each tap makes a new variation)", x, &mut y);
        let items: Vec<(&'static str, &'static str, Action)> = KINDS.iter().enumerate().map(|(k, (_, l))| (*l, "", Action::Generate(k as u8))).collect();
        let picked = self.tiles(&items, x, &mut y, tw);
        y += 6.0 * s;
        self.section("Roblox", x, &mut y);
        let ro: Vec<(&'static str, &'static str, Action)> = vec![("Roblox Mesh (.obj)", "", Action::RobloxMesh), ("Join into One Mesh", "", Action::JoinMeshes)];
        let picked = picked.or(self.tiles(&ro, x, &mut y, tw));
        self.fonts.draw_fit(&format!("Uses the selected objects (or everything). Kept under {ROBLOX_MAX_TRIS} triangles. In Studio: Import 3D, pick the .obj."), x, y + 10.0 * s, fs * 0.82, tw, Theme::text_dim());
        y += 28.0 * s;
        self.section("From a picture", x, &mut y);
        let pic: Vec<(&'static str, &'static str, Action)> = vec![("3D logo from picture", "", Action::ImportAs(3)), ("Terrain from picture", "", Action::ImportAs(4))];
        let picked = picked.or(self.tiles(&pic, x, &mut y, tw));
        self.modal_scroll_end(y + sc - top + 8.0 * s);
        match picked {
            Some(Action::Generate(k)) => {
                let kind = KINDS[k as usize % KINDS.len()].0;
                self.gen_seed = self.gen_seed.wrapping_mul(1103515245).wrapping_add(12345);
                let opts = Opts { seed: self.gen_seed % 100_000, detail: self.gen_detail, ..Default::default() };
                self.push_undo();
                // Stand it beside the last one so a few can be compared.
                match self.generate_mesh(kind, &opts, None, None) {
                    Ok(i) => {
                        self.select_only(i);
                        let n = self.scene.objects[i].name.clone();
                        let tris = self.scene.objects[i].mesh.as_ref().map_or(0, crate::meshgen::tri_count);
                        self.modal = Modal::None;
                        self.act(Action::FrameSel);
                        self.toast(format!("{n}: one mesh, {tris} triangles (Add > Mesh Generator for more)"));
                    }
                    Err(e) => {
                        self.undo.pop();
                        self.toast(e);
                    }
                }
            }
            Some(a) => {
                self.modal = Modal::None;
                self.act(a);
            }
            None => {}
        }
    }

    /// Roblox mesh export / join for the selection (or every mesh).
    pub fn roblox_mesh_ui(&mut self, join: bool) {
        let mut idx: Vec<usize> = (0..self.scene.objects.len()).filter(|&i| self.scene.objects[i].selected && self.scene.objects[i].mesh.is_some()).collect();
        if idx.is_empty() {
            idx = (0..self.scene.objects.len()).filter(|&i| self.scene.objects[i].mesh.is_some() && self.scene.objects[i].visible).collect();
        }
        if idx.is_empty() {
            self.toast("Nothing to export: add or select a mesh");
            return;
        }
        let name = self.scene.objects[idx[0]].name.split('/').next().unwrap_or("Mesh").to_string();
        if join {
            self.push_undo();
            match self.join_into_one(&idx, &name, crate::meshgen::ROBLOX_MAX_TRIS) {
                Ok((i, j)) => {
                    self.select_only(i);
                    self.toast(format!("Joined {} parts into one mesh ({} triangles{})", idx.len(), j.tris, if j.reduced { ", reduced for Roblox" } else { "" }));
                }
                Err(e) => {
                    self.undo.pop();
                    self.toast(e);
                }
            }
        } else {
            match self.join_meshes(&idx, crate::meshgen::ROBLOX_MAX_TRIS).and_then(|j| self.write_roblox_mesh(&j, &name).map(|p| (p, j.tris))) {
                Ok((p, t)) => self.toast(format!("Saved {} ({t} triangles) - in Studio: Import 3D", crate::files::nice_path(&p))),
                Err(e) => self.toast(format!("Export failed: {e}")),
            }
        }
    }
}
