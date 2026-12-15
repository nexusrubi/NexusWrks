//! Properties → Physics tab: body settings, start motion, effects and world settings.

use crate::app::{Action, App};
use crate::gfx::*;
use crate::physics::{BodyType, Collision, ImpactFx, Sound, TrailFx};
use macroquad::prelude::*;

impl App {
    /// A wrapping row of choice chips; returns the index tapped.
    pub(crate) fn chips(&mut self, x: f32, y: &mut f32, w: f32, labels: &[&str], cur: usize) -> Option<usize> {
        let s = self.s();
        let rh = self.row_h();
        let cols = if w > 330.0 * s { 4 } else { 3 };
        let gap = 4.0 * s;
        let cw = (w - gap * (cols - 1) as f32) / cols as f32;
        let mut out = None;
        for (i, l) in labels.iter().enumerate() {
            let r = Rect::new(x + (i % cols) as f32 * (cw + gap), *y + (i / cols) as f32 * (rh + gap), cw, rh);
            if self.button(r, l, i == cur) {
                out = Some(i);
            }
        }
        *y += ((labels.len() + cols - 1) / cols) as f32 * (rh + gap) + 4.0 * s;
        out
    }

    pub(crate) fn caption(&mut self, x: f32, y: &mut f32, text: &str) {
        self.caption_icon(x, y, text, None);
    }

    pub(crate) fn caption_icon(&mut self, x: f32, y: &mut f32, text: &str, ic: Option<(Icon, Color)>) {
        let s = self.s();
        let mut tx = x + 2.0 * s;
        if let Some((ic, col)) = ic {
            icon(ic, vec2(x + 8.0 * s, *y + 8.0 * s), 13.0 * s, col);
            tx += 18.0 * s;
        }
        self.fonts.draw(text, tx, *y + 8.0 * s, self.fs() * 0.9, Theme::text_dim());
        *y += 18.0 * s;
    }

    /// A labelled number field; returns the new value when changed.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn num_row(&mut self, x: f32, y: &mut f32, w: f32, id: &str, label: &str, v: f32, step: f32, min: f32, max: f32, suffix: &str) -> Option<f32> {
        let s = self.s();
        let rh = self.row_h();
        let lw = self.label_w(w);
        self.fonts.draw_right(label, x + lw - 8.0 * s, *y + rh / 2.0, self.fs(), Theme::text_dim());
        let r = Rect::new(x + lw, *y, w - lw, rh);
        let res = self.field(id, r, "", v, step * 0.1, step, 2, suffix, min, max, None);
        *y += rh + 2.0 * s;
        res
    }

    pub(crate) fn vec_rows(&mut self, x: f32, y: &mut f32, w: f32, id: &str, label: &str, v: Vec3, step: f32, suffix: &str) -> Option<Vec3> {
        let s = self.s();
        let rh = self.row_h();
        let lw = self.label_w(w);
        let mut out = None;
        for k in 0..3 {
            if k == 0 {
                self.fonts.draw_right(label, x + lw - 8.0 * s, *y + rh / 2.0, self.fs(), Theme::text_dim());
            }
            let r = Rect::new(x + lw, *y, w - lw, rh);
            if let Some(nv) = self.field(&format!("{id}.{k}"), r, ["X", "Y", "Z"][k], v[k], step * 0.1, step, 2, suffix, -1e4, 1e4, None) {
                let mut nvv = out.unwrap_or(v);
                nvv[k] = nv;
                out = Some(nvv);
            }
            *y += rh + 2.0 * s;
        }
        out
    }

    pub fn props_physics(&mut self, x: f32, y: &mut f32, w: f32) {
        let s = self.s();
        let rh = self.row_h();
        let hh = rh;
        // Play / stop
        let playing = self.phys.is_some();
        let pr = Rect::new(x, *y, w, rh + 6.0 * s);
        round_rect(pr, 6.0 * s, if playing { hex(0xb03a3a) } else { hex(0x2f8f4e) });
        if self.hover(pr) {
            round_rect_outline(pr, 6.0 * s, 1.5, Theme::text());
        }
        icon(if playing { Icon::Stop } else { Icon::Play }, vec2(pr.x + 18.0 * s, pr.center().y), 14.0 * s, WHITE);
        let label = match (playing, self.mobile) {
            (true, true) => "Stop Playtest",
            (false, true) => "Play Physics Test",
            (true, false) => "Stop Playtest  (F5)",
            (false, false) => "Play Physics Test  (F5)",
        };
        self.fonts.draw(label, pr.x + 34.0 * s, pr.center().y, self.fs(), WHITE);
        if self.click(pr) {
            self.act(Action::PhysPlay);
        }
        *y += pr.h + 8.0 * s;

        let ai = self.scene.active.filter(|&i| i < self.scene.objects.len());
        match ai {
            None => {
                self.fonts.draw("Select an object to give it physics", x + 4.0 * s, *y + rh / 2.0, self.fs(), Theme::text_dim());
                *y += rh + 6.0 * s;
            }
            Some(ai) if !self.scene.objects[ai].kind.is_mesh() => {
                self.fonts.draw("Physics works on mesh objects", x + 4.0 * s, *y + rh / 2.0, self.fs(), Theme::text_dim());
                *y += rh + 6.0 * s;
            }
            Some(ai) if self.scene.objects[ai].physics.is_none() => {
                self.fonts.draw_fit("No physics: a solid, anchored object.", x + 4.0 * s, *y + rh / 2.0, self.fs(), w, Theme::text_dim());
                *y += rh;
                if self.button(Rect::new(x, *y, w, rh), "Enable Physics (unanchored)", false) {
                    self.scene.objects[ai].selected = true;
                    self.act(Action::PhysEnable);
                }
                *y += rh + 10.0 * s;
            }
            Some(ai) => self.props_physics_body(ai, x, y, w),
        }

        if self.panel_header(Rect::new(x, *y, w, hh), "Physics World") {
            *y += hh + 6.0 * s;
            let mut pw = self.phys_world;
            if let Some(v) = self.num_row(x, y, w, "pw.g", "Gravity", pw.gravity, 0.5, 0.0, 100.0, "m/s²") {
                pw.gravity = v;
            }
            if let Some(v) = self.num_row(x, y, w, "pw.speed", "Speed", pw.speed, 0.1, 0.05, 4.0, "×") {
                pw.speed = v;
            }
            let lw = self.label_w(w);
            if self.checkbox(Rect::new(x + lw, *y, w - lw, rh), "Floor at Z = 0", pw.floor) {
                pw.floor = !pw.floor;
            }
            *y += rh + 2.0 * s;
            if self.checkbox(Rect::new(x + lw, *y, w - lw, rh), "Visual effects", pw.vfx) {
                pw.vfx = !pw.vfx;
            }
            *y += rh + 2.0 * s;
            if self.checkbox(Rect::new(x + lw, *y, w - lw, rh), "Sound effects", pw.sound) {
                pw.sound = !pw.sound;
            }
            *y += rh + 2.0 * s;
            if let Some(v) = self.num_row(x, y, w, "pw.vol", "Volume", pw.volume, 0.1, 0.0, 1.0, "") {
                pw.volume = v;
            }
            self.phys_world = pw;
            *y += 6.0 * s;
        } else {
            *y += hh + 4.0 * s;
        }
    }

    fn props_physics_body(&mut self, ai: usize, x: f32, y: &mut f32, w: f32) {
        let s = self.s();
        let rh = self.row_h();
        let hh = rh;
        let lw = self.label_w(w);
        let mut p = self.scene.objects[ai].physics.clone().unwrap_or_default();
        let before = p.clone();

        if self.panel_header(Rect::new(x, *y, w, hh), "Body") {
            *y += hh + 6.0 * s;
            if self.checkbox(Rect::new(x + lw, *y, w - lw, rh), "Anchored (never moves)", p.anchored) {
                p.anchored = !p.anchored;
            }
            *y += rh + 6.0 * s;
            if !p.anchored {
                self.caption(x, y, "Type");
                let labels: Vec<&str> = BodyType::ALL.iter().map(|b| b.label()).collect();
                let cur = BodyType::ALL.iter().position(|b| *b == p.body).unwrap_or(0);
                if let Some(i) = self.chips(x, y, w, &labels, cur) {
                    p.body = BodyType::ALL[i];
                }
            }
            self.caption(x, y, "Collision shape");
            let labels: Vec<&str> = Collision::ALL.iter().map(|b| b.label()).collect();
            let cur = Collision::ALL.iter().position(|b| *b == p.collision).unwrap_or(0);
            if let Some(i) = self.chips(x, y, w, &labels, cur) {
                p.collision = Collision::ALL[i];
            }
            if !p.anchored {
                if let Some(v) = self.num_row(x, y, w, "ph.mass", "Mass", p.mass, 0.5, 0.01, 10000.0, "kg") {
                    p.mass = v;
                }
            }
            if let Some(v) = self.num_row(x, y, w, "ph.bounce", "Bounciness", p.bounciness, 0.05, 0.0, 1.0, "") {
                p.bounciness = v;
            }
            if let Some(v) = self.num_row(x, y, w, "ph.fric", "Friction", p.friction, 0.05, 0.0, 1.5, "") {
                p.friction = v;
            }
            if !p.anchored {
                if p.body == BodyType::Squishy {
                    if let Some(v) = self.num_row(x, y, w, "ph.squish", "Squishiness", p.squishiness, 0.05, 0.0, 1.0, "") {
                        p.squishiness = v;
                    }
                }
                if let Some(v) = self.num_row(x, y, w, "ph.grav", "Gravity", p.gravity_scale, 0.1, -5.0, 5.0, "×") {
                    p.gravity_scale = v;
                }
            }
            *y += 6.0 * s;
        } else {
            *y += hh + 4.0 * s;
        }

        if !p.anchored {
            if self.panel_header(Rect::new(x, *y, w, hh), "Start Motion") {
                *y += hh + 6.0 * s;
                if let Some(v) = self.vec_rows(x, y, w, "ph.vel", "Velocity", p.velocity, 0.5, "m/s") {
                    p.velocity = v;
                }
                *y += 4.0 * s;
                if let Some(v) = self.vec_rows(x, y, w, "ph.spin", "Spin", p.spin, 15.0, "°/s") {
                    p.spin = v;
                }
                *y += 6.0 * s;
            } else {
                *y += hh + 4.0 * s;
            }
        }

        if self.panel_header(Rect::new(x, *y, w, hh), "Effects") {
            *y += hh + 6.0 * s;
            self.caption_icon(x, y, "Impact VFX", Some((Icon::Sparkle, hex(0xffd23f))));
            let labels: Vec<&str> = ImpactFx::ALL.iter().map(|b| b.label()).collect();
            let cur = ImpactFx::ALL.iter().position(|b| *b == p.impact_fx).unwrap_or(0);
            if let Some(i) = self.chips(x, y, w, &labels, cur) {
                p.impact_fx = ImpactFx::ALL[i];
            }
            if !p.anchored {
                self.caption_icon(x, y, "Trail VFX", Some((Icon::Sparkle, hex(0xff8c42))));
                let labels: Vec<&str> = TrailFx::ALL.iter().map(|b| b.label()).collect();
                let cur = TrailFx::ALL.iter().position(|b| *b == p.trail_fx).unwrap_or(0);
                if let Some(i) = self.chips(x, y, w, &labels, cur) {
                    p.trail_fx = TrailFx::ALL[i];
                }
            }
            self.caption_icon(x, y, "Impact sound (tap to hear it)", Some((Icon::Sound, hex(0x7fc8ff))));
            let labels: Vec<&str> = Sound::ALL.iter().map(|b| b.label()).collect();
            let cur = Sound::ALL.iter().position(|b| *b == p.sound).unwrap_or(0);
            if let Some(i) = self.chips(x, y, w, &labels, cur) {
                p.sound = Sound::ALL[i];
                self.play_sound(p.sound, 0.8);
            }
            if !p.anchored {
                if self.checkbox(Rect::new(x + 4.0 * s, *y, w, rh), "Explode on impact", p.explode) {
                    p.explode = !p.explode;
                    if p.explode && p.impact_fx == ImpactFx::None {
                        p.impact_fx = ImpactFx::Explosion;
                    }
                }
                *y += rh + 4.0 * s;
            }
            *y += 4.0 * s;
        } else {
            *y += hh + 4.0 * s;
        }

        if self.button(Rect::new(x, *y, w, rh), "Remove Physics", false) {
            self.push_undo();
            let o = &mut self.scene.objects[ai];
            o.physics = None;
            o.sim = None;
            *y += rh + 10.0 * s;
            return;
        }
        *y += rh + 10.0 * s;

        if p != before {
            self.scene.objects[ai].physics = Some(p);
        }
    }
}
