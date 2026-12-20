//! UI Creator window: a phone / tablet / PC screen to build Roblox UI on, with an Add
//! column, a layer list, a properties panel and a live Preview that plays every
//! animation, hover, click and button action. Also the `ui` AI command.

use crate::app::{hit, App, Modal};
use crate::files::TextPurpose;
use crate::gfx::*;
use crate::uicreator::*;
use macroquad::prelude::*;
use serde_json::{json, Value};
use std::collections::HashMap;

pub struct UiDrag {
    id: u32,
    resize: bool,
    start_ptr: Vec2,
    start_pos: [f32; 2],
    start_size: [f32; 2],
    parent_px: Vec2,
}

#[derive(Default)]
pub struct Editor {
    pub doc: Doc,
    pub loaded: bool,
    pub sel: Option<u32>,
    pub dev: usize,
    pub preview: bool,
    pub t0: f64,
    pub drag: Option<UiDrag>,
    pub undo: Vec<Vec<El>>,
    pub last_undo: f64,
    pub prop_scroll: f32,
    pub prop_h: f32,
    pub tpl_open: bool,
    pub shown: HashMap<u32, bool>,
    pub hover: HashMap<u32, f32>,
    pub clicks: HashMap<u32, f64>,
    pub appear: HashMap<u32, f64>,
}

/// The starter "Main Menu" older versions put in, never edited.
fn is_untouched_starter(d: &Doc) -> bool {
    let mut fresh = Doc::default();
    let _ = template(&mut fresh, "Main Menu");
    d.els.len() == fresh.els.len() && serde_json::to_value(&d.els).ok() == serde_json::to_value(&fresh.els).ok()
}

fn file() -> std::path::PathBuf {
    crate::files::docs_dir().join("ui_creator.json")
}

fn c(a: [f32; 4]) -> Color {
    Color::new(a[0], a[1], a[2], a[3])
}

fn hsv(h: f32, s: f32, v: f32) -> Color {
    let i = (h * 6.0).floor();
    let f = h * 6.0 - i;
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - f * s), v * (1.0 - (1.0 - f) * s));
    let (r, g, b) = match i as i32 % 6 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    Color::new(r, g, b, 1.0)
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    Color::new(a.r + (b.r - a.r) * t, a.g + (b.g - a.g) * t, a.b + (b.b - a.b) * t, a.a + (b.a - a.a) * t)
}

/// Outline points of a rounded rectangle, turned by `rot` degrees around its centre.
fn round_pts(r: Rect, rad: f32, rot: f32) -> Vec<Vec2> {
    let rad = rad.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    let mut pts = Vec::new();
    let corners = [(r.x + r.w - rad, r.y + r.h - rad, 0.0f32), (r.x + rad, r.y + r.h - rad, 90.0), (r.x + rad, r.y + rad, 180.0), (r.x + r.w - rad, r.y + rad, 270.0)];
    let seg = if rad < 1.0 { 1 } else { 7 };
    for (cx, cy, a0) in corners {
        for k in 0..=seg {
            let a = (a0 + 90.0 * k as f32 / seg as f32).to_radians();
            pts.push(vec2(cx + rad * a.cos(), cy + rad * a.sin()));
        }
    }
    if rot.abs() > 0.01 {
        let (s, co) = rot.to_radians().sin_cos();
        let ce = r.center();
        for p in pts.iter_mut() {
            let d = *p - ce;
            *p = ce + vec2(d.x * co - d.y * s, d.x * s + d.y * co);
        }
    }
    pts
}

/// Fills a convex outline from its centre; `col` gives each point's colour (gradients).
fn fill_fan(pts: &[Vec2], centre: Vec2, col: impl Fn(Vec2) -> Color) {
    if pts.len() < 3 || pts.len() > 60000 {
        return;
    }
    let mut v = vec![Vertex::new(centre.x, centre.y, 0.0, 0.0, 0.0, col(centre))];
    for p in pts {
        v.push(Vertex::new(p.x, p.y, 0.0, 0.0, 0.0, col(*p)));
    }
    let n = pts.len() as u16;
    let mut idx = Vec::with_capacity(pts.len() * 3);
    for k in 0..n {
        idx.extend_from_slice(&[0, 1 + k, 1 + (k + 1) % n]);
    }
    draw_mesh(&Mesh { vertices: v, indices: idx, texture: None });
}

fn outline(pts: &[Vec2], t: f32, col: Color) {
    for k in 0..pts.len() {
        let a = pts[k];
        let b = pts[(k + 1) % pts.len()];
        draw_line(a.x, a.y, b.x, b.y, t, col);
    }
}

/// Outline with a colour per edge (taken at each edge's middle; edges are short on
/// rounded shapes, so it reads as a smooth gradient).
fn outline_grad(pts: &[Vec2], t: f32, col: impl Fn(Vec2) -> Color) {
    for k in 0..pts.len() {
        let a = pts[k];
        let b = pts[(k + 1) % pts.len()];
        let len = (b - a).length();
        let n = ((len / 12.0).ceil() as usize).clamp(1, 16);
        for j in 0..n {
            let p0 = a + (b - a) * (j as f32 / n as f32);
            let p1 = a + (b - a) * ((j + 1) as f32 / n as f32);
            draw_line(p0.x, p0.y, p1.x, p1.y, t, col((p0 + p1) * 0.5));
        }
    }
}

/// A parallelogram: the top edge shifted right by h * tan(slant) (left when negative).
fn slant_pts(r: Rect, slant: f32, rot: f32) -> Vec<Vec2> {
    let d = (r.h * slant.abs().clamp(1.0, 45.0).to_radians().tan()).min(r.w * 0.45);
    let p = if slant > 0.0 {
        [vec2(r.x + d, r.y), vec2(r.x + r.w, r.y), vec2(r.x + r.w - d, r.y + r.h), vec2(r.x, r.y + r.h)]
    } else {
        [vec2(r.x, r.y), vec2(r.x + r.w - d, r.y), vec2(r.x + r.w, r.y + r.h), vec2(r.x + d, r.y + r.h)]
    };
    let c = r.center();
    let (sn, cs) = rot.to_radians().sin_cos();
    p.iter().map(|q| {
        let v = *q - c;
        c + vec2(v.x * cs - v.y * sn, v.x * sn + v.y * cs)
    }).collect()
}

/// Adds points where the outline crosses the line through `c` across `dir`, so a
/// fan fill shows a colour stop in the middle.
fn split_mid(pts: &[Vec2], c: Vec2, dir: Vec2) -> Vec<Vec2> {
    let mut out = Vec::with_capacity(pts.len() + 2);
    for k in 0..pts.len() {
        let a = pts[k];
        let b = pts[(k + 1) % pts.len()];
        out.push(a);
        let (da, db) = ((a - c).dot(dir), (b - c).dot(dir));
        if da * db < 0.0 {
            out.push(a + (b - a) * (da / (da - db)));
        }
    }
    out
}

fn star_pts(c: Vec2, r: f32, inner: f32, n: usize, rot: f32) -> Vec<Vec2> {
    (0..n * 2)
        .map(|k| {
            let a = rot + std::f32::consts::PI * k as f32 / n as f32 - std::f32::consts::FRAC_PI_2;
            let rr = if k % 2 == 0 { r } else { r * inner };
            c + vec2(a.cos(), a.sin()) * rr
        })
        .collect()
}

/// Draws one of the UI icons (the export shows the matching emoji).
pub fn draw_ui_icon(i: usize, c: Vec2, s: f32, alpha: f32) {
    let (_, _, hexc) = ICONS[i % ICONS.len()];
    let col = with_alpha(hex(hexc), alpha);
    let dark = with_alpha(Color::new(0.0, 0.0, 0.0, 1.0), 0.35 * alpha);
    let white = with_alpha(WHITE, alpha);
    let r = s / 2.0;
    let t = (s * 0.09).max(1.5);
    match i {
        0 => fill_fan(&star_pts(c, r, 0.45, 5, 0.0), c, |_| col),
        1 => {
            draw_circle(c.x - r * 0.42, c.y - r * 0.2, r * 0.48, col);
            draw_circle(c.x + r * 0.42, c.y - r * 0.2, r * 0.48, col);
            draw_triangle(vec2(c.x - r * 0.88, c.y - r * 0.05), vec2(c.x + r * 0.88, c.y - r * 0.05), vec2(c.x, c.y + r * 0.85), col);
        }
        2 => {
            draw_circle(c.x, c.y, r * 0.92, col);
            draw_circle(c.x, c.y, r * 0.7, mix(col, WHITE, 0.25));
            draw_circle_lines(c.x, c.y, r * 0.7, t * 0.6, dark);
            draw_rectangle(c.x - r * 0.12, c.y - r * 0.4, r * 0.24, r * 0.8, mix(col, BLACK, 0.2));
        }
        3 => {
            let p = [vec2(c.x - r * 0.9, c.y - r * 0.25), vec2(c.x - r * 0.5, c.y - r * 0.75), vec2(c.x + r * 0.5, c.y - r * 0.75), vec2(c.x + r * 0.9, c.y - r * 0.25), vec2(c.x, c.y + r * 0.9)];
            fill_fan(&p, c, |q| if q.y < c.y - r * 0.2 { mix(col, WHITE, 0.4) } else { col });
            outline(&p, t * 0.5, dark);
        }
        4 => {
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::TAU / 8.0;
                let d = vec2(a.cos(), a.sin());
                draw_line(c.x + d.x * r * 0.5, c.y + d.y * r * 0.5, c.x + d.x * r * 0.95, c.y + d.y * r * 0.95, r * 0.3, col);
            }
            draw_circle(c.x, c.y, r * 0.66, col);
            draw_circle(c.x, c.y, r * 0.28, with_alpha(Color::new(0.2, 0.22, 0.26, 1.0), alpha));
        }
        5 => {
            draw_triangle(vec2(c.x - r * 0.95, c.y - r * 0.05), vec2(c.x + r * 0.95, c.y - r * 0.05), vec2(c.x, c.y - r * 0.9), with_alpha(hex(0xd8433a), alpha));
            draw_rectangle(c.x - r * 0.7, c.y - r * 0.05, r * 1.4, r * 0.9, col);
            draw_rectangle(c.x - r * 0.18, c.y + r * 0.3, r * 0.36, r * 0.55, with_alpha(hex(0x7a4a26), alpha));
        }
        6 => {
            fill_fan(&round_pts(Rect::new(c.x - r * 0.9, c.y - r * 0.9, r * 1.8, r * 1.8), r * 0.35, 0.0), c, |_| col);
            draw_triangle(vec2(c.x - r * 0.3, c.y - r * 0.45), vec2(c.x - r * 0.3, c.y + r * 0.45), vec2(c.x + r * 0.5, c.y), white);
        }
        7 => {
            fill_fan(&round_pts(Rect::new(c.x - r * 0.9, c.y - r * 0.9, r * 1.8, r * 1.8), r * 0.35, 0.0), c, |_| col);
            draw_line(c.x - r * 0.45, c.y - r * 0.45, c.x + r * 0.45, c.y + r * 0.45, t * 1.8, white);
            draw_line(c.x + r * 0.45, c.y - r * 0.45, c.x - r * 0.45, c.y + r * 0.45, t * 1.8, white);
        }
        8 => {
            fill_fan(&round_pts(Rect::new(c.x - r * 0.9, c.y - r * 0.9, r * 1.8, r * 1.8), r * 0.35, 0.0), c, |_| col);
            draw_line(c.x - r * 0.45, c.y, c.x - r * 0.1, c.y + r * 0.4, t * 1.8, white);
            draw_line(c.x - r * 0.1, c.y + r * 0.4, c.x + r * 0.5, c.y - r * 0.4, t * 1.8, white);
        }
        9 => {
            draw_circle_lines(c.x, c.y - r * 0.25, r * 0.45, t * 1.4, with_alpha(hex(0xa0a8b4), alpha));
            draw_rectangle(c.x - r * 0.7, c.y - r * 0.15, r * 1.4, r * 1.0, col);
            draw_circle(c.x, c.y + r * 0.3, r * 0.14, dark);
        }
        10 => {
            draw_rectangle(c.x - r * 0.55, c.y - r * 0.85, r * 1.1, r * 0.8, col);
            draw_circle(c.x, c.y - r * 0.1, r * 0.55, col);
            draw_circle_lines(c.x - r * 0.62, c.y - r * 0.45, r * 0.25, t, col);
            draw_circle_lines(c.x + r * 0.62, c.y - r * 0.45, r * 0.25, t, col);
            draw_rectangle(c.x - r * 0.1, c.y + r * 0.3, r * 0.2, r * 0.35, col);
            draw_rectangle(c.x - r * 0.45, c.y + r * 0.62, r * 0.9, r * 0.25, mix(col, BLACK, 0.25));
        }
        11 => {
            draw_line(c.x - r * 0.9, c.y - r * 0.7, c.x - r * 0.6, c.y - r * 0.7, t, col);
            fill_fan(&[vec2(c.x - r * 0.6, c.y - r * 0.5), vec2(c.x + r * 0.85, c.y - r * 0.5), vec2(c.x + r * 0.6, c.y + r * 0.25), vec2(c.x - r * 0.4, c.y + r * 0.25)], c, |_| col);
            draw_circle(c.x - r * 0.3, c.y + r * 0.6, r * 0.16, col);
            draw_circle(c.x + r * 0.45, c.y + r * 0.6, r * 0.16, col);
        }
        12 => {
            draw_rectangle(c.x - r * 0.8, c.y - r * 0.3, r * 1.6, r * 1.1, col);
            draw_rectangle(c.x - r * 0.9, c.y - r * 0.5, r * 1.8, r * 0.3, mix(col, WHITE, 0.2));
            draw_rectangle(c.x - r * 0.12, c.y - r * 0.5, r * 0.24, r * 1.3, with_alpha(hex(0xffd43b), alpha));
            draw_circle(c.x - r * 0.28, c.y - r * 0.65, r * 0.2, with_alpha(hex(0xffd43b), alpha));
            draw_circle(c.x + r * 0.28, c.y - r * 0.65, r * 0.2, with_alpha(hex(0xffd43b), alpha));
        }
        13 => {
            let p = [vec2(c.x + r * 0.2, c.y - r), vec2(c.x - r * 0.55, c.y + r * 0.1), vec2(c.x - r * 0.02, c.y + r * 0.1), vec2(c.x - r * 0.2, c.y + r), vec2(c.x + r * 0.55, c.y - r * 0.15), vec2(c.x + r * 0.02, c.y - r * 0.15)];
            draw_triangle(p[0], p[1], p[2], col);
            draw_triangle(p[0], p[2], p[5], col);
            draw_triangle(p[3], p[4], p[5], col);
            draw_triangle(p[2], p[3], p[5], col);
        }
        14 => {
            draw_circle(c.x, c.y + r * 0.3, r * 0.6, col);
            draw_triangle(vec2(c.x - r * 0.6, c.y + r * 0.25), vec2(c.x + r * 0.6, c.y + r * 0.25), vec2(c.x + r * 0.1, c.y - r), col);
            draw_circle(c.x, c.y + r * 0.45, r * 0.3, with_alpha(hex(0xffd43b), alpha));
        }
        15 => {
            let p = [vec2(c.x - r * 0.8, c.y - r * 0.75), vec2(c.x + r * 0.8, c.y - r * 0.75), vec2(c.x + r * 0.7, c.y + r * 0.1), vec2(c.x, c.y + r * 0.95), vec2(c.x - r * 0.7, c.y + r * 0.1)];
            fill_fan(&p, c, |q| if q.x < c.x { col } else { mix(col, BLACK, 0.2) });
        }
        16 => {
            for sgn in [-1.0f32, 1.0] {
                draw_line(c.x - sgn * r * 0.8, c.y + r * 0.8, c.x + sgn * r * 0.7, c.y - r * 0.7, t * 1.5, col);
                draw_line(c.x - sgn * r * 0.75, c.y + r * 0.45, c.x - sgn * r * 0.45, c.y + r * 0.75, t * 1.5, with_alpha(hex(0x8b5a2b), alpha));
            }
        }
        17 => {
            draw_rectangle(c.x - r * 0.85, c.y - r * 0.3, r * 0.45, r * 0.6, col);
            draw_triangle(vec2(c.x - r * 0.45, c.y - r * 0.3), vec2(c.x - r * 0.45, c.y + r * 0.3), vec2(c.x + r * 0.05, c.y - r * 0.75), col);
            draw_triangle(vec2(c.x - r * 0.45, c.y + r * 0.3), vec2(c.x + r * 0.05, c.y + r * 0.75), vec2(c.x + r * 0.05, c.y - r * 0.75), col);
            arc(vec2(c.x + r * 0.1, c.y), r * 0.45, -0.8, 0.8, t, col);
            arc(vec2(c.x + r * 0.1, c.y), r * 0.8, -0.8, 0.8, t, col);
        }
        18 => {
            draw_circle(c.x, c.y - r * 0.1, r * 0.6, col);
            draw_rectangle(c.x - r * 0.6, c.y - r * 0.1, r * 1.2, r * 0.6, col);
            draw_rectangle(c.x - r * 0.85, c.y + r * 0.45, r * 1.7, r * 0.18, col);
            draw_circle(c.x, c.y + r * 0.8, r * 0.16, col);
        }
        19 => {
            draw_circle(c.x, c.y - r * 0.35, r * 0.4, col);
            fill_fan(&round_pts(Rect::new(c.x - r * 0.8, c.y + r * 0.15, r * 1.6, r * 0.85), r * 0.4, 0.0), c, |_| col);
        }
        20 => {
            let p = [vec2(c.x - r * 0.9, c.y + r * 0.6), vec2(c.x - r * 0.9, c.y - r * 0.6), vec2(c.x - r * 0.45, c.y - r * 0.05), vec2(c.x, c.y - r * 0.8), vec2(c.x + r * 0.45, c.y - r * 0.05), vec2(c.x + r * 0.9, c.y - r * 0.6), vec2(c.x + r * 0.9, c.y + r * 0.6)];
            fill_fan(&p, vec2(c.x, c.y + r * 0.3), |_| col);
            draw_circle(c.x, c.y + r * 0.25, r * 0.14, with_alpha(hex(0xff3b5c), alpha));
        }
        21 => {
            draw_circle(c.x, c.y - r * 0.1, r * 0.75, col);
            draw_rectangle(c.x - r * 0.45, c.y + r * 0.4, r * 0.9, r * 0.45, col);
            draw_circle(c.x - r * 0.3, c.y - r * 0.1, r * 0.2, with_alpha(BLACK, alpha));
            draw_circle(c.x + r * 0.3, c.y - r * 0.1, r * 0.2, with_alpha(BLACK, alpha));
        }
        22 => {
            draw_circle(c.x, c.y, r * 0.88, col);
            draw_circle(c.x, c.y, r * 0.7, white);
            draw_line(c.x, c.y, c.x, c.y - r * 0.5, t, with_alpha(BLACK, alpha));
            draw_line(c.x, c.y, c.x + r * 0.35, c.y + r * 0.1, t, with_alpha(BLACK, alpha));
        }
        _ => {
            fill_fan(&round_pts(Rect::new(c.x - r * 0.9, c.y - r * 0.9, r * 1.8, r * 1.8), r * 0.35, 0.0), c, |_| col);
            draw_circle(c.x, c.y - r * 0.45, r * 0.13, white);
            draw_rectangle(c.x - r * 0.11, c.y - r * 0.2, r * 0.22, r * 0.75, white);
        }
    }
}

/// Where each element is on screen (before animation), honouring list / grid layouts
/// and kept aspect ratios. `anim_of` may move a parent, which moves its children too.
fn place(d: &Doc, screen: Rect, k: f32, anim_of: &dyn Fn(&El, Rect) -> Option<Anim>) -> HashMap<u32, (Rect, f32, Option<Anim>)> {
    let mut out = HashMap::new();
    fn fit(e: &El, mut w: f32, mut h: f32) -> (f32, f32) {
        if e.aspect > 0.0 && w > 0.0 && h > 0.0 {
            if w / h > e.aspect {
                w = h * e.aspect;
            } else {
                h = w / e.aspect;
            }
        }
        (w, h)
    }
    #[allow(clippy::too_many_arguments)]
    fn walk(d: &Doc, pid: u32, pr: Rect, layout: u8, k: f32, anim_of: &dyn Fn(&El, Rect) -> Option<Anim>, out: &mut HashMap<u32, (Rect, f32, Option<Anim>)>, depth: usize) {
        if depth > 32 {
            return;
        }
        let kids = d.children(pid);
        let inner = if layout != 0 { Rect::new(pr.x + pr.w * 0.02, pr.y + pr.h * 0.03, pr.w * 0.96, pr.h * 0.94) } else { pr };
        let mut cursor = 0.0f32;
        let mut col = 0usize;
        let mut row_y = 0.0f32;
        let cell = kids.first().map(|&c| d.els[c].size).unwrap_or([0.3, 0.3]);
        for (n, &i) in kids.iter().enumerate() {
            let e = &d.els[i];
            let (w, h) = fit(e, e.size[0] * inner.w, e.size[1] * inner.h);
            let centre = match layout {
                1 => {
                    let c = vec2(inner.center().x, inner.y + cursor + h / 2.0);
                    cursor += h + 0.03 * inner.h;
                    c
                }
                2 => {
                    let c = vec2(inner.x + cursor + w / 2.0, inner.center().y);
                    cursor += w + 0.03 * inner.w;
                    c
                }
                3 => {
                    let (cw, ch) = (cell[0] * inner.w, cell[1] * inner.h);
                    let (px, py) = (0.025 * inner.w, 0.025 * inner.h);
                    let per = (((inner.w + px) / (cw + px)).floor() as usize).max(1);
                    if n > 0 && col >= per {
                        col = 0;
                        row_y += ch + py;
                    }
                    let used = per.min(kids.len()) as f32 * (cw + px) - px;
                    let x0 = inner.x + (inner.w - used) / 2.0;
                    let c = vec2(x0 + col as f32 * (cw + px) + cw / 2.0, inner.y + row_y + ch / 2.0);
                    col += 1;
                    c
                }
                _ => vec2(pr.x + e.pos[0] * pr.w, pr.y + e.pos[1] * pr.h),
            };
            let (w, h) = if layout == 3 { fit(e, cell[0] * inner.w, cell[1] * inner.h) } else { (w, h) };
            let mut r = Rect::new(centre.x - w / 2.0, centre.y - h / 2.0, w, h);
            let a = anim_of(e, r);
            let mut rot = e.rot;
            if let Some(a) = a {
                let cx = r.center().x + a.off[0] * pr.w + a.px[0] * k;
                let cy = r.center().y + a.off[1] * pr.h + a.px[1] * k;
                let (w, h) = (r.w * a.scale * a.sx, r.h * a.scale * a.sy);
                r = Rect::new(cx - w / 2.0, cy - h / 2.0, w, h);
                rot += a.rot;
            }
            out.insert(e.id, (r, rot, a));
            walk(d, e.id, r, e.layout, k, anim_of, out, depth + 1);
        }
    }
    walk(d, 0, screen, 0, k, anim_of, &mut out, 0);
    out
}

impl App {
    /// Loads the saved screen once (a new user starts with the Main Menu template).
    fn ui_load(&mut self) {
        if !self.uic.loaded {
            self.uic.loaded = true;
            match std::fs::read_to_string(file()).ok().and_then(|t| serde_json::from_str::<Doc>(&t).ok()) {
                // Start empty. A saved screen that is still the old untouched
                // starter menu is cleared too, so nobody has to delete it first.
                Some(d) if !is_untouched_starter(&d) => self.uic.doc = d,
                _ => self.uic.doc = Doc::default(),
            }
        }
    }

    pub fn open_ui_creator(&mut self) {
        self.ui_load();
        self.uic.tpl_open = false;
        self.modal = Modal::UiCreator;
    }

    pub fn ui_save(&self) {
        if let Ok(t) = serde_json::to_string(&self.uic.doc) {
            let _ = std::fs::write(file(), t);
        }
    }

    fn ui_push_undo(&mut self, force: bool) {
        let now = get_time();
        if force || now - self.uic.last_undo > 0.7 {
            self.uic.undo.push(self.uic.doc.els.clone());
            if self.uic.undo.len() > 60 {
                self.uic.undo.remove(0);
            }
        }
        self.uic.last_undo = now;
    }

    fn ui_sel_index(&self) -> Option<usize> {
        self.uic.sel.and_then(|id| self.uic.doc.find(id))
    }

    /// Exports the UI as a binary .rbxm (or .rbxmx if the name ends in .rbxmx).
    pub fn ui_export(&mut self, name: &str) -> Result<std::path::PathBuf, String> {
        let xml_wanted = name.trim().to_ascii_lowercase().ends_with(".rbxmx");
        let name = name.trim().trim_end_matches(".rbxmx").trim_end_matches(".rbxm").trim_end_matches(".RBXM").trim_end_matches(".RBXMX");
        let n = name.trim();
        if !n.is_empty() {
            self.uic.doc.name = n.chars().filter(|c| c.is_alphanumeric() || *c == '_').collect();
        }
        if self.uic.doc.name.is_empty() {
            self.uic.doc.name = "MyUI".into();
        }
        self.ui_save();
        let base = crate::files::clean_name(&self.uic.doc.name);
        if xml_wanted {
            crate::files::write_export(&format!("{base}.rbxmx"), to_rbxmx(&self.uic.doc).as_bytes())
        } else {
            crate::files::write_export(&format!("{base}.rbxm"), &to_rbxm(&self.uic.doc))
        }
    }

    /// A finished text prompt from the UI Creator (0 text, 1 name, 2 image id, 3 export).
    pub fn ui_text_done(&mut self, what: u8, t: &str) {
        self.modal = Modal::UiCreator;
        if what == 3 {
            match self.ui_export(t) {
                Ok(p) => self.toast(format!("Saved {} - in Roblox Studio: right-click StarterGui > Insert from File", crate::files::nice_path(&p))),
                Err(e) => self.toast(format!("Export failed: {e}")),
            }
            return;
        }
        let Some(i) = self.ui_sel_index() else { return };
        self.ui_push_undo(true);
        match what {
            0 => self.uic.doc.els[i].text = t.to_string(),
            1 => {
                let n = t.trim().replace('/', "_");
                if !n.is_empty() && n != self.uic.doc.els[i].name {
                    let old = std::mem::replace(&mut self.uic.doc.els[i].name, String::new());
                    let n = self.uic.doc.unique_name(&n);
                    for e in self.uic.doc.els.iter_mut() {
                        if e.target == old {
                            e.target = n.clone();
                        }
                    }
                    self.uic.doc.els[i].name = n;
                }
            }
            _ => {
                let v = t.trim();
                self.uic.doc.els[i].image = if !v.is_empty() && v.chars().all(|c| c.is_ascii_digit()) { format!("rbxassetid://{v}") } else { v.to_string() };
            }
        }
    }

    /// "< value >" chooser: tap the left half for the previous choice, the right for the next.
    fn ui_cycle(&mut self, r: Rect, label: &str, list: &[&str], cur: u8) -> Option<u8> {
        let s = self.s();
        let fs = self.fs();
        let lw = (r.w * 0.38).min(100.0 * s);
        self.fonts.draw_fit(label, r.x, r.center().y, fs * 0.9, lw - 4.0 * s, Theme::text_dim());
        let b = Rect::new(r.x + lw, r.y, r.w - lw, r.h);
        round_rect(b, 4.0 * s, if self.hover(b) { Theme::widget_hover() } else { Theme::widget() });
        let v = list.get(cur as usize).copied().unwrap_or("None");
        self.fonts.draw(" <", b.x, b.center().y, fs, Theme::text_dim());
        self.fonts.draw_right("> ", b.x + b.w, b.center().y, fs, Theme::text_dim());
        let w = self.fonts.width(v, fs).min(b.w - 30.0 * s);
        self.fonts.draw_fit(v, b.center().x - w / 2.0, b.center().y, fs, b.w - 30.0 * s, if cur == 0 { Theme::text_dim() } else { Theme::text() });
        if self.click(b) {
            let n = list.len() as u8;
            let left = self.ptr.pos.x < b.center().x;
            return Some(if left { (cur + n - 1) % n } else { (cur + 1) % n });
        }
        None
    }

    /// A row of colour swatches; returns the picked colour.
    fn ui_colors(&mut self, x: f32, y: &mut f32, w: f32, label: &str, cur: [f32; 4]) -> Option<[f32; 4]> {
        const PAL: [u32; 16] = [0xffffff, 0xb0b8c4, 0x2a2d36, 0x000000, 0xff3b3b, 0xff7a18, 0xffd43b, 0x2bd46a, 0x18c5a0, 0x2f9bff, 0x1a3fb4, 0x8a4fff, 0xff4d8d, 0x8b5a2b, 0x1b1440, 0x7fe3ff];
        let s = self.s();
        let rh = 22.0 * s;
        let lw = (w * 0.38).min(100.0 * s);
        self.fonts.draw_fit(label, x, *y + rh / 2.0, self.fs() * 0.9, lw - 4.0 * s, Theme::text_dim());
        let sw = Rect::new(x + lw, *y, w - lw, rh);
        round_rect(sw, 4.0 * s, Color::new(cur[0], cur[1], cur[2], 1.0));
        *y += rh + 4.0 * s;
        let cols = 8;
        let cw = (w - (cols as f32 - 1.0) * 3.0 * s) / cols as f32;
        let ch = 18.0 * s;
        let mut out = None;
        for (k, hx) in PAL.iter().enumerate() {
            let r = Rect::new(x + (k % cols) as f32 * (cw + 3.0 * s), *y + (k / cols) as f32 * (ch + 3.0 * s), cw, ch);
            round_rect(r, 3.0 * s, hex(*hx));
            if self.click(r) {
                let mut v = crate::uicreator::rgb(*hx);
                v[3] = cur[3];
                out = Some(v);
            }
        }
        *y += 2.0 * (ch + 3.0 * s) + 6.0 * s;
        out
    }

    pub fn draw_ui_creator(&mut self) {
        let s = self.s();
        let fs = self.fs();
        let (sw, sh) = (screen_width(), screen_height());
        let ins = crate::device::safe_insets();
        let dens = screen_dpi_scale().max(1.0);
        let (il, it, ir, ib) = (ins[0] / dens, ins[1] / dens, ins[2] / dens, ins[3] / dens);
        draw_rectangle(0.0, 0.0, sw, sh, Theme::gap());
        let area = Rect::new(il, it, sw - il - ir, sh - it - ib);
        let now = get_time();

        // ---------------------------------------------------------------- top bar
        let bar = Rect::new(area.x, area.y, area.w, 40.0 * s);
        draw_rectangle(bar.x, bar.y, bar.w, bar.h, Theme::header());
        let bh = 30.0 * s;
        let by = bar.y + 5.0 * s;
        let mut x = bar.x + 6.0 * s;
        if self.button(Rect::new(x, by, 34.0 * s, bh), "X", false) {
            self.ui_save();
            self.modal = Modal::None;
            return;
        }
        x += 40.0 * s;
        let narrow = area.w < 760.0 * s;
        if !narrow {
            self.fonts.draw("UI Creator", x, bar.center().y, fs * 1.1, Theme::text());
            x += self.fonts.width("UI Creator", fs * 1.1) + 12.0 * s;
        }
        for (k, (n, _)) in DEVICES.iter().enumerate() {
            let w = self.fonts.width(n, fs) + 16.0 * s;
            if self.button(Rect::new(x, by, w, bh), n, self.uic.dev == k) {
                self.uic.dev = k;
            }
            x += w + 4.0 * s;
        }
        x += 6.0 * s;
        let pw = 84.0 * s;
        if self.button(Rect::new(x, by, pw, bh), if self.uic.preview { "Stop" } else { "Preview" }, self.uic.preview) {
            self.uic.preview = !self.uic.preview;
            self.uic.t0 = now;
            self.uic.shown.clear();
            self.uic.clicks.clear();
            self.uic.appear.clear();
            self.uic.hover.clear();
            self.uic.drag = None;
        }
        x += pw + 4.0 * s;
        let right_w = 84.0 * s;
        let ex = bar.x + bar.w - right_w - 6.0 * s;
        if self.button(Rect::new(ex, by, right_w, bh), "Export", false) {
            let n = self.uic.doc.name.clone();
            self.begin_text(TextPurpose::Ui(3), n);
            return;
        }
        let tw = 92.0 * s;
        let tx = ex - tw - 4.0 * s;
        if tx > x && self.button(Rect::new(tx, by, tw, bh), "Templates", self.uic.tpl_open) {
            self.uic.tpl_open = !self.uic.tpl_open;
        }
        let ux = tx - 60.0 * s;
        if ux > x && self.button(Rect::new(ux, by, 56.0 * s, bh), "Undo", false) {
            if let Some(els) = self.uic.undo.pop() {
                self.uic.doc.els = els;
                if self.ui_sel_index().is_none() {
                    self.uic.sel = None;
                }
            }
        }
        let cx = ux - 60.0 * s;
        if cx > x && !self.uic.doc.els.is_empty() && self.button(Rect::new(cx, by, 56.0 * s, bh), "Clear", false) {
            self.ui_push_undo(true);
            self.uic.doc.els.clear();
            self.uic.sel = None;
            self.ui_save();
            self.toast("Cleared. Undo brings it back");
        }

        // ---------------------------------------------------------------- columns
        let top = bar.y + bar.h + 4.0 * s;
        let left_w = if narrow { 118.0 } else { 150.0 } * s;
        let props_w = if narrow { 210.0 } else { 260.0 } * s;
        let left = Rect::new(area.x + 4.0 * s, top, left_w, area.y + area.h - top - 4.0 * s);
        let props = Rect::new(area.x + area.w - props_w - 4.0 * s, top, props_w, left.h);
        let mid = Rect::new(left.x + left.w + 6.0 * s, top, props.x - left.x - left.w - 12.0 * s, left.h);
        round_rect(left, 6.0 * s, Theme::panel());
        round_rect(props, 6.0 * s, Theme::panel());

        // Add buttons
        let mut y = left.y + 6.0 * s;
        self.fonts.draw("Add", left.x + 8.0 * s, y + 8.0 * s, fs * 0.9, Theme::text_dim());
        y += 18.0 * s;
        let cw = (left.w - 18.0 * s) / 2.0;
        let rh = 28.0 * s;
        for (k, n) in KINDS.iter().enumerate() {
            let r = Rect::new(left.x + 6.0 * s + (k % 2) as f32 * (cw + 6.0 * s), y + (k / 2) as f32 * (rh + 4.0 * s), cw, rh);
            if self.button(r, n, false) {
                self.ui_push_undo(true);
                // New elements go inside the selected frame (or beside the selected item).
                let parent = match self.ui_sel_index() {
                    Some(i) if self.uic.doc.els[i].kind.container() => self.uic.doc.els[i].id,
                    Some(i) => self.uic.doc.els[i].parent,
                    None => 0,
                };
                let i = self.uic.doc.add(Kind::from_index(k), parent, None);
                self.uic.sel = Some(self.uic.doc.els[i].id);
                self.uic.prop_scroll = 0.0;
            }
        }
        y += 4.0 * (rh + 4.0 * s) + 6.0 * s;
        self.fonts.draw("Layers", left.x + 8.0 * s, y + 8.0 * s, fs * 0.9, Theme::text_dim());
        y += 18.0 * s;
        let list = Rect::new(left.x, y, left.w, left.y + left.h - y - 4.0 * s);
        clip(Some(list));
        self.clip_r = Some(list);
        let order = self.uic.doc.draw_order();
        let lh = 24.0 * s;
        // Scroll the layer list with the wheel or a drag.
        let max_scroll = (order.len() as f32 * lh - list.h).max(0.0);
        let ls = self.layer_scroll_value(list, max_scroll);
        for (n, &i) in order.iter().enumerate() {
            let e = &self.uic.doc.els[i];
            let r = Rect::new(list.x + 4.0 * s, list.y + n as f32 * lh - ls, list.w - 8.0 * s, lh - 2.0 * s);
            if r.y + r.h < list.y || r.y > list.y + list.h {
                continue;
            }
            let selected = self.uic.sel == Some(e.id);
            if selected {
                round_rect(r, 4.0 * s, Theme::accent());
            } else if self.hover(r) {
                round_rect(r, 4.0 * s, Theme::widget_hover());
            }
            let depth = self.uic.doc.depth(e.id) as f32;
            let name = format!("{}{}", e.name, if e.visible { "" } else { " (hidden)" });
            let col = if selected { Theme::on_accent() } else if e.visible { Theme::text() } else { Theme::text_dim() };
            self.fonts.draw_fit(&name, r.x + 6.0 * s + depth * 10.0 * s, r.center().y, fs * 0.88, r.w - 10.0 * s - depth * 10.0 * s, col);
            let id = e.id;
            if self.click(r) {
                self.uic.sel = Some(id);
                self.uic.prop_scroll = 0.0;
            }
        }
        clip(None);
        self.clip_r = None;

        // ---------------------------------------------------------------- canvas
        let aspect = DEVICES[self.uic.dev % DEVICES.len()].1;
        let (mut cw, mut ch) = (mid.w, mid.w / aspect);
        if ch > mid.h {
            ch = mid.h;
            cw = ch * aspect;
        }
        let canvas = Rect::new(mid.x + (mid.w - cw) / 2.0, mid.y + (mid.h - ch) / 2.0, cw, ch);
        draw_rectangle(canvas.x - 3.0, canvas.y - 3.0, canvas.w + 6.0, canvas.h + 6.0, Color::new(0.0, 0.0, 0.0, 0.5));
        // A plain game-world backdrop, so the UI is seen as players see it.
        let horizon = canvas.h * 0.62;
        draw_rectangle(canvas.x, canvas.y, canvas.w, horizon, hex(0x87b8e8));
        draw_rectangle(canvas.x, canvas.y + horizon, canvas.w, canvas.h - horizon, hex(0x5d8a4a));
        let k = canvas.h / 720.0;
        self.ui_canvas(canvas, k, now);

        // ---------------------------------------------------------------- properties
        self.ui_props(props);

        // ---------------------------------------------------------------- templates list
        if self.uic.tpl_open {
            let w = 200.0 * s;
            let r = Rect::new(tx.max(area.x) + tw - w, bar.y + bar.h + 2.0 * s, w, (TEMPLATES.len() as f32 + 0.6) * 32.0 * s);
            self.overlay(r);
            round_rect(r, 6.0 * s, Theme::menu());
            round_rect_outline(r, 6.0 * s, 1.0, Theme::outline());
            for (n, t) in TEMPLATES.iter().enumerate() {
                let b = Rect::new(r.x + 6.0 * s, r.y + 6.0 * s + n as f32 * 32.0 * s, r.w - 12.0 * s, 28.0 * s);
                if self.button(b, t, false) {
                    self.ui_push_undo(true);
                    if let Ok(i) = template(&mut self.uic.doc, t) {
                        self.uic.sel = Some(self.uic.doc.els[i].id);
                        self.toast(format!("Added the {t} template - tap Preview to see it move"));
                    }
                    self.uic.tpl_open = false;
                }
            }
            if self.ptr.released && !hit(r, self.ptr.press_pos) && self.prev_modal == self.modal {
                self.uic.tpl_open = false;
            }
        }
        // Keys
        if self.modal == Modal::UiCreator && !self.uic.preview {
            let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl) || is_key_down(KeyCode::LeftSuper);
            if is_key_pressed(KeyCode::Delete) || is_key_pressed(KeyCode::Backspace) {
                self.ui_delete_sel();
            }
            if ctrl && is_key_pressed(KeyCode::D) {
                self.ui_duplicate_sel();
            }
            if ctrl && is_key_pressed(KeyCode::Z) {
                if let Some(els) = self.uic.undo.pop() {
                    self.uic.doc.els = els;
                }
            }
        }
    }

    fn layer_scroll_value(&mut self, list: Rect, max: f32) -> f32 {
        // Reuses modal_scroll for the layer list (the window has no other scrolling list).
        if hit(list, self.ptr.pos) && self.ptr.wheel != 0.0 {
            self.modal_scroll -= self.ptr.wheel * 30.0 * self.s();
        }
        if self.ptr.down && self.ptr.moved && hit(list, self.ptr.press_pos) {
            self.modal_scroll -= self.ptr.delta.y;
        }
        self.modal_scroll = self.modal_scroll.clamp(0.0, max);
        self.modal_scroll
    }

    fn ui_delete_sel(&mut self) {
        if let Some(id) = self.uic.sel {
            self.ui_push_undo(true);
            self.uic.doc.delete(id);
            self.uic.sel = None;
        }
    }

    fn ui_duplicate_sel(&mut self) {
        if let Some(id) = self.uic.sel {
            self.ui_push_undo(true);
            if let Some(i) = self.uic.doc.duplicate(id) {
                self.uic.sel = Some(self.uic.doc.els[i].id);
            }
        }
    }

    fn ui_canvas(&mut self, canvas: Rect, k: f32, now: f64) {
        let s = self.s();
        let preview = self.uic.preview;
        let t0 = self.uic.t0;
        // Smooth hover amounts (preview).
        let dt = get_frame_time().min(0.1);
        let ids: Vec<u32> = self.uic.doc.els.iter().map(|e| e.id).collect();
        let vis = |ed: &Editor, e: &El| -> bool {
            if preview {
                *ed.shown.get(&e.id).unwrap_or(&e.visible)
            } else {
                true
            }
        };
        let ed = &self.uic;
        let pp = self.ptr.pos;
        let screen_ptr = [(pp.x - canvas.center().x) / (canvas.w / 2.0).max(1.0), (pp.y - canvas.center().y) / (canvas.h / 2.0).max(1.0)];
        let anim_of = |e: &El, r: Rect| -> Option<Anim> {
            if !preview {
                return None;
            }
            let t = (now - ed.appear.get(&e.id).copied().unwrap_or(t0)) as f32 - stagger_delay(&ed.doc, e);
            let h = ed.hover.get(&e.id).copied().unwrap_or(0.0);
            let c = ed.clicks.get(&e.id).map(|c| (now - c) as f32);
            let rel = [(pp.x - r.center().x) / (r.w / 2.0).max(1.0), (pp.y - r.center().y) / (r.h / 2.0).max(1.0)];
            Some(anim(e, t, h, c, e.text.chars().count(), rel, screen_ptr))
        };
        let placed = place(&self.uic.doc, canvas, k, &anim_of);
        let order = self.uic.doc.draw_order();
        // Hidden parents hide their children.
        let mut hidden: std::collections::HashSet<u32> = Default::default();
        for &i in &order {
            let e = &self.uic.doc.els[i];
            if !vis(&self.uic, e) || hidden.contains(&e.parent) {
                hidden.insert(e.id);
            }
        }
        clip(Some(canvas));
        for &i in &order {
            let e = &self.uic.doc.els[i];
            let Some(&(r, rot, a)) = placed.get(&e.id) else { continue };
            let ghost = hidden.contains(&e.id);
            if ghost && preview {
                continue;
            }
            let a = a.unwrap_or_default();
            let u = ((now - self.uic.appear.get(&e.id).copied().unwrap_or(t0)) as f32 - e.delay).max(0.0) * e.speed.max(0.1);
            let u = if preview { u } else { (now as f32) * e.speed.max(0.1) };
            let alpha = a.alpha.clamp(0.0, 1.0) * if ghost { 0.3 } else { 1.0 };
            self.ui_draw_el(e, r, rot, &a, alpha, k, u, canvas, now);
        }
        clip(None);
        // Selection box and resize handle (edit mode).
        if !preview {
            if let Some(&(r, _, _)) = self.uic.sel.and_then(|id| placed.get(&id)) {
                draw_rectangle_lines(r.x - 1.0, r.y - 1.0, r.w + 2.0, r.h + 2.0, 2.0, hex(0xffa63d));
                let hr = Rect::new(r.x + r.w - 8.0 * s, r.y + r.h - 8.0 * s, 16.0 * s, 16.0 * s);
                draw_rectangle(hr.x, hr.y, hr.w, hr.h, hex(0xffa63d));
                draw_rectangle_lines(hr.x, hr.y, hr.w, hr.h, 1.5, WHITE);
            }
        }
        // Top-most element under the pointer.
        let top_at = |p: Vec2, want: &dyn Fn(&El) -> bool| -> Option<u32> {
            order.iter().rev().map(|&i| &self.uic.doc.els[i]).find(|e| !(preview && hidden.contains(&e.id)) && want(e) && placed.get(&e.id).is_some_and(|(r, _, _)| hit(*r, p))).map(|e| e.id)
        };
        let in_canvas = hit(canvas, self.ptr.pos) && self.input_layer(self.ptr.pos) == self.layer && !self.uic.tpl_open;
        if preview {
            let hov = if in_canvas && !self.ptr.touch || self.ptr.down { top_at(self.ptr.pos, &|e| e.hover != 0) } else { None };
            let tapped = if in_canvas && self.ptr.released && !self.ptr.moved && !self.ptr.cancel { top_at(self.ptr.pos, &|e| e.click != 0 || e.action != 0) } else { None };
            for id in ids {
                let tgt = if Some(id) == hov && in_canvas { 1.0 } else { 0.0 };
                let h = self.uic.hover.entry(id).or_insert(0.0);
                *h += (tgt - *h) * (dt * 14.0).min(1.0);
            }
            if let Some(id) = tapped {
                self.uic.clicks.insert(id, now);
                self.ui_preview_action(id, now);
            }
            return;
        }
        // Edit: pick, move, resize.
        if in_canvas && self.ptr.pressed && self.uic.drag.is_none() {
            let handle = self.uic.sel.and_then(|id| placed.get(&id).map(|(r, _, _)| (id, *r))).filter(|(_, r)| hit(Rect::new(r.x + r.w - 14.0 * s, r.y + r.h - 14.0 * s, 28.0 * s, 28.0 * s), self.ptr.pos));
            let pick = handle.map(|(id, _)| (id, true)).or_else(|| top_at(self.ptr.pos, &|_| true).map(|id| (id, false)));
            match pick {
                Some((id, resize)) => {
                    let i = self.uic.doc.find(id).unwrap();
                    let e = &self.uic.doc.els[i];
                    let pr = placed.get(&e.parent).map(|p| p.0).unwrap_or(canvas);
                    self.uic.sel = Some(id);
                    self.uic.drag = Some(UiDrag { id, resize, start_ptr: self.ptr.pos, start_pos: e.pos, start_size: e.size, parent_px: vec2(pr.w.max(1.0), pr.h.max(1.0)) });
                    self.ui_push_undo(true);
                }
                None => self.uic.sel = None,
            }
        }
        if let Some(dg) = &self.uic.drag {
            if self.ptr.down {
                let d = (self.ptr.pos - dg.start_ptr) / dg.parent_px;
                if let Some(i) = self.uic.doc.find(dg.id) {
                    let e = &mut self.uic.doc.els[i];
                    if dg.resize {
                        e.size = [(dg.start_size[0] + 2.0 * d.x).max(0.01), (dg.start_size[1] + 2.0 * d.y).max(0.01)];
                    } else {
                        let mut p = [dg.start_pos[0] + d.x, dg.start_pos[1] + d.y];
                        // Snap to the middle lines.
                        for v in p.iter_mut() {
                            if (*v - 0.5).abs() < 0.012 {
                                *v = 0.5;
                            }
                        }
                        e.pos = p;
                    }
                }
            } else {
                self.uic.drag = None;
            }
        }
    }

    fn ui_preview_action(&mut self, id: u32, now: f64) {
        let Some(i) = self.uic.doc.find(id) else { return };
        let e = self.uic.doc.els[i].clone();
        let target = match e.action {
            4 => self.uic.doc.find(e.parent),
            1..=3 => self.uic.doc.by_name(&e.target),
            _ => None,
        };
        let Some(t) = target else { return };
        let tid = self.uic.doc.els[t].id;
        let cur = *self.uic.shown.get(&tid).unwrap_or(&self.uic.doc.els[t].visible);
        let on = match e.action {
            1 => true,
            3 => !cur,
            _ => false,
        };
        self.uic.shown.insert(tid, on);
        if on {
            // Replay its entrance (and its children's).
            let mut all = vec![tid];
            let mut k = 0;
            while k < all.len() {
                let p = all[k];
                all.extend(self.uic.doc.els.iter().filter(|e| e.parent == p).map(|e| e.id));
                k += 1;
            }
            for a in all {
                self.uic.appear.insert(a, now);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn ui_draw_el(&self, e: &El, r: Rect, rot: f32, a: &Anim, alpha: f32, k: f32, u: f32, canvas: Rect, now: f64) {
        if r.w < 0.5 || r.h < 0.5 || alpha <= 0.002 {
            return;
        }
        let rad = e.corner.min(0.5) * r.w.min(r.h);
        let slant = slanted(e);
        let pts = if slant { slant_pts(r, e.slant, rot) } else { round_pts(r, rad, rot) };
        let ce = r.center();
        let mut f1 = c(e.fill);
        let mut f2 = c(e.fill2);
        let mut f3 = c(e.fill3);
        let text_only = e.fill[3] < 0.01;
        if let (Some(h), false) = (a.hue, text_only) {
            f1 = with_alpha(hsv(h, 0.75, 1.0), f1.a);
            f2 = f1;
            f3 = f1;
        }
        if a.bright > 0.0 {
            f1 = mix(f1, with_alpha(WHITE, f1.a), a.bright);
            f2 = mix(f2, with_alpha(WHITE, f2.a), a.bright);
            f3 = mix(f3, with_alpha(WHITE, f3.a), a.bright);
        }
        f1.a *= alpha;
        f2.a *= alpha;
        f3.a = f1.a;
        // Fill (with gradient)
        if f1.a > 0.003 && e.kind != Kind::Icon || (e.kind == Kind::Icon && f1.a > 0.003) {
            if e.gradient && e.kind != Kind::Bar || e.bg == 1 || e.bg == 2 {
                let ang = (e.grad_rot + if e.bg == 2 { u * 60.0 } else { 0.0 }).to_radians();
                let dir = vec2(ang.cos(), ang.sin());
                let ext = (r.w * dir.x.abs() + r.h * dir.y.abs()).max(1.0) / 2.0;
                let off = if e.bg == 1 { (u * 0.5).sin() * 0.5 } else { 0.0 };
                let three = e.bg == 1;
                let tri = e.grad3 && e.gradient && !three;
                let g2 = if e.gradient { f2 } else { with_alpha(c(e.fill2), f1.a) };
                let col_at = |p: Vec2| {
                    let t = ((p - ce).dot(dir) / ext * 0.5 + 0.5 - off).clamp(0.0, 1.0);
                    if three {
                        mix(f1, g2, 1.0 - (t * 2.0 - 1.0).abs())
                    } else if tri {
                        if t < 0.5 {
                            mix(f1, g2, t * 2.0)
                        } else {
                            mix(g2, f3, t * 2.0 - 1.0)
                        }
                    } else {
                        mix(f1, g2, t)
                    }
                };
                if tri {
                    // Split at the middle so the middle colour shows.
                    let pts2 = split_mid(&pts, ce, dir);
                    fill_fan(&pts2, ce, col_at);
                } else {
                    fill_fan(&pts, ce, col_at);
                }
            } else {
                fill_fan(&pts, ce, |_| f1);
            }
        }
        // Bar fill
        if e.kind == Kind::Bar {
            let v = a.fill.unwrap_or(e.value).clamp(0.0, 1.0);
            if v > 0.001 {
                let fr = Rect::new(r.x, r.y, r.w * v, r.h);
                let frad = e.corner.min(0.5) * fr.w.min(fr.h);
                let mut col = c(e.fill2);
                col.a *= alpha;
                fill_fan(&round_pts(fr, frad, 0.0), fr.center(), |_| col);
            }
        }
        // Background effects (clipped to the element)
        if e.bg >= 3 {
            let cl = Rect::new(r.x.max(canvas.x), r.y.max(canvas.y), (r.x + r.w).min(canvas.x + canvas.w) - r.x.max(canvas.x), (r.y + r.h).min(canvas.y + canvas.h) - r.y.max(canvas.y));
            if cl.w > 0.0 && cl.h > 0.0 {
                clip(Some(cl));
                let bc = c(e.bg_col);
                match e.bg {
                    3..=7 => {
                        for i in 0..40u32 {
                            if let Some((p, sz, pa, prot, ci)) = particle(e.bg, i, u) {
                                let pc = vec2(r.x + p[0] * r.w, r.y + p[1] * r.h);
                                let sz = sz * k;
                                let col = if e.bg == 7 { with_alpha(hex(CONFETTI[ci as usize % 5]), alpha) } else { with_alpha(bc, pa * alpha * bc.a) };
                                match e.bg {
                                    6 => draw_circle_lines(pc.x, pc.y, sz / 2.0, 2.0 * k.max(0.5), col),
                                    7 => fill_fan(&round_pts(Rect::new(pc.x - sz / 2.0, pc.y - sz * 0.75, sz, sz * 1.5), 0.0, prot), pc, |_| col),
                                    _ => draw_circle(pc.x, pc.y, sz / 2.0, col),
                                }
                            }
                        }
                    }
                    8 => {
                        for i in 0..14 {
                            let x = r.x + (((i as f32 / 14.0 + u * 0.05).fract()) * 1.6 - 0.3) * r.w;
                            let sr = Rect::new(x - r.w * 0.025, r.y - r.h, r.w * 0.05, r.h * 3.0);
                            let col = with_alpha(bc, 0.15 * alpha);
                            fill_fan(&round_pts(sr, 0.0, 30.0), sr.center(), |_| col);
                        }
                    }
                    9 => {
                        for i in 0..3 {
                            let cx = r.x + (0.5 + 0.05 * (u * 0.7 + i as f32).sin()) * r.w;
                            let ty = r.y + (0.72 + 0.06 * i as f32 + 0.03 * (u * 1.2 + i as f32 * 2.0).sin()) * r.h;
                            let wr = Rect::new(cx - r.w * 0.8, ty, r.w * 1.6, r.h * 0.6);
                            let col = with_alpha(bc, (0.45 - 0.12 * i as f32) * alpha);
                            fill_fan(&round_pts(wr, wr.h / 2.0, 0.0), wr.center(), |_| col);
                        }
                    }
                    10 => {
                        let col = with_alpha(bc, 0.15 * alpha);
                        for i in 0..12 {
                            let x = r.x + ((i as f32 / 12.0 + u * 0.03).fract()) * r.w;
                            draw_line(x, r.y, x, r.y + r.h, 1.0, col);
                        }
                        for i in 0..8 {
                            let y = r.y + ((i as f32 / 8.0 + u * 0.03).fract()) * r.h;
                            draw_line(r.x, y, r.x + r.w, y, 1.0, col);
                        }
                    }
                    _ => {}
                }
                clip(Some(canvas));
            }
        }
        // Shine sweep
        if let Some(sx) = a.shine {
            let cl = Rect::new(r.x.max(canvas.x), r.y.max(canvas.y), r.w.min(canvas.w), r.h.min(canvas.h));
            clip(Some(cl));
            let x = r.x + sx * r.w;
            let band = Rect::new(x - r.w * 0.11, r.y - r.h * 0.3, r.w * 0.22, r.h * 1.6);
            let bc = band.center();
            fill_fan(&round_pts(band, 0.0, 20.0), bc, |p| with_alpha(WHITE, 0.45 * alpha * (1.0 - ((p.x - bc.x).abs() / (band.w * 0.6)).min(1.0))));
            clip(Some(canvas));
        }
        // Stroke (+ glow)
        if (e.stroke > 0.0 || a.glow > 0.0) && !slant {
            let th = (if e.stroke > 0.0 { e.stroke } else { 3.0 }) * k;
            let mut col = c(e.stroke_col);
            let f = if e.idle == 5 {
                a.glow.max(0.0) * 0.8 + 0.2
            } else if e.hover == 7 && e.stroke <= 0.0 {
                a.glow
            } else {
                1.0
            };
            col.a *= alpha * f;
            if e.stroke_grad && e.stroke > 0.0 {
                let mut c2 = c(e.stroke_col2);
                c2.a *= alpha * f;
                let ang = e.grad_rot.to_radians();
                let dir = vec2(ang.cos(), ang.sin());
                let ext = (r.w * dir.x.abs() + r.h * dir.y.abs()).max(1.0) / 2.0;
                outline_grad(&pts, th.max(1.0), |p| mix(col, c2, ((p - ce).dot(dir) / ext * 0.5 + 0.5).clamp(0.0, 1.0)));
            } else {
                outline(&pts, th.max(1.0), col);
            }
            if a.glow > 0.01 && (e.hover == 7 || e.idle == 5) {
                outline(&pts, th.max(1.0) * 3.0, with_alpha(c(e.stroke_col), 0.18 * a.glow * alpha));
            }
        }
        // Click ripple (preview)
        if e.click == 2 {
            if let Some(cl) = self.uic.clicks.get(&e.id) {
                let ct = (now - cl) as f32;
                if ct < 0.5 && self.uic.preview {
                    let clr = Rect::new(r.x.max(canvas.x), r.y.max(canvas.y), r.w, r.h);
                    clip(Some(clr));
                    draw_circle(ce.x, ce.y, r.w.max(r.h) * 1.25 * (ct / 0.5), with_alpha(WHITE, 0.4 * (1.0 - ct / 0.5) * alpha));
                    clip(Some(canvas));
                }
            }
        }
        // Content
        match e.kind {
            Kind::Text | Kind::Button | Kind::Input => {
                let txt: String = if a.typed < 1.0 { e.text.chars().take((a.typed * e.text.chars().count() as f32).floor() as usize).collect() } else { e.text.clone() };
                if !txt.is_empty() {
                    // Slanted shapes keep their text inside the straight middle.
                    let tr = if slant { Rect::new(r.x + r.w * 0.08, r.y, r.w * 0.84, r.h) } else { r };
                    let base = tr.h * 0.62;
                    let w1 = self.fonts.width(&e.text, base).max(1.0);
                    let size = base.min(base * tr.w * 0.9 / w1).max(4.0);
                    let tx = match e.align {
                        1 => tr.x + tr.w * 0.04,
                        2 => tr.x + tr.w * 0.96 - self.fonts.width(&e.text, size),
                        _ => ce.x - self.fonts.width(&e.text, size) / 2.0,
                    };
                    let mut tc = c(e.text_col);
                    if let (Some(h), true) = (a.hue, text_only) {
                        tc = hsv(h, 0.75, 1.0);
                    }
                    let ph = if e.kind == Kind::Input { 0.6 } else { 1.0 };
                    tc.a *= alpha * ph;
                    let bold = if e.bold { (size * 0.035).max(0.6) } else { 0.0 };
                    if e.outline && e.kind != Kind::Input {
                        let o = (e.outline_w * k * 0.6).max(1.0);
                        let oc = with_alpha(c(e.outline_col), e.outline_col[3] * 0.9 * alpha);
                        for (dx, dy) in [(-o, 0.0), (o, 0.0), (0.0, -o), (0.0, o), (-o * 0.7, -o * 0.7), (o * 0.7, -o * 0.7), (-o * 0.7, o * 0.7), (o * 0.7, o * 0.7)] {
                            self.fonts.draw(&txt, tx + dx, ce.y + dy, size, oc);
                            if bold > 0.0 {
                                self.fonts.draw(&txt, tx + dx + bold, ce.y + dy, size, oc);
                            }
                        }
                    }
                    let draw = |col: Color| {
                        self.fonts.draw(&txt, tx, ce.y, size, col);
                        if bold > 0.0 {
                            self.fonts.draw(&txt, tx + bold, ce.y, size, col);
                        }
                    };
                    if e.text_grad && a.hue.is_none() {
                        // Top-to-bottom colour, drawn in clipped bands.
                        let mut c2 = c(e.text_col2);
                        c2.a *= alpha * ph;
                        let (top, hh) = (ce.y - size * 0.6, size * 1.2);
                        let bands = 8;
                        for b in 0..bands {
                            let y0 = top + hh * b as f32 / bands as f32;
                            let y1 = top + hh * (b + 1) as f32 / bands as f32;
                            let y0c = if b == 0 { r.y.min(y0) - size } else { y0 };
                            let y1c = if b == bands - 1 { (r.y + r.h).max(y1) + size } else { y1 };
                            let band = Rect::new(canvas.x, y0c.max(canvas.y), canvas.w, (y1c.min(canvas.y + canvas.h) - y0c.max(canvas.y)).max(0.0));
                            if band.h <= 0.0 {
                                continue;
                            }
                            clip(Some(band));
                            draw(mix(tc, c2, (b as f32 + 0.5) / bands as f32));
                        }
                        clip(Some(canvas));
                    } else {
                        draw(tc);
                    }
                    if e.kind == Kind::Input && self.uic.preview && (now * 2.0).fract() < 0.5 {
                        let cx = tx + self.fonts.width(&txt, size) + 2.0;
                        draw_line(cx, ce.y - size * 0.45, cx, ce.y + size * 0.45, 1.5, with_alpha(c(e.text_col), alpha));
                    }
                }
            }
            Kind::Icon => draw_ui_icon(e.icon as usize, ce, r.w.min(r.h) * 0.9, alpha),
            Kind::Image => {
                let ic = with_alpha(WHITE, 0.7 * alpha);
                let m = r.w.min(r.h);
                draw_triangle(vec2(ce.x - m * 0.35, ce.y + m * 0.25), vec2(ce.x - m * 0.05, ce.y - m * 0.15), vec2(ce.x + m * 0.2, ce.y + m * 0.25), ic);
                draw_triangle(vec2(ce.x, ce.y + m * 0.25), vec2(ce.x + m * 0.18, ce.y), vec2(ce.x + m * 0.36, ce.y + m * 0.25), ic);
                draw_circle(ce.x + m * 0.18, ce.y - m * 0.22, m * 0.08, ic);
                if e.image.is_empty() {
                    self.fonts.draw_centered("Image ID", ce.x, r.y + r.h - m * 0.1, (m * 0.12).max(6.0), with_alpha(WHITE, 0.6 * alpha));
                }
            }
            _ => {}
        }
    }

    fn ui_props(&mut self, props: Rect) {
        let s = self.s();
        let fs = self.fs();
        let x = props.x + 8.0 * s;
        let w = props.w - 16.0 * s;
        let rh = 24.0 * s;
        let Some(i) = self.ui_sel_index() else {
            let mut y = props.y + 14.0 * s;
            for line in [
                "Tap an element to edit it,",
                "or Add one on the left.",
                "",
                "Drag to move, drag the orange",
                "corner to resize.",
                "",
                "Templates: whole menus, shops,",
                "HUDs and loading screens.",
                "",
                "Preview: plays animations,",
                "hover, clicks and buttons.",
                "",
                "Export: a .rbxm for Roblox",
                "Studio (StarterGui > Insert",
                "from File). Animations come",
                "as a LocalScript inside it.",
            ] {
                self.fonts.draw_fit(line, x, y, fs * 0.9, w, Theme::text_dim());
                y += 17.0 * s;
            }
            return;
        };
        // Scroll
        let area = Rect::new(props.x, props.y + 4.0 * s, props.w, props.h - 8.0 * s);
        let max = (self.uic.prop_h - area.h).max(0.0);
        if hit(area, self.ptr.pos) && self.ptr.wheel != 0.0 {
            self.uic.prop_scroll -= self.ptr.wheel * 40.0 * s;
        }
        if self.ptr.down && self.ptr.moved && hit(area, self.ptr.press_pos) && self.field_press.is_none() && self.uic.drag.is_none() {
            self.uic.prop_scroll -= self.ptr.delta.y;
        }
        self.uic.prop_scroll = self.uic.prop_scroll.clamp(0.0, max);
        clip(Some(area));
        self.clip_r = Some(area);
        let top = area.y + 4.0 * s;
        let mut y = top - self.uic.prop_scroll;
        let mut e = self.uic.doc.els[i].clone();
        let before = format!("{:?}", e);
        let id = e.id;

        let head = |app: &mut App, t: &str, y: &mut f32| {
            *y += 6.0 * s;
            app.fonts.draw(t, x, *y + 8.0 * s, fs * 0.95, Theme::accent());
            *y += 20.0 * s;
        };
        // Name + kind
        let nr = Rect::new(x, y, w, rh + 4.0 * s);
        if self.button(nr, &format!("{}  ({})", e.name, KINDS[e.kind.index()]), false) {
            let n = e.name.clone();
            self.begin_text(TextPurpose::Ui(1), n);
        }
        y += rh + 10.0 * s;
        let bw = (w - 8.0 * s) / 3.0;
        if self.button(Rect::new(x, y, bw, rh), "Copy", false) {
            self.ui_duplicate_sel();
        }
        if self.button(Rect::new(x + bw + 4.0 * s, y, bw, rh), "Delete", false) {
            self.ui_delete_sel();
            clip(None);
            self.clip_r = None;
            return;
        }
        if self.button(Rect::new(x + 2.0 * (bw + 4.0 * s), y, bw, rh), if e.visible { "Shown" } else { "Hidden" }, !e.visible) {
            e.visible = !e.visible;
        }
        y += rh + 4.0 * s;
        // Parent
        let parents: Vec<(u32, String)> = std::iter::once((0, "Screen".to_string())).chain(self.uic.doc.els.iter().filter(|p| p.kind.container() && p.id != id && !self.uic.doc.inside(p.id, id)).map(|p| (p.id, p.name.clone()))).collect();
        let names: Vec<&str> = parents.iter().map(|p| p.1.as_str()).collect();
        let cur = parents.iter().position(|p| p.0 == e.parent).unwrap_or(0) as u8;
        if let Some(v) = self.ui_cycle(Rect::new(x, y, w, rh), "Inside", &names, cur) {
            e.parent = parents[v as usize].0;
        }
        y += rh + 4.0 * s;
        let ob = (w - 4.0 * s) / 2.0;
        if self.button(Rect::new(x, y, ob, rh), "Send back", false) {
            let el = self.uic.doc.els.remove(i);
            self.uic.doc.els.insert(0, el);
            clip(None);
            self.clip_r = None;
            return;
        }
        if self.button(Rect::new(x + ob + 4.0 * s, y, ob, rh), "Bring front", false) {
            let el = self.uic.doc.els.remove(i);
            self.uic.doc.els.push(el);
            clip(None);
            self.clip_r = None;
            return;
        }
        y += rh + 4.0 * s;

        // Content
        if e.kind.has_text() {
            head(self, "Text", &mut y);
            if e.kind == Kind::Input {
                self.fonts.draw_fit("Players type here. This is the hint text:", x, y + 8.0 * s, fs * 0.85, w, Theme::text_dim());
                y += 18.0 * s;
            }
            if self.button(Rect::new(x, y, w, rh), if e.text.is_empty() { "(tap to type)" } else { &e.text }, false) {
                let t = e.text.clone();
                self.begin_text(TextPurpose::Ui(0), t);
            }
            y += rh + 4.0 * s;
            let fonts: Vec<&str> = FONTS.iter().map(|f| f.0).collect();
            if let Some(v) = self.ui_cycle(Rect::new(x, y, w, rh), "Font", &fonts, e.font) {
                e.font = v;
            }
            y += rh + 4.0 * s;
            if let Some(v) = self.ui_cycle(Rect::new(x, y, w, rh), "Align", &ALIGN, e.align) {
                e.align = v;
            }
            y += rh + 4.0 * s;
            let hw2 = (w - 4.0 * s) / 2.0;
            if self.checkbox(Rect::new(x, y, hw2, rh), "Bold", e.bold) {
                e.bold = !e.bold;
            }
            if self.checkbox(Rect::new(x + hw2 + 4.0 * s, y, hw2, rh), "Italic", e.italic) {
                e.italic = !e.italic;
            }
            y += rh + 4.0 * s;
            if self.checkbox(Rect::new(x, y, w, rh), "Text outline", e.outline) {
                e.outline = !e.outline;
            }
            y += rh + 4.0 * s;
            if e.outline {
                if let Some(v) = self.field(&format!("ui{id}.ow"), Rect::new(x, y, w, rh), "Outline size", e.outline_w, 0.05, 0.5, 1, " px", 0.5, 12.0, None) {
                    e.outline_w = v;
                }
                y += rh + 4.0 * s;
                if let Some(v) = self.ui_colors(x, &mut y, w, "Outline color", e.outline_col) {
                    e.outline_col = v;
                }
            }
            if let Some(v) = self.ui_colors(x, &mut y, w, "Text color", e.text_col) {
                e.text_col = v;
            }
            if self.checkbox(Rect::new(x, y, w, rh), "Gradient text", e.text_grad) {
                e.text_grad = !e.text_grad;
            }
            y += rh + 4.0 * s;
            if e.text_grad {
                if let Some(v) = self.ui_colors(x, &mut y, w, "Text bottom color", e.text_col2) {
                    e.text_col2 = v;
                }
            }
        }
        if e.kind == Kind::Icon {
            head(self, "Icon (shows as an emoji in Roblox)", &mut y);
            let per = 6;
            let cs = (w - (per as f32 - 1.0) * 4.0 * s) / per as f32;
            for k in 0..ICONS.len() {
                let r = Rect::new(x + (k % per) as f32 * (cs + 4.0 * s), y + (k / per) as f32 * (cs + 4.0 * s), cs, cs);
                round_rect(r, 4.0 * s, if e.icon as usize == k { Theme::accent() } else { Theme::widget() });
                draw_ui_icon(k, r.center(), cs * 0.7, 1.0);
                if self.click(r) {
                    e.icon = k as u8;
                }
            }
            y += (ICONS.len() / per) as f32 * (cs + 4.0 * s) + 4.0 * s;
            self.fonts.draw_fit(ICONS[e.icon as usize % ICONS.len()].0, x, y + 6.0 * s, fs * 0.9, w, Theme::text_dim());
            y += 16.0 * s;
        }
        if e.kind == Kind::Image {
            head(self, "Image", &mut y);
            if self.button(Rect::new(x, y, w, rh), if e.image.is_empty() { "Set Roblox image ID" } else { &e.image }, false) {
                let t = e.image.trim_start_matches("rbxassetid://").to_string();
                self.begin_text(TextPurpose::Ui(2), t);
            }
            y += rh + 4.0 * s;
        }
        if e.kind == Kind::Bar {
            head(self, "Bar", &mut y);
            if let Some(v) = self.field(&format!("ui{id}.value"), Rect::new(x, y, w, rh), "Full", e.value * 100.0, 0.5, 5.0, 0, "%", 0.0, 100.0, None) {
                e.value = v / 100.0;
            }
            y += rh + 4.0 * s;
            if let Some(v) = self.ui_colors(x, &mut y, w, "Fill color", e.fill2) {
                e.fill2 = v;
            }
        }

        // Place
        head(self, "Place (in % of the parent)", &mut y);
        let hw = (w - 4.0 * s) / 2.0;
        for (k, (lbl, val)) in [("X", e.pos[0]), ("Y", e.pos[1]), ("W", e.size[0]), ("H", e.size[1])].into_iter().enumerate() {
            let r = Rect::new(x + (k % 2) as f32 * (hw + 4.0 * s), y + (k / 2) as f32 * (rh + 4.0 * s), hw, rh);
            if let Some(v) = self.field(&format!("ui{id}.{lbl}"), r, lbl, val * 100.0, 0.25, 1.0, 1, "%", if k < 2 { -100.0 } else { 0.5 }, 200.0, None) {
                match k {
                    0 => e.pos[0] = v / 100.0,
                    1 => e.pos[1] = v / 100.0,
                    2 => e.size[0] = v / 100.0,
                    _ => e.size[1] = v / 100.0,
                }
            }
        }
        y += 2.0 * (rh + 4.0 * s);
        if let Some(v) = self.field(&format!("ui{id}.rot"), Rect::new(x, y, w, rh), "Rotation", e.rot, 0.5, 15.0, 0, "°", -360.0, 360.0, None) {
            e.rot = v;
        }
        y += rh + 4.0 * s;
        if e.kind.can_slant() {
            if let Some(v) = self.field(&format!("ui{id}.sl"), Rect::new(x, y, w, rh), "Slant", e.slant, 0.25, 5.0, 0, "°", -45.0, 45.0, None) {
                e.slant = if v.abs() < 1.0 { 0.0 } else { v };
            }
            y += rh + 4.0 * s;
        }
        if let Some(v) = self.field(&format!("ui{id}.px"), Rect::new(x, y, w, rh), "3D depth (parallax)", e.parallax, 0.1, 4.0, 0, " px", -80.0, 80.0, None) {
            e.parallax = v;
        }
        y += rh + 4.0 * s;
        if self.checkbox(Rect::new(x, y, w, rh), "Keep shape on every screen", e.aspect > 0.0) {
            e.aspect = if e.aspect > 0.0 { 0.0 } else { self.ui_current_aspect(&e) };
        }
        y += rh + 4.0 * s;
        if e.kind.container() && e.kind != Kind::Button {
            if let Some(v) = self.ui_cycle(Rect::new(x, y, w, rh), "Layout", &LAYOUTS, e.layout) {
                e.layout = v;
            }
            y += rh + 4.0 * s;
        }

        // Look
        head(self, "Look", &mut y);
        if let Some(v) = self.ui_colors(x, &mut y, w, if e.kind == Kind::Bar { "Back color" } else { "Color" }, e.fill) {
            e.fill = v;
        }
        if let Some(v) = self.field(&format!("ui{id}.tr"), Rect::new(x, y, w, rh), "See-through", (1.0 - e.fill[3]) * 100.0, 0.5, 10.0, 0, "%", 0.0, 100.0, None) {
            e.fill[3] = 1.0 - v / 100.0;
        }
        y += rh + 4.0 * s;
        if e.kind != Kind::Bar {
            if self.checkbox(Rect::new(x, y, w, rh), "Gradient", e.gradient) {
                e.gradient = !e.gradient;
            }
            y += rh + 4.0 * s;
            if e.gradient {
                if let Some(v) = self.ui_colors(x, &mut y, w, "Color 2", e.fill2) {
                    e.fill2 = v;
                }
                if self.checkbox(Rect::new(x, y, w, rh), "3 colors", e.grad3) {
                    e.grad3 = !e.grad3;
                }
                y += rh + 4.0 * s;
                if e.grad3 {
                    if let Some(v) = self.ui_colors(x, &mut y, w, "Color 3", e.fill3) {
                        e.fill3 = v;
                    }
                }
                if let Some(v) = self.field(&format!("ui{id}.gr"), Rect::new(x, y, w, rh), "Angle", e.grad_rot, 0.5, 15.0, 0, "°", -360.0, 360.0, None) {
                    e.grad_rot = v;
                }
                y += rh + 4.0 * s;
            }
        }
        if let Some(v) = self.field(&format!("ui{id}.cr"), Rect::new(x, y, w, rh), "Round corners", e.corner * 200.0, 0.5, 10.0, 0, "%", 0.0, 100.0, None) {
            e.corner = v / 200.0;
        }
        y += rh + 4.0 * s;
        if let Some(v) = self.field(&format!("ui{id}.st"), Rect::new(x, y, w, rh), "Border", e.stroke, 0.05, 1.0, 1, " px", 0.0, 20.0, None) {
            e.stroke = v;
        }
        y += rh + 4.0 * s;
        if e.stroke > 0.0 || e.idle == 5 || e.hover == 7 {
            if let Some(v) = self.ui_colors(x, &mut y, w, "Border color", e.stroke_col) {
                e.stroke_col = v;
            }
        }
        if e.stroke > 0.0 {
            if self.checkbox(Rect::new(x, y, w, rh), "Border gradient", e.stroke_grad) {
                e.stroke_grad = !e.stroke_grad;
            }
            y += rh + 4.0 * s;
            if e.stroke_grad {
                if let Some(v) = self.ui_colors(x, &mut y, w, "Border color 2", e.stroke_col2) {
                    e.stroke_col2 = v;
                }
            }
        }
        if slanted(&e) {
            self.fonts.draw_fit("Slanted: no round corners or border", x, y + 8.0 * s, fs * 0.82, w, Theme::text_dim());
            y += 18.0 * s;
        }

        // Animations
        head(self, "Animation", &mut y);
        for (lbl, list, slot) in [("Entrance", &ENTER[..], 0u8), ("Idle loop", &IDLE, 1), ("Hover", &HOVER, 2), ("Click", &CLICK, 3)] {
            let cur = [e.enter, e.idle, e.hover, e.click][slot as usize];
            if let Some(v) = self.ui_cycle(Rect::new(x, y, w, rh), lbl, list, cur) {
                match slot {
                    0 => e.enter = v,
                    1 => e.idle = v,
                    2 => e.hover = v,
                    _ => e.click = v,
                }
                if !self.uic.preview {
                    self.toast("Tap Preview to see it move");
                }
            }
            y += rh + 4.0 * s;
        }
        if let Some(v) = self.field(&format!("ui{id}.sp"), Rect::new(x, y, hw, rh), "Speed", e.speed, 0.01, 0.25, 2, "x", 0.1, 10.0, None) {
            e.speed = v;
        }
        if let Some(v) = self.field(&format!("ui{id}.dl"), Rect::new(x + hw + 4.0 * s, y, hw, rh), "Delay", e.delay, 0.01, 0.1, 2, " s", 0.0, 30.0, None) {
            e.delay = v;
        }
        y += rh + 4.0 * s;
        if e.kind.container() {
            if let Some(v) = self.field(&format!("ui{id}.stg"), Rect::new(x, y, w, rh), "Stagger children", e.stagger, 0.01, 0.05, 2, " s", 0.0, 5.0, None) {
                e.stagger = v;
            }
            y += rh + 4.0 * s;
        }

        // Background effect
        if e.kind != Kind::Text && e.kind != Kind::Icon {
            head(self, "Animated background", &mut y);
            if let Some(v) = self.ui_cycle(Rect::new(x, y, w, rh), "Effect", &BG, e.bg) {
                e.bg = v;
                if (v == 1 || v == 2) && !e.gradient {
                    e.gradient = true;
                }
            }
            y += rh + 4.0 * s;
            if e.bg >= 3 {
                if let Some(v) = self.ui_colors(x, &mut y, w, "Effect color", e.bg_col) {
                    e.bg_col = v;
                }
            }
        }

        // Button action
        head(self, "When tapped", &mut y);
        if let Some(v) = self.ui_cycle(Rect::new(x, y, w, rh), "Do", &ACTIONS, e.action) {
            e.action = v;
        }
        y += rh + 4.0 * s;
        if (1..=3).contains(&e.action) {
            let frames: Vec<String> = self.uic.doc.els.iter().filter(|f| f.id != id && f.kind.container()).map(|f| f.name.clone()).collect();
            if frames.is_empty() {
                self.fonts.draw_fit("Add a Frame to open first", x, y + rh / 2.0, fs * 0.9, w, Theme::text_dim());
            } else {
                let refs: Vec<&str> = frames.iter().map(|f| f.as_str()).collect();
                let cur = frames.iter().position(|f| *f == e.target).unwrap_or(0) as u8;
                if e.target.is_empty() || !frames.contains(&e.target) {
                    e.target = frames[cur as usize].clone();
                }
                if let Some(v) = self.ui_cycle(Rect::new(x, y, w, rh), "Which", &refs, cur) {
                    e.target = frames[v as usize].clone();
                }
            }
            y += rh + 4.0 * s;
        }
        y += 10.0 * s;

        clip(None);
        self.clip_r = None;
        self.uic.prop_h = y + self.uic.prop_scroll - top;
        if format!("{:?}", e) != before {
            if let Some(j) = self.uic.doc.find(id) {
                self.ui_push_undo(false);
                self.uic.doc.els[j] = e;
            }
        }
    }

    /// Width / height of an element as it looks now on the chosen device.
    fn ui_current_aspect(&self, e: &El) -> f32 {
        let dev = DEVICES[self.uic.dev % DEVICES.len()].1;
        let mut w = e.size[0];
        let mut h = e.size[1];
        let mut p = e.parent;
        let mut guard = 0;
        while p != 0 && guard < 32 {
            let Some(i) = self.uic.doc.find(p) else { break };
            w *= self.uic.doc.els[i].size[0];
            h *= self.uic.doc.els[i].size[1];
            p = self.uic.doc.els[i].parent;
            guard += 1;
        }
        ((w * dev) / h.max(1e-4)).clamp(0.05, 20.0)
    }

    // ------------------------------------------------------------------ AI command

    /// `ui` command: op add | set | delete | clear | template | list | export | open.
    pub fn mcp_ui(&mut self, c: &Value) -> Result<Value, String> {
        self.ui_load();
        let op = c.get("op").and_then(|v| v.as_str()).unwrap_or("list");
        let name = c.get("name").and_then(|v| v.as_str());
        self.uic.undo.push(self.uic.doc.els.clone());
        let r = match op {
            "add" | "create" => {
                let kind = c.get("kind").or(c.get("type")).and_then(|v| v.as_str()).and_then(Kind::parse).ok_or(format!("kind must be one of {}", KINDS.join(", ")))?;
                let parent = match c.get("parent").or(c.get("inside")).and_then(|v| v.as_str()) {
                    None | Some("") | Some("screen") => 0,
                    Some(p) => {
                        let i = self.uic.doc.by_name(p).ok_or(format!("no element named \"{p}\""))?;
                        self.uic.doc.els[i].id
                    }
                };
                let i = self.uic.doc.add(kind, parent, name);
                if let Err(e) = apply_json(&mut self.uic.doc, i, c) {
                    let id = self.uic.doc.els[i].id;
                    self.uic.doc.delete(id);
                    return Err(e);
                }
                self.uic.sel = Some(self.uic.doc.els[i].id);
                Ok(json!({"added": self.uic.doc.els[i].name}))
            }
            "set" | "edit" => {
                let n = name.ok_or("set needs name")?;
                let i = self.uic.doc.by_name(n).ok_or(format!("no element named \"{n}\""))?;
                apply_json(&mut self.uic.doc, i, c)?;
                Ok(json!({"set": self.uic.doc.els[i].name}))
            }
            "delete" | "remove" => {
                let n = name.ok_or("delete needs name")?;
                let i = self.uic.doc.by_name(n).ok_or(format!("no element named \"{n}\""))?;
                let id = self.uic.doc.els[i].id;
                self.uic.doc.delete(id);
                Ok(json!({"deleted": n}))
            }
            "clear" | "new" => {
                self.uic.doc.els.clear();
                if let Some(n) = name {
                    self.uic.doc.name = n.to_string();
                }
                Ok(json!({"cleared": true}))
            }
            "template" => {
                let t = c.get("template").or(c.get("preset")).and_then(|v| v.as_str()).or(name).ok_or(format!("template: one of {}", TEMPLATES.join(", ")))?;
                let i = template(&mut self.uic.doc, t)?;
                Ok(json!({"added_template": t, "root": self.uic.doc.els[i].name, "elements": self.uic.doc.els.len()}))
            }
            "export" => {
                let f = c.get("file").and_then(|v| v.as_str()).or(name).unwrap_or("").to_string();
                let p = self.ui_export(&f)?;
                Ok(json!({"exported": crate::files::nice_path(&p), "studio": "Roblox Studio: right-click StarterGui > Insert from File"}))
            }
            "open" | "show" => {
                self.open_ui_creator();
                if c.get("preview").and_then(|v| v.as_bool()) == Some(true) {
                    self.uic.preview = true;
                    self.uic.t0 = get_time();
                }
                Ok(json!({"open": true}))
            }
            "list" | "get" => {
                self.uic.undo.pop();
                let els: Vec<Value> = self.uic.doc.draw_order().into_iter().map(|i| el_json(&self.uic.doc, &self.uic.doc.els[i])).collect();
                return Ok(json!({"screen": self.uic.doc.name, "elements": els, "templates": TEMPLATES}));
            }
            o => Err(format!("ui op \"{o}\": use add, set, delete, clear, template, list, export, open")),
        };
        if r.is_err() {
            self.uic.undo.pop();
        } else {
            self.ui_save();
        }
        r
    }
}

pub const UI_HELP: &str = "- ui: build Roblox game UI (menus, shops, HUDs, pop-ups, loading screens) in the UI Creator; it exports a .rbxm ScreenGui (file ending .rbxmx gives XML) with a LocalScript that plays every animation. op template (template: Main Menu|Shop|HUD|Settings|Loading Screen|Daily Reward|Inventory: a whole animated screen in one command), add (kind Frame|Text|Button|Image|Icon|Scroll|Bar|Input (a TextBox players type in; text = its hint), name, parent), set (name + any property), delete, clear, list, export (file), open (preview true plays it). Properties: position [x,y] centre and size [w,h] in 0..1 of the parent, square true, rotation, color/color2 (gradient)/color3 (3-colour gradient)/gradient_rotation/transparency/corner (0..0.5)/stroke (px)/stroke_color/stroke_color2 (gradient border), text, text_color, text_color2 (gradient text, top to bottom), font (Gotham, Fredoka, Luckiest Guy, Bangers, Arcade, Roboto, Roboto Mono, Merriweather, Creepster, Source Sans, Oswald, Michroma, Marker, Titillium, Nunito, Amatic, Typewriter, Denk One), bold, italic, outline + outline_color + outline_thickness (px), align, slant (degrees -45..45: slanted parallelogram frames/buttons/text), parallax (px: moves against the finger/mouse for 3D depth layers), stagger (seconds: a container's children animate one after another), icon (Star, Heart, Coin, Gem, Settings, Home, Play, Close, Check, Lock, Trophy, Shop, Gift, Lightning, Fire, Shield, Sword, Sound, Bell, Player, Crown, Skull, Clock, Info), image (Roblox image id), value (bars 0..1), layout (Free, List Down, List Across, Grid), enter (Fade, Slide Up/Down/Left/Right, Pop, Spin In, Bounce, Typewriter, Zoom, Flip In, Elastic, Drop In), idle (Pulse, Float, Spin, Wiggle, Glow, Rainbow, Shine, Blink, Heartbeat, Swing, Loading, Shake, Breathe, 3D Flip, 3D Sway), hover (Grow, Shrink, Lift, Brighten, Tilt, 3D Tilt (leans toward the pointer), Glow), click (Press, Ripple, Shake, Spin, Jelly, Flash, Pop), background (Gradient Scroll, Gradient Spin, Particles, Stars, Snow, Bubbles, Confetti, Stripes, Waves, Grid) + background_color, speed, delay, on_click (Open, Close, Toggle, Close Parent) + target (frame name), visible. Put many ui commands in one scene_batch.\n";
