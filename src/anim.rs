//! Animation editors: Dope Sheet (keyframes over time) and Graph Editor (F-curves).

use crate::app::*;
use crate::gfx::*;
use crate::scene::*;
use macroquad::prelude::*;
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AnimView {
    Timeline,
    DopeSheet,
    Graph,
}

impl AnimView {
    pub fn label(self) -> &'static str {
        match self {
            AnimView::Timeline => "Timeline",
            AnimView::DopeSheet => "Dope Sheet",
            AnimView::Graph => "Graph Editor",
        }
    }
    pub fn icon(self) -> Icon {
        match self {
            AnimView::Timeline => Icon::Play,
            AnimView::DopeSheet => Icon::Key,
            AnimView::Graph => Icon::Graph,
        }
    }
}

pub const CHANNELS: [&str; 9] = ["X Location", "Y Location", "Z Location", "X Rotation", "Y Rotation", "Z Rotation", "X Scale", "Y Scale", "Z Scale"];

pub fn channel_color(c: usize) -> Color {
    match c % 3 {
        0 => Theme::x(),
        1 => Theme::y(),
        _ => Theme::z(),
    }
}

/// Keyframe drags in the Dope Sheet / Graph Editor.
pub enum KeyDrag {
    /// Moves every selected key in time.
    Move { start_x: f32, ppf: f32, orig: Vec<(u64, Vec<Key>)>, sel: Vec<(u64, i32)>, last_df: i32 },
    /// Moves one key in a Graph Editor channel (time and value).
    Graph { uid: u64, chan: usize, frame0: i32, val0: f32, start: Vec2, ppf: f32, ppv: f32, orig: Vec<Key> },
}

/// Frame ↔ x mapping for an editor body.
#[derive(Clone, Copy)]
struct FrameMap {
    a: f32,
    b: f32,
    x0: f32,
    w: f32,
}

impl FrameMap {
    fn x(&self, f: f32) -> f32 {
        self.x0 + (f - self.a) / (self.b - self.a) * self.w
    }
    fn f(&self, x: f32) -> f32 {
        self.a + (x - self.x0) / self.w * (self.b - self.a)
    }
    fn ppf(&self) -> f32 {
        self.w / (self.b - self.a)
    }
}

impl App {
    fn frame_map(&self, area: Rect) -> FrameMap {
        let pad = 10.0 * self.s();
        FrameMap { a: (self.frame_start - 3) as f32, b: (self.frame_end + 3) as f32, x0: area.x + pad, w: (area.w - 2.0 * pad).max(10.0) }
    }

    fn obj_by_uid(&self, uid: u64) -> Option<usize> {
        self.scene.objects.iter().position(|o| o.uid == uid)
    }

    /// Ruler with frame numbers + playhead; pressing it scrubs.
    fn draw_ruler_and_scrub(&mut self, body: Rect, area: Rect, fm: FrameMap, ruler_h: f32) {
        let s = self.s();
        let fs = self.fs();
        draw_rectangle(area.x, body.y, area.w, ruler_h, Theme::row_hover());
        let step = [1, 2, 5, 10, 20, 25, 50, 100, 250, 500, 1000].iter().copied().find(|st| *st as f32 * fm.ppf() >= 38.0 * s).unwrap_or(1000);
        let mut f = ((fm.a / step as f32).ceil() as i32) * step;
        while (f as f32) <= fm.b {
            let xx = fm.x(f as f32);
            draw_line(xx, body.y + ruler_h, xx, body.y + body.h, 1.0, with_alpha(Theme::text(), 0.06));
            self.fonts.draw_centered(&f.to_string(), xx, body.y + ruler_h / 2.0, fs * 0.85, Theme::text_dim());
            f += step;
        }
        let ruler = Rect::new(area.x, body.y, area.w, ruler_h);
        if self.press_in(ruler) && matches!(self.drag, Drag::None) {
            self.drag = Drag::Scrub;
            self.playing = false;
        }
    }

    fn draw_playhead(&mut self, body: Rect, fm: FrameMap, ruler_h: f32) {
        let s = self.s();
        let fs = self.fs();
        let px = fm.x(self.frame as f32);
        draw_line(px, body.y, px, body.y + body.h, 2.0 * s, Theme::playhead());
        let label = self.frame.to_string();
        let lw = self.fonts.width(&label, fs * 0.9) + 12.0 * s;
        round_rect(Rect::new(px - lw / 2.0, body.y + 1.0 * s, lw, ruler_h - 2.0 * s), 4.0 * s, Theme::playhead());
        self.fonts.draw_centered(&label, px, body.y + ruler_h / 2.0, fs * 0.9, WHITE);
        if matches!(self.drag, Drag::Scrub) {
            let f = fm.f(self.ptr.pos.x).round() as i32;
            self.set_frame(f.max(fm.a as i32).min(fm.b as i32));
        }
    }

    fn shift(&self) -> bool {
        is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift)
    }

    // ------------------------------------------------------------------ Dope Sheet

    pub fn draw_dopesheet(&mut self, body: Rect) {
        let s = self.s();
        let fs = self.fs();
        draw_rectangle(body.x, body.y, body.w, body.h, Theme::row());
        let cw = (130.0 * s).min(body.w * 0.32);
        let area = Rect::new(body.x + cw, body.y, body.w - cw, body.h);
        let fm = self.frame_map(area);
        let ruler_h = 18.0 * s;
        clip(Some(body));
        // Out-of-range shading
        draw_rectangle(area.x, body.y, fm.x(self.frame_start as f32) - area.x, body.h, Color::new(0.0, 0.0, 0.0, 0.18));
        let ex = fm.x(self.frame_end as f32);
        draw_rectangle(ex, body.y, area.x + area.w - ex, body.h, Color::new(0.0, 0.0, 0.0, 0.18));
        self.draw_ruler_and_scrub(body, area, fm, ruler_h);
        // Channel column
        draw_rectangle(body.x, body.y, cw, body.h, Theme::region());
        let row_h = if self.ptr.touch || self.mobile { 24.0 } else { 20.0 } * s;
        let mut ry = body.y + ruler_h + 2.0 * s;
        let rows: Vec<(u64, String, bool, Vec<i32>, crate::scene::Kind)> = self.scene.objects.iter().filter(|o| !o.keys.is_empty()).map(|o| (o.uid, o.name.clone(), o.selected, o.keys.iter().map(|k| k.frame).collect(), o.kind)).collect();
        let mut summary: Vec<i32> = rows.iter().flat_map(|r| r.3.iter().copied()).collect();
        summary.sort();
        summary.dedup();
        let mut pressed_key: Option<Vec<(u64, i32)>> = None;
        let hit_r = if self.ptr.touch || self.mobile { 12.0 } else { 7.0 } * s;
        let press = self.ptr.pressed && self.input_layer(self.ptr.pos) == 0 && hit(area, self.ptr.pos) && self.ptr.pos.y > body.y + ruler_h;
        // Summary row
        draw_rectangle(body.x, ry, body.w, row_h, with_alpha(Theme::text(), 0.04));
        self.fonts.draw("Summary", body.x + 8.0 * s, ry + row_h / 2.0, fs * 0.9, Theme::text());
        for &kf in &summary {
            let c = vec2(fm.x(kf as f32), ry + row_h / 2.0);
            let all: Vec<(u64, i32)> = rows.iter().filter(|r| r.3.contains(&kf)).map(|r| (r.0, kf)).collect();
            let sel = all.iter().all(|k| self.sel_keys.contains(k));
            diamond(c, 6.0 * s, BLACK);
            diamond(c, 5.0 * s, if sel { Theme::key() } else { hex(0xdddddd) });
            if press && (self.ptr.pos - c).length() < hit_r {
                pressed_key = Some(all);
            }
        }
        ry += row_h + 1.0 * s;
        for (uid, name, osel, keys, kind) in &rows {
            if ry > body.y + body.h {
                break;
            }
            let rr = Rect::new(body.x, ry, body.w, row_h);
            if *osel {
                draw_rectangle(rr.x, rr.y, rr.w, rr.h, with_alpha(Theme::accent(), 0.12));
            }
            let (ic, icol) = crate::panels::kind_icon(*kind);
            icon(ic, vec2(body.x + 12.0 * s, ry + row_h / 2.0), 11.0 * s, icol);
            self.fonts.draw_fit(name, body.x + 24.0 * s, ry + row_h / 2.0, fs * 0.9, cw - 28.0 * s, if *osel { Theme::text() } else { Theme::text_dim() });
            for &kf in keys {
                let c = vec2(fm.x(kf as f32), ry + row_h / 2.0);
                let sel = self.sel_keys.contains(&(*uid, kf));
                diamond(c, 6.0 * s, BLACK);
                diamond(c, 5.0 * s, if sel { Theme::key() } else { hex(0xdddddd) });
                if press && (self.ptr.pos - c).length() < hit_r {
                    pressed_key = Some(vec![(*uid, kf)]);
                }
            }
            // Clicking a channel name selects the object.
            let name_r = Rect::new(body.x, ry, cw, row_h);
            if self.click(name_r) {
                if let Some(i) = self.obj_by_uid(*uid) {
                    if !self.shift() {
                        self.scene.deselect_all();
                    }
                    self.scene.objects[i].selected = true;
                    self.scene.active = Some(i);
                }
            }
            ry += row_h + 1.0 * s;
        }
        if rows.is_empty() {
            self.fonts.draw_fit("No keyframes yet - set a pose and press I (or the key button)", area.x + 10.0 * s, body.y + ruler_h + row_h * 1.6, fs * 0.9, area.w - 20.0 * s, Theme::text_dim());
        }
        // Interaction
        if press && matches!(self.drag, Drag::None) {
            match pressed_key {
                Some(keys) => {
                    let all_sel = keys.iter().all(|k| self.sel_keys.contains(k));
                    if self.shift() {
                        for k in keys {
                            if all_sel {
                                self.sel_keys.remove(&k);
                            } else {
                                self.sel_keys.insert(k);
                            }
                        }
                    } else if !all_sel {
                        self.sel_keys = keys.into_iter().collect();
                    }
                    if !self.sel_keys.is_empty() {
                        let orig: Vec<(u64, Vec<Key>)> = self.scene.objects.iter().filter(|o| !o.keys.is_empty()).map(|o| (o.uid, o.keys.clone())).collect();
                        let sel: Vec<(u64, i32)> = self.sel_keys.iter().copied().collect();
                        self.key_drag_undo = false;
                        self.drag = Drag::Keys(Box::new(KeyDrag::Move { start_x: self.ptr.pos.x, ppf: fm.ppf(), orig, sel, last_df: 0 }));
                    }
                }
                None => {
                    if !self.shift() {
                        self.sel_keys.clear();
                    }
                }
            }
        }
        self.draw_playhead(body, fm, ruler_h);
        clip(None);
    }

    /// Called every frame while a key drag is active.
    pub fn update_key_drag(&mut self) {
        let Drag::Keys(kd) = &mut self.drag else { return };
        match kd.as_mut() {
            KeyDrag::Move { start_x, ppf, orig, sel, last_df } => {
                let df = ((self.ptr.pos.x - *start_x) / *ppf).round() as i32;
                if df == *last_df {
                    return;
                }
                *last_df = df;
                if !self.key_drag_undo {
                    // First real movement: one undo step for the whole drag.
                    self.undo.push(self.scene.clone());
                    self.redo.clear();
                    self.key_drag_undo = true;
                }
                let (orig, sel) = (orig.clone(), sel.clone());
                for (uid, keys) in orig {
                    let Some(i) = self.scene.objects.iter().position(|o| o.uid == uid) else { continue };
                    let mut map: std::collections::BTreeMap<i32, Key> = std::collections::BTreeMap::new();
                    for k in keys.iter().filter(|k| !sel.contains(&(uid, k.frame))) {
                        map.insert(k.frame, k.clone());
                    }
                    for k in keys.iter().filter(|k| sel.contains(&(uid, k.frame))) {
                        let mut k2 = k.clone();
                        k2.frame += df;
                        map.insert(k2.frame, k2);
                    }
                    self.scene.objects[i].keys = map.into_values().collect();
                }
                self.sel_keys = sel.iter().map(|(u, f)| (*u, f + df)).collect();
                self.evaluate_all();
            }
            KeyDrag::Graph { uid, chan, frame0, val0, start, ppf, ppv, orig } => {
                let d = self.ptr.pos - *start;
                if d.length() < 2.0 && !self.ptr.moved {
                    return;
                }
                let (uid, chan, frame0, val0, ppf, ppv, orig) = (*uid, *chan, *frame0, *val0, *ppf, *ppv, orig.clone());
                if !self.key_drag_undo {
                    self.undo.push(self.scene.clone());
                    self.redo.clear();
                    self.key_drag_undo = true;
                }
                let Some(i) = self.obj_by_uid(uid) else { return };
                let mut keys = orig;
                let Some(ki) = keys.iter().position(|k| k.frame == frame0) else { return };
                let nf = frame0 + (d.x / ppf).round() as i32;
                let snap = is_key_down(KeyCode::LeftControl);
                let mut nv = val0 - d.y / ppv;
                if snap {
                    nv = (nv * 10.0).round() / 10.0;
                }
                keys[ki].set_channel(chan, nv);
                if !keys.iter().enumerate().any(|(j, k)| j != ki && k.frame == nf) {
                    keys[ki].frame = nf;
                }
                let new_frame = keys[ki].frame;
                keys.sort_by_key(|k| k.frame);
                self.scene.objects[i].keys = keys;
                self.sel_keys = HashSet::from([(uid, new_frame)]);
                self.evaluate_all();
            }
        }
    }

    // ------------------------------------------------------------------ Graph Editor

    pub fn draw_graph(&mut self, body: Rect) {
        let s = self.s();
        let fs = self.fs();
        draw_rectangle(body.x, body.y, body.w, body.h, Theme::row());
        let cw = (130.0 * s).min(body.w * 0.32);
        let area = Rect::new(body.x + cw, body.y, body.w - cw, body.h);
        let fm = self.frame_map(area);
        let ruler_h = 18.0 * s;
        clip(Some(body));
        self.draw_ruler_and_scrub(body, area, fm, ruler_h);
        draw_rectangle(body.x, body.y, cw, body.h, Theme::region());
        // Which object: the active one if animated, else the first selected/animated one.
        let oi = self
            .scene
            .active
            .filter(|&i| self.scene.objects.get(i).map_or(false, |o| !o.keys.is_empty()))
            .or_else(|| self.scene.objects.iter().position(|o| o.selected && !o.keys.is_empty()))
            .or_else(|| self.scene.objects.iter().position(|o| !o.keys.is_empty()));
        let Some(oi) = oi else {
            self.fonts.draw_fit("No animated object - insert keyframes first (I)", area.x + 10.0 * s, body.y + ruler_h + 24.0 * s, fs * 0.9, area.w - 20.0 * s, Theme::text_dim());
            self.draw_playhead(body, fm, ruler_h);
            clip(None);
            return;
        };
        let (uid, name) = (self.scene.objects[oi].uid, self.scene.objects[oi].name.clone());
        // Channel list
        let row_h = if self.ptr.touch || self.mobile { 22.0 } else { 18.0 } * s;
        let mut ry = body.y + ruler_h + 2.0 * s;
        self.fonts.draw_fit(&name, body.x + 8.0 * s, ry + row_h / 2.0, fs * 0.9, cw - 12.0 * s, Theme::text());
        ry += row_h;
        // Only list channels that actually change, plus any the user switched on.
        let keys = self.scene.objects[oi].keys.clone();
        let varies = |c: usize| keys.iter().any(|k| (k.channel(c) - keys[0].channel(c)).abs() > 1e-5);
        for c in 0..9 {
            if !varies(c) && self.graph_mask & (1 << c) == 0 {
                continue;
            }
            if ry + row_h > body.y + body.h {
                break;
            }
            let on = self.graph_mask & (1 << c) != 0;
            let rr = Rect::new(body.x + 4.0 * s, ry, cw - 8.0 * s, row_h);
            let sw = Rect::new(rr.x + 4.0 * s, rr.y + row_h * 0.25, row_h * 0.5, row_h * 0.5);
            draw_rectangle(sw.x, sw.y, sw.w, sw.h, if on { channel_color(c) } else { with_alpha(channel_color(c), 0.25) });
            self.fonts.draw_fit(CHANNELS[c], sw.x + sw.w + 6.0 * s, ry + row_h / 2.0, fs * 0.85, rr.w - sw.w - 14.0 * s, if on { Theme::text() } else { Theme::text_dim() });
            if self.click(rr) {
                self.graph_mask ^= 1 << c;
            }
            ry += row_h;
        }
        let visible: Vec<usize> = (0..9).filter(|c| self.graph_mask & (1 << c) != 0 && (varies(*c) || keys.len() == 1 || self.graph_mask & (1 << c) != 0)).collect();
        let plot = Rect::new(area.x, body.y + ruler_h + 6.0 * s, area.w, body.h - ruler_h - 12.0 * s);
        // Value range (frozen while dragging so the view doesn't jump).
        let (vmin, vmax) = match (&self.drag, self.graph_range) {
            (Drag::Keys(_), Some(r)) => r,
            _ => {
                let mut lo = f32::MAX;
                let mut hi = f32::MIN;
                let o = &self.scene.objects[oi];
                for &c in &visible {
                    let mut f = fm.a;
                    while f <= fm.b {
                        if let Some((p, r, sc)) = o.sample(f) {
                            let k = Key { frame: 0, pos: p, rot: r, scale: sc, interp: Interp::Linear, pose: Vec::new() };
                            let v = k.channel(c);
                            lo = lo.min(v);
                            hi = hi.max(v);
                        }
                        f += ((fm.b - fm.a) / 120.0).max(0.5);
                    }
                }
                if lo > hi {
                    (-1.0, 1.0)
                } else {
                    let pad = ((hi - lo) * 0.15).max(0.5);
                    (lo - pad, hi + pad)
                }
            }
        };
        self.graph_range = Some((vmin, vmax));
        let vy = |v: f32| plot.y + plot.h - (v - vmin) / (vmax - vmin) * plot.h;
        let ppv = plot.h / (vmax - vmin);
        // Horizontal value grid
        let raw = (vmax - vmin) / 5.0;
        let mag = 10f32.powf(raw.log10().floor());
        let step = [1.0, 2.0, 5.0, 10.0].iter().map(|m| m * mag).find(|st| *st >= raw).unwrap_or(raw);
        let mut v = (vmin / step).ceil() * step;
        while v <= vmax {
            let yy = vy(v);
            draw_line(area.x, yy, area.x + area.w, yy, 1.0, with_alpha(Theme::text(), if v.abs() < step * 0.01 { 0.18 } else { 0.06 }));
            self.fonts.draw(&format!("{}", (v * 100.0).round() / 100.0), area.x + 4.0 * s, yy - 7.0 * s, fs * 0.75, Theme::text_dim());
            v += step;
        }
        // Curves
        let o = self.scene.objects[oi].clone();
        for &c in &visible {
            let col = channel_color(c);
            let mut prev: Option<Vec2> = None;
            let mut x = area.x;
            while x <= area.x + area.w {
                if let Some((p, r, sc)) = o.sample(fm.f(x)) {
                    let k = Key { frame: 0, pos: p, rot: r, scale: sc, interp: Interp::Linear, pose: Vec::new() };
                    let pt = vec2(x, vy(k.channel(c)));
                    if let Some(pp) = prev {
                        draw_line(pp.x, pp.y, pt.x, pt.y, 1.6 * s, col);
                    }
                    prev = Some(pt);
                }
                x += 3.0 * s;
            }
        }
        // Keyframe points
        let hit_r = if self.ptr.touch || self.mobile { 12.0 } else { 7.0 } * s;
        let press = self.ptr.pressed && self.input_layer(self.ptr.pos) == 0 && hit(plot, self.ptr.pos);
        let mut grabbed: Option<(usize, i32, f32)> = None;
        for &c in &visible {
            for k in &keys {
                let pt = vec2(fm.x(k.frame as f32), vy(k.channel(c)));
                let sel = self.sel_keys.contains(&(uid, k.frame));
                draw_circle(pt.x, pt.y, 4.5 * s, BLACK);
                draw_circle(pt.x, pt.y, 3.5 * s, if sel { WHITE } else { channel_color(c) });
                if press && (self.ptr.pos - pt).length() < hit_r {
                    grabbed = Some((c, k.frame, k.channel(c)));
                }
            }
        }
        if press && matches!(self.drag, Drag::None) {
            match grabbed {
                Some((c, f, v)) => {
                    if self.shift() {
                        self.sel_keys.insert((uid, f));
                    } else {
                        self.sel_keys = HashSet::from([(uid, f)]);
                    }
                    self.key_drag_undo = false;
                    self.drag = Drag::Keys(Box::new(KeyDrag::Graph { uid, chan: c, frame0: f, val0: v, start: self.ptr.pos, ppf: fm.ppf(), ppv, orig: keys.clone() }));
                }
                None => {
                    if !self.shift() {
                        self.sel_keys.clear();
                    }
                }
            }
        }
        // Selected key: show its interpolation
        if let Some(k) = keys.iter().find(|k| self.sel_keys.contains(&(uid, k.frame))) {
            let t = format!("Frame {}  ·  {}", k.frame, k.interp.label());
            self.fonts.draw_right(&t, area.x + area.w - 8.0 * s, body.y + ruler_h + 12.0 * s, fs * 0.85, Theme::text_dim());
        }
        self.draw_playhead(body, fm, ruler_h);
        clip(None);
    }

    // ------------------------------------------------------------------ key operations

    pub fn selected_key_count(&self) -> usize {
        self.sel_keys.iter().filter(|(u, f)| self.scene.objects.iter().any(|o| o.uid == *u && o.keys.iter().any(|k| k.frame == *f))).count()
    }

    pub fn delete_selected_keys(&mut self) -> usize {
        let n = self.selected_key_count();
        if n == 0 {
            return 0;
        }
        self.push_undo();
        let sel = self.sel_keys.clone();
        for o in &mut self.scene.objects {
            let uid = o.uid;
            o.keys.retain(|k| !sel.contains(&(uid, k.frame)));
        }
        self.sel_keys.clear();
        self.evaluate_all();
        n
    }

    pub fn set_selected_interp(&mut self, ip: Interp) -> usize {
        let n = self.selected_key_count();
        if n == 0 {
            return 0;
        }
        self.push_undo();
        let sel = self.sel_keys.clone();
        for o in &mut self.scene.objects {
            let uid = o.uid;
            for k in &mut o.keys {
                if sel.contains(&(uid, k.frame)) {
                    k.interp = ip;
                }
            }
        }
        self.evaluate_all();
        n
    }

    pub fn select_all_keys(&mut self) {
        let all: HashSet<(u64, i32)> = self.scene.objects.iter().flat_map(|o| o.keys.iter().map(move |k| (o.uid, k.frame))).collect();
        if self.sel_keys.len() >= all.len() && !all.is_empty() {
            self.sel_keys.clear();
        } else {
            self.sel_keys = all;
        }
    }
}
