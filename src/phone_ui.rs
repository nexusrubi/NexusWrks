//! Phone layout (landscape phones and tablets), in the style of mobile 3D apps:
//! one icon bar on top, a rail of big buttons on the right (Outliner, Properties,
//! Add, Tools, AI, Play), and the Outliner / Properties as a floating panel over
//! the 3D view instead of columns that take space all the time.

use crate::app::*;
use crate::edit::SelMode;
use crate::gfx::*;
use crate::sculpt::Mode;
use macroquad::prelude::*;

impl App {
    /// A rounded icon button for the phone bars.
    fn pbtn(&mut self, r: Rect, ic: Icon, active: bool) -> bool {
        let s = self.s();
        let hov = self.hover(r);
        if active {
            round_rect(r, 7.0 * s, Theme::accent());
        } else if hov {
            round_rect(r, 7.0 * s, Theme::widget_hover());
        }
        icon(ic, r.center(), r.h * 0.56, if active { Theme::on_accent() } else { Theme::text() });
        self.click(r)
    }

    pub fn draw_phone_bar(&mut self) {
        let s = self.s();
        let r = self.lay.top;
        draw_rectangle(r.x, r.y, r.w, r.h, Theme::header());
        draw_line(r.x, r.y + r.h, r.x + r.w, r.y + r.h, 1.0, Theme::gap());
        let fs = self.fs();
        let pad = 6.0 * s;
        let bh = r.h - 8.0 * s;
        let bw = bh * 1.15;
        let y = r.y + 4.0 * s;
        let mut x = r.x + pad;
        // ☰  undo  redo
        let open = matches!(self.menu, Some((MenuId::Main, _)));
        if self.pbtn(Rect::new(x, y, bw, bh), Icon::Menu, open) {
            self.open_menu(MenuId::Main, vec2(x, r.y + r.h));
        }
        x += bw + 2.0 * s;
        if self.pbtn(Rect::new(x, y, bw, bh), Icon::Undo, false) {
            self.act(Action::Undo);
        }
        x += bw + 2.0 * s;
        if self.pbtn(Rect::new(x, y, bw, bh), Icon::Redo, false) {
            self.act(Action::Redo);
        }
        x += bw + 6.0 * s;
        draw_line(x, y + 4.0 * s, x, y + bh - 4.0 * s, 1.0, Theme::text_dim());
        x += 6.0 * s;

        // Right side first: shading, snap, view settings.
        let mut rx = r.x + r.w - pad;
        rx -= bw;
        let open = matches!(self.menu, Some((MenuId::View, _)));
        if self.pbtn(Rect::new(rx, y, bw, bh), Icon::Sliders, open) {
            self.open_menu(MenuId::View, vec2(rx, r.y + r.h));
        }
        rx -= 6.0 * s;
        let group = [(Icon::Wire, Shading::Wire), (Icon::Solid, Shading::Solid), (Icon::Material, Shading::Material)];
        let gw = group.len() as f32 * bw;
        rx -= gw;
        round_rect(Rect::new(rx, y, gw, bh), bh / 2.0, Theme::widget());
        for (i, (ic, mode)) in group.iter().enumerate() {
            let br = Rect::new(rx + i as f32 * bw, y, bw, bh);
            let on = self.shading == *mode;
            if on {
                round_rect(Rect::new(br.x + 2.0 * s, br.y + 2.0 * s, br.w - 4.0 * s, br.h - 4.0 * s), (bh - 4.0 * s) / 2.0, Theme::accent());
            }
            icon(*ic, br.center(), bh * 0.5, if on { Theme::on_accent() } else { Theme::text_dim() });
            if self.click(br) {
                self.act(Action::Shade(*mode));
            }
        }
        rx -= 6.0 * s + bw;
        if self.pbtn(Rect::new(rx, y, bw, bh), Icon::Magnet, self.snap) {
            self.act(Action::ToggleSnap);
        }
        rx -= 2.0 * s + bw;
        if self.pbtn(Rect::new(rx, y, bw, bh), Icon::Grid, self.view.ortho) {
            self.act(Action::TogglePersp);
        }

        // Mode dropdown.
        let mode = self.mode();
        let (mode_icon, label) = match mode {
            Mode::Edit => (Icon::Mesh, mode.label()),
            Mode::Sculpt => (Icon::Sculpt, mode.label()),
            Mode::Paint => (Icon::Paint, mode.label()),
            Mode::Pose => (Icon::Bone, mode.label()),
            Mode::Object => (Icon::Object, mode.label()),
        };
        let room = rx - 8.0 * s - x;
        let full = self.fonts.width(label, fs) + bh + 30.0 * s;
        let mw = if room > full + 4.0 * bw { full } else { bh * 1.6 };
        let mr = Rect::new(x, y, mw, bh);
        let open = matches!(self.menu, Some((MenuId::Mode, _)));
        round_rect(mr, bh / 2.0, if open { Theme::accent() } else if self.hover(mr) { Theme::widget_hover() } else { Theme::widget() });
        let dot = match mode {
            Mode::Object => hex(0xe8743b),
            Mode::Edit => hex(0x3d8bfd),
            Mode::Sculpt => hex(0xd94fbf),
            Mode::Paint => hex(0x2bb673),
            Mode::Pose => hex(0x40c4d8),
        };
        draw_circle(mr.x + bh * 0.5, mr.center().y, bh * 0.34, with_alpha(dot, 0.3));
        icon(mode_icon, vec2(mr.x + bh * 0.5, mr.center().y), bh * 0.42, dot);
        if mw >= full {
            self.fonts.draw(label, mr.x + bh, mr.center().y, fs, Theme::text());
        }
        chevron(vec2(mr.x + mr.w - 10.0 * s, mr.center().y), s, Theme::text_dim());
        if self.click(mr) {
            self.open_menu(MenuId::Mode, vec2(mr.x, r.y + r.h));
        }
        x += mw + 6.0 * s;
        // Edit Mode: vertex / edge / face.
        if self.in_edit() && !self.in_rig() {
            let sel = self.edit.as_ref().map(|e| e.mode);
            for (ic, m) in [(Icon::SelVert, SelMode::Vert), (Icon::SelEdge, SelMode::Edge), (Icon::SelFace, SelMode::Face)] {
                if x + bw > rx - 4.0 * s {
                    break;
                }
                if self.pbtn(Rect::new(x, y, bw, bh), ic, sel == Some(m)) {
                    self.act(Action::SelMode(m));
                }
                x += bw;
            }
            x += 6.0 * s;
        }
        // Workspace (Layout / Modeling / Shading / Animation) when there's room.
        let wl = self.ws.label();
        let ww = self.fonts.width(wl, fs) + 30.0 * s;
        if x + ww < rx - 6.0 * s {
            let wr = Rect::new(x, y, ww, bh);
            let open = matches!(self.menu, Some((MenuId::Workspace, _)));
            if open || self.hover(wr) {
                round_rect(wr, 7.0 * s, if open { Theme::accent() } else { Theme::widget_hover() });
            }
            self.fonts.draw(wl, wr.x + 8.0 * s, wr.center().y, fs, Theme::text_dim());
            chevron(vec2(wr.x + wr.w - 10.0 * s, wr.center().y), s, Theme::text_dim());
            if self.click(wr) {
                self.open_menu(MenuId::Workspace, vec2(wr.x, r.y + r.h));
            }
        }
    }

    /// The rail of big buttons on the right.
    pub fn draw_rail(&mut self) {
        let s = self.s();
        let r = self.lay.rail;
        if r.w <= 0.0 {
            return;
        }
        draw_rectangle(r.x, r.y, r.w, r.h, Theme::gap());
        let fs = self.fs() * 0.82;
        let playing = self.phys.is_some() || self.game.is_some();
        let (_, ai_on) = self.hosted.status();
        let ai_live = ai_on && self.hosted.running();
        let items: [(Icon, &str, u8); 6] = [
            (if playing { Icon::Stop } else { Icon::Play }, if playing { "Stop" } else { "Play" }, 5),
            (Icon::List, "Outliner", 0),
            (Icon::Sliders, "Properties", 1),
            (Icon::Plus, "Add", 2),
            (Icon::Tools, "Tools", 3),
            (Icon::Sparkle, "AI", 4),
        ];
        let ih = ((r.h - 16.0 * s) / items.len() as f32).min(58.0 * s);
        let mut y = r.y + (r.h - ih * items.len() as f32) / 2.0;
        for (ic, label, id) in items {
            let br = Rect::new(r.x + 3.0 * s, y, r.w - 6.0 * s, ih - 4.0 * s);
            let active = match id {
                0 => self.phone_panel == Some(PanelId::Outliner),
                1 => self.phone_panel == Some(PanelId::Props),
                2 => matches!(self.menu, Some((MenuId::Add, _))),
                3 => matches!(self.menu, Some((MenuId::Object | MenuId::Mesh | MenuId::Sculpt | MenuId::Paint | MenuId::Pose | MenuId::Armature, _))),
                4 => ai_live,
                _ => playing,
            };
            let hov = self.hover(br);
            if id == 5 {
                // Play: a round green (red while playing) button.
                let c = vec2(br.center().x, br.y + br.h * 0.4);
                let rad = br.h * 0.3;
                draw_circle(c.x, c.y, rad, if playing { hex(0xc0392b) } else if hov { hex(0x3cb868) } else { hex(0x2f9e55) });
                icon(ic, c, rad * 1.1, WHITE);
            } else {
                // Rounded tile; the open one gets an accent strip on its left.
                let tile = Rect::new(br.center().x - br.h * 0.32, br.y + br.h * 0.08, br.h * 0.64, br.h * 0.64);
                round_rect(tile, 9.0 * s, if active { with_alpha(Theme::accent(), 0.9) } else if hov { Theme::widget_hover() } else { Theme::widget() });
                if active {
                    round_rect(Rect::new(r.x + 1.0 * s, tile.y + tile.h * 0.2, 3.0 * s, tile.h * 0.6), 1.5 * s, Theme::text());
                }
                let col = if id == 4 && !active { hex(0xb39dff) } else { Theme::text() };
                icon(ic, tile.center(), tile.h * 0.55, col);
            }
            self.fonts.draw_centered(label, br.center().x, br.y + br.h * 0.86, fs, if active { Theme::text() } else { Theme::text_dim() });
            if self.click(br) {
                let anchor = vec2(r.x, y);
                match id {
                    0 | 1 => {
                        let p = if id == 0 { PanelId::Outliner } else { PanelId::Props };
                        self.phone_panel = if self.phone_panel == Some(p) { None } else { Some(p) };
                    }
                    2 => self.open_menu(MenuId::Add, anchor),
                    3 => {
                        let m = match self.mode() {
                            Mode::Edit if self.in_rig() => MenuId::Armature,
                            Mode::Edit => MenuId::Mesh,
                            Mode::Sculpt => MenuId::Sculpt,
                            Mode::Paint => MenuId::Paint,
                            Mode::Pose => MenuId::Pose,
                            Mode::Object => MenuId::Object,
                        };
                        self.open_menu(m, anchor);
                    }
                    4 => self.act(Action::Ai),
                    _ => {
                        if self.phys.is_some() {
                            self.act(Action::PhysPlay);
                        } else {
                            self.act(Action::GamePlay);
                        }
                    }
                }
            }
            y += ih;
        }
    }

    /// The Outliner or Properties, floating over the right of the 3D view.
    pub fn draw_phone_panel(&mut self) {
        let Some(which) = self.phone_panel else { return };
        let s = self.s();
        let r = self.lay.props;
        self.overlay(r);
        round_rect(Rect::new(r.x + 2.0 * s, r.y + 3.0 * s, r.w, r.h), 10.0 * s, Color::new(0.0, 0.0, 0.0, 0.35));
        round_rect(r, 10.0 * s, with_alpha(Theme::region(), 0.97));
        // Header: title and close.
        let hh = 32.0 * s;
        let title = match which {
            PanelId::Outliner => "Outliner".to_string(),
            _ => self.scene.active_obj().map(|o| o.name.clone()).unwrap_or_else(|| "Properties".into()),
        };
        self.fonts.draw_fit(&title, r.x + 12.0 * s, r.y + hh / 2.0, self.fs() * 1.05, r.w - hh - 24.0 * s, Theme::text());
        let xr = Rect::new(r.x + r.w - hh, r.y, hh, hh);
        let hov = self.hover(xr);
        let c = xr.center();
        let k = 5.0 * s;
        let col = if hov { Theme::text() } else { Theme::text_dim() };
        draw_line(c.x - k, c.y - k, c.x + k, c.y + k, 1.8 * s, col);
        draw_line(c.x - k, c.y + k, c.x + k, c.y - k, 1.8 * s, col);
        if self.click(xr) {
            self.phone_panel = None;
            return;
        }
        let body = Rect::new(r.x + 2.0 * s, r.y + hh, r.w - 4.0 * s, r.h - hh - 4.0 * s);
        if which == PanelId::Outliner {
            self.draw_outliner(body, false);
        } else {
            self.draw_properties(body, false);
        }
    }
}

fn chevron(c: Vec2, s: f32, col: Color) {
    draw_triangle(vec2(c.x - 3.5 * s, c.y - 2.0 * s), vec2(c.x + 3.5 * s, c.y - 2.0 * s), vec2(c.x, c.y + 2.5 * s), col);
}
