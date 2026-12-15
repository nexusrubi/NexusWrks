//! Theme colours, crisp text, rounded shapes and vector icons (Blender-like dark theme).

use macroquad::prelude::*;
use std::f32::consts::{PI, TAU};

pub fn hex(c: u32) -> Color {
    Color::from_rgba((c >> 16) as u8, (c >> 8) as u8, c as u8, 255)
}

pub struct Theme;
impl Theme {
    pub fn gap() -> Color { hex(0x161616) }
    pub fn header() -> Color { hex(0x303030) }
    pub fn region() -> Color { hex(0x2b2b2b) }
    pub fn panel() -> Color { hex(0x3a3a3a) }
    pub fn panel_head() -> Color { hex(0x424242) }
    pub fn widget() -> Color { hex(0x545454) }
    pub fn widget_hover() -> Color { hex(0x656565) }
    pub fn field() -> Color { hex(0x1d1d1d) }
    pub fn accent() -> Color { hex(0x4772b3) }
    pub fn text() -> Color { hex(0xe6e6e6) }
    pub fn text_dim() -> Color { hex(0x9a9a9a) }
    pub fn viewport() -> Color { hex(0x3d3d3d) }
    pub fn grid() -> Color { Color::new(0.33, 0.33, 0.33, 1.0) }
    pub fn sel() -> Color { hex(0xf15800) }
    pub fn active() -> Color { hex(0xffaa40) }
    pub fn x() -> Color { hex(0xff3352) }
    pub fn y() -> Color { hex(0x8bdc00) }
    pub fn z() -> Color { hex(0x2890ff) }
    pub fn key() -> Color { hex(0xe6c230) }
    pub fn playhead() -> Color { hex(0x4772b3) }
    pub fn menu() -> Color { Color::new(0.09, 0.09, 0.09, 0.97) }
}

pub fn with_alpha(c: Color, a: f32) -> Color {
    Color::new(c.r, c.g, c.b, a)
}

pub fn lighten(c: Color, f: f32) -> Color {
    Color::new((c.r + f).min(1.0), (c.g + f).min(1.0), (c.b + f).min(1.0), c.a)
}

/// Text drawn at physical resolution so it stays sharp on high-DPI phones.
pub struct Fonts {
    pub font: Font,
}

impl Fonts {
    pub fn load() -> Self {
        let font = load_ttf_font_from_bytes(include_bytes!("../assets/DejaVuSans.ttf")).expect("font");
        Fonts { font }
    }

    fn params(&self, size: f32, color: Color) -> TextParams<'_> {
        let dpi = screen_dpi_scale().max(1.0);
        TextParams {
            font: Some(&self.font),
            font_size: (size * dpi).round().max(1.0) as u16,
            font_scale: 1.0 / dpi,
            color,
            ..Default::default()
        }
    }

    pub fn width(&self, text: &str, size: f32) -> f32 {
        let dpi = screen_dpi_scale().max(1.0);
        measure_text(text, Some(&self.font), (size * dpi).round().max(1.0) as u16, 1.0 / dpi).width
    }

    /// Draws text vertically centred on `cy`.
    pub fn draw(&self, text: &str, x: f32, cy: f32, size: f32, color: Color) {
        draw_text_ex(text, x.round(), (cy + size * 0.36).round(), self.params(size, color));
    }

    pub fn draw_centered(&self, text: &str, cx: f32, cy: f32, size: f32, color: Color) {
        let w = self.width(text, size);
        self.draw(text, cx - w / 2.0, cy, size, color);
    }

    pub fn draw_right(&self, text: &str, rx: f32, cy: f32, size: f32, color: Color) {
        let w = self.width(text, size);
        self.draw(text, rx - w, cy, size, color);
    }

    /// Draws text clipped with an ellipsis to fit `max_w`.
    pub fn draw_fit(&self, text: &str, x: f32, cy: f32, size: f32, max_w: f32, color: Color) {
        if self.width(text, size) <= max_w {
            self.draw(text, x, cy, size, color);
            return;
        }
        let mut s: String = text.to_string();
        while !s.is_empty() && self.width(&(s.clone() + "..."), size) > max_w {
            s.pop();
        }
        self.draw(&(s + "..."), x, cy, size, color);
    }
}

pub fn round_rect(r: Rect, rad: f32, color: Color) {
    let rad = rad.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    if rad < 0.5 {
        draw_rectangle(r.x, r.y, r.w, r.h, color);
        return;
    }
    draw_rectangle(r.x + rad, r.y, r.w - 2.0 * rad, r.h, color);
    draw_rectangle(r.x, r.y + rad, rad, r.h - 2.0 * rad, color);
    draw_rectangle(r.x + r.w - rad, r.y + rad, rad, r.h - 2.0 * rad, color);
    for (cx, cy, a0) in [
        (r.x + rad, r.y + rad, PI),
        (r.x + r.w - rad, r.y + rad, 1.5 * PI),
        (r.x + r.w - rad, r.y + r.h - rad, 0.0),
        (r.x + rad, r.y + r.h - rad, 0.5 * PI),
    ] {
        let n = 6;
        for i in 0..n {
            let a = a0 + i as f32 / n as f32 * PI / 2.0;
            let b = a0 + (i + 1) as f32 / n as f32 * PI / 2.0;
            draw_triangle(
                vec2(cx, cy),
                vec2(cx + rad * a.cos(), cy + rad * a.sin()),
                vec2(cx + rad * b.cos(), cy + rad * b.sin()),
                color,
            );
        }
    }
}

pub fn round_rect_outline(r: Rect, rad: f32, t: f32, color: Color) {
    let rad = rad.min(r.w / 2.0).min(r.h / 2.0);
    draw_line(r.x + rad, r.y, r.x + r.w - rad, r.y, t, color);
    draw_line(r.x + rad, r.y + r.h, r.x + r.w - rad, r.y + r.h, t, color);
    draw_line(r.x, r.y + rad, r.x, r.y + r.h - rad, t, color);
    draw_line(r.x + r.w, r.y + rad, r.x + r.w, r.y + r.h - rad, t, color);
    for (cx, cy, a0) in [
        (r.x + rad, r.y + rad, PI),
        (r.x + r.w - rad, r.y + rad, 1.5 * PI),
        (r.x + r.w - rad, r.y + r.h - rad, 0.0),
        (r.x + rad, r.y + r.h - rad, 0.5 * PI),
    ] {
        arc(vec2(cx, cy), rad, a0, a0 + PI / 2.0, t, color);
    }
}

pub fn arc(c: Vec2, r: f32, a0: f32, a1: f32, t: f32, color: Color) {
    let n = ((a1 - a0).abs() / TAU * 40.0).ceil().max(3.0) as usize;
    for i in 0..n {
        let a = a0 + (a1 - a0) * i as f32 / n as f32;
        let b = a0 + (a1 - a0) * (i + 1) as f32 / n as f32;
        draw_line(c.x + r * a.cos(), c.y + r * a.sin(), c.x + r * b.cos(), c.y + r * b.sin(), t, color);
    }
}

pub fn diamond(c: Vec2, r: f32, color: Color) {
    draw_triangle(vec2(c.x, c.y - r), vec2(c.x + r, c.y), vec2(c.x, c.y + r), color);
    draw_triangle(vec2(c.x, c.y - r), vec2(c.x - r, c.y), vec2(c.x, c.y + r), color);
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Icon {
    Select,
    Move,
    Rotate,
    Scale,
    Plus,
    Play,
    Pause,
    JumpStart,
    JumpEnd,
    PrevKey,
    NextKey,
    Record,
    Undo,
    Redo,
    Eye,
    EyeOff,
    Zoom,
    Hand,
    CameraView,
    Grid,
    Wire,
    Solid,
    Material,
    Magnet,
    Mesh,
    Light,
    Camera,
    Empty,
    Collection,
    Object,
    Sphere,
    World,
    Render,
    Panel,
    Trash,
    Duplicate,
    Key,
    Menu,
    Wrench,
    Folder,
    Save,
    Extrude,
    SelVert,
    SelEdge,
    SelFace,
    Ai,
}

/// Draws a vector icon centred at `c`, roughly `s` pixels across.
pub fn icon(ic: Icon, c: Vec2, s: f32, color: Color) {
    let h = s / 2.0;
    let t = (s / 11.0).max(1.2);
    let l = |a: Vec2, b: Vec2| draw_line(a.x, a.y, b.x, b.y, t, color);
    let p = |x: f32, y: f32| vec2(c.x + x * h, c.y + y * h);
    match ic {
        Icon::Select => {
            draw_triangle(p(-0.55, -0.9), p(-0.55, 0.55), p(0.45, 0.2), color);
            l(p(-0.1, 0.3), p(0.25, 0.9));
        }
        Icon::Move => {
            l(p(-0.9, 0.0), p(0.9, 0.0));
            l(p(0.0, -0.9), p(0.0, 0.9));
            for (d, q) in [(vec2(1., 0.), vec2(0., 1.)), (vec2(-1., 0.), vec2(0., 1.)), (vec2(0., 1.), vec2(1., 0.)), (vec2(0., -1.), vec2(1., 0.))] {
                let tip = c + d * h;
                draw_triangle(tip, tip - d * h * 0.4 + q * h * 0.3, tip - d * h * 0.4 - q * h * 0.3, color);
            }
        }
        Icon::Rotate => {
            arc(c, h * 0.75, -0.3 * PI, 1.3 * PI, t, color);
            let a = -0.3 * PI;
            let tip = c + vec2(a.cos(), a.sin()) * h * 0.75;
            draw_triangle(tip + vec2(-0.45, -0.3) * h, tip + vec2(0.35, -0.1) * h, tip + vec2(-0.05, 0.4) * h, color);
        }
        Icon::Scale => {
            draw_rectangle_lines(c.x - h * 0.85, c.y - h * 0.15, h, h, t, color);
            l(p(-0.1, 0.1), p(0.85, -0.85));
            draw_triangle(p(0.95, -0.95), p(0.3, -0.9), p(0.9, -0.3), color);
        }
        Icon::Plus => {
            l(p(-0.75, 0.0), p(0.75, 0.0));
            l(p(0.0, -0.75), p(0.0, 0.75));
        }
        Icon::Play => draw_triangle(p(-0.5, -0.7), p(-0.5, 0.7), p(0.7, 0.0), color),
        Icon::Pause => {
            draw_rectangle(c.x - h * 0.55, c.y - h * 0.7, h * 0.35, h * 1.4, color);
            draw_rectangle(c.x + h * 0.2, c.y - h * 0.7, h * 0.35, h * 1.4, color);
        }
        Icon::JumpStart => {
            draw_rectangle(c.x - h * 0.75, c.y - h * 0.65, h * 0.22, h * 1.3, color);
            draw_triangle(p(0.65, -0.65), p(0.65, 0.65), p(-0.45, 0.0), color);
        }
        Icon::JumpEnd => {
            draw_rectangle(c.x + h * 0.53, c.y - h * 0.65, h * 0.22, h * 1.3, color);
            draw_triangle(p(-0.65, -0.65), p(-0.65, 0.65), p(0.45, 0.0), color);
        }
        Icon::PrevKey => {
            diamond(p(0.3, 0.0), h * 0.5, color);
            draw_triangle(p(-0.25, -0.45), p(-0.25, 0.45), p(-0.85, 0.0), color);
        }
        Icon::NextKey => {
            diamond(p(-0.3, 0.0), h * 0.5, color);
            draw_triangle(p(0.25, -0.45), p(0.25, 0.45), p(0.85, 0.0), color);
        }
        Icon::Record => draw_circle(c.x, c.y, h * 0.55, color),
        Icon::Undo | Icon::Redo => {
            let r = h * 0.6;
            let (a0, a1, f) = if ic == Icon::Undo { (PI, 2.4 * PI, -1.0) } else { (-1.4 * PI, 0.0, 1.0) };
            arc(c, r, a0, a1, t, color);
            let tip = c + vec2(f * r, 0.0);
            draw_triangle(tip + vec2(-0.35, -0.1) * h, tip + vec2(0.35, -0.1) * h, tip + vec2(0.0, 0.45) * h, color);
        }
        Icon::Eye | Icon::EyeOff => {
            arc(c + vec2(0.0, h * 0.75), h * 1.1, -PI * 0.82, -PI * 0.18, t, color);
            arc(c - vec2(0.0, h * 0.75), h * 1.1, PI * 0.18, PI * 0.82, t, color);
            if ic == Icon::Eye {
                draw_circle(c.x, c.y, h * 0.3, color);
            } else {
                l(p(-0.8, 0.8), p(0.8, -0.8));
            }
        }
        Icon::Zoom => {
            draw_circle_lines(c.x - h * 0.15, c.y - h * 0.15, h * 0.5, t, color);
            l(p(0.2, 0.2), p(0.8, 0.8));
        }
        Icon::Hand => {
            for i in 0..4 {
                let x = -0.45 + i as f32 * 0.3;
                l(p(x, 0.1), p(x, -0.7 + if i == 0 || i == 3 { 0.2 } else { 0.0 }));
            }
            round_rect(Rect::new(c.x - h * 0.55, c.y, h * 1.1, h * 0.75), h * 0.3, color);
        }
        Icon::CameraView | Icon::Camera => {
            draw_rectangle_lines(c.x - h * 0.8, c.y - h * 0.45, h * 1.1, h * 0.9, t, color);
            draw_triangle(p(0.35, 0.0), p(0.85, -0.45), p(0.85, 0.45), color);
        }
        Icon::Grid => {
            for i in -1..=1 {
                let f = i as f32 * 0.6;
                l(p(f, -0.9), p(f, 0.9));
                l(p(-0.9, f), p(0.9, f));
            }
        }
        Icon::Wire => draw_circle_lines(c.x, c.y, h * 0.75, t, color),
        Icon::Solid => {
            draw_circle(c.x, c.y, h * 0.75, color);
        }
        Icon::Material => {
            draw_circle(c.x, c.y, h * 0.75, color);
            draw_circle(c.x - h * 0.25, c.y - h * 0.25, h * 0.28, Color::new(1., 1., 1., 0.8));
        }
        Icon::Magnet => {
            arc(c + vec2(0.0, h * 0.05), h * 0.6, 0.0, PI, t * 1.6, color);
            l(p(-0.6, 0.05), p(-0.6, -0.7));
            l(p(0.6, 0.05), p(0.6, -0.7));
        }
        Icon::Mesh => {
            draw_triangle_lines(p(0.0, -0.8), p(0.8, 0.6), p(-0.8, 0.6), t, color);
            draw_circle(c.x, c.y - h * 0.8, h * 0.2, color);
            draw_circle(c.x + h * 0.8, c.y + h * 0.6, h * 0.2, color);
            draw_circle(c.x - h * 0.8, c.y + h * 0.6, h * 0.2, color);
        }
        Icon::Light => {
            draw_circle(c.x, c.y - h * 0.15, h * 0.45, color);
            draw_rectangle(c.x - h * 0.22, c.y + h * 0.3, h * 0.44, h * 0.4, color);
        }
        Icon::Empty => {
            l(p(-0.8, 0.0), p(0.8, 0.0));
            l(p(0.0, -0.8), p(0.0, 0.8));
            l(p(-0.5, 0.5), p(0.5, -0.5));
        }
        Icon::Collection => {
            draw_rectangle_lines(c.x - h * 0.75, c.y - h * 0.55, h * 1.5, h * 1.2, t, color);
            draw_rectangle(c.x - h * 0.75, c.y - h * 0.75, h * 0.7, h * 0.3, color);
        }
        Icon::Object => {
            draw_rectangle(c.x - h * 0.6, c.y - h * 0.6, h * 1.2, h * 1.2, color);
        }
        Icon::Sphere => {
            draw_circle(c.x, c.y, h * 0.75, color);
            draw_circle(c.x - h * 0.22, c.y - h * 0.22, h * 0.25, Color::new(1., 1., 1., 0.55));
        }
        Icon::World => {
            draw_circle_lines(c.x, c.y, h * 0.75, t, color);
            l(p(-0.75, 0.0), p(0.75, 0.0));
            draw_ellipse_lines(c.x, c.y, h * 0.32, h * 0.75, 0.0, t, color);
        }
        Icon::Render => {
            draw_rectangle_lines(c.x - h * 0.8, c.y - h * 0.6, h * 1.6, h * 1.2, t, color);
            draw_circle(c.x, c.y, h * 0.3, color);
        }
        Icon::Panel => {
            draw_rectangle_lines(c.x - h * 0.8, c.y - h * 0.7, h * 1.6, h * 1.4, t, color);
            draw_rectangle(c.x + h * 0.2, c.y - h * 0.7, h * 0.6, h * 1.4, color);
        }
        Icon::Trash => {
            l(p(-0.75, -0.55), p(0.75, -0.55));
            l(p(-0.2, -0.75), p(0.2, -0.75));
            draw_rectangle_lines(c.x - h * 0.5, c.y - h * 0.45, h, h * 1.25, t, color);
        }
        Icon::Duplicate => {
            draw_rectangle_lines(c.x - h * 0.75, c.y - h * 0.75, h * 1.0, h * 1.0, t, color);
            draw_rectangle(c.x - h * 0.25, c.y - h * 0.25, h * 1.0, h * 1.0, color);
        }
        Icon::Key => diamond(c, h * 0.7, color),
        Icon::Menu => {
            for i in -1..=1 {
                let y = i as f32 * 0.5;
                l(p(-0.75, y), p(0.75, y));
            }
        }
        Icon::Wrench => {
            l(p(-0.7, 0.7), p(0.25, -0.25));
            draw_circle_lines(c.x + h * 0.4, c.y - h * 0.4, h * 0.38, t, color);
            draw_circle(c.x - h * 0.7, c.y + h * 0.7, t * 1.1, color);
        }
        Icon::Folder => {
            draw_rectangle_lines(c.x - h * 0.85, c.y - h * 0.45, h * 1.7, h * 1.2, t, color);
            l(p(-0.85, -0.45), p(-0.6, -0.75));
            l(p(-0.6, -0.75), p(-0.1, -0.75));
            l(p(-0.1, -0.75), p(0.05, -0.45));
        }
        Icon::Save => {
            draw_rectangle_lines(c.x - h * 0.8, c.y - h * 0.8, h * 1.6, h * 1.6, t, color);
            draw_rectangle(c.x - h * 0.45, c.y - h * 0.8, h * 0.9, h * 0.55, color);
            draw_rectangle_lines(c.x - h * 0.5, c.y + h * 0.1, h, h * 0.7, t, color);
        }
        Icon::Extrude => {
            draw_rectangle_lines(c.x - h * 0.8, c.y + h * 0.1, h * 1.6, h * 0.7, t, color);
            l(p(0.0, 0.1), p(0.0, -0.85));
            draw_triangle(p(0.0, -0.95), p(-0.35, -0.45), p(0.35, -0.45), color);
        }
        Icon::SelVert | Icon::SelEdge | Icon::SelFace => {
            let a = p(-0.7, 0.7);
            let b = p(0.7, 0.7);
            let d = p(0.7, -0.7);
            let e = p(-0.7, -0.7);
            if ic == Icon::SelFace {
                draw_rectangle(e.x, e.y, h * 1.4, h * 1.4, with_alpha(color, 0.55));
            }
            let dim = with_alpha(color, 0.5);
            for (u, v) in [(a, b), (b, d), (d, e), (e, a)] {
                let col = if ic == Icon::SelEdge && u == b { color } else { dim };
                let tt = if ic == Icon::SelEdge && u == b { t * 1.8 } else { t };
                draw_line(u.x, u.y, v.x, v.y, tt, col);
            }
            if ic == Icon::SelVert {
                draw_circle(d.x, d.y, t * 2.2, color);
            }
        }
        Icon::Ai => {
            for (x, y, r) in [(-0.45, -0.3, 0.22), (0.45, -0.3, 0.22), (0.0, 0.5, 0.22)] {
                draw_circle_lines(c.x + x * h, c.y + y * h, r * h, t, color);
            }
            l(p(-0.25, -0.3), p(0.25, -0.3));
            l(p(-0.35, -0.1), p(-0.1, 0.35));
            l(p(0.35, -0.1), p(0.1, 0.35));
        }
    }
}

/// Restricts 2D drawing to `r` (logical pixels); `None` removes the clip.
pub fn clip(r: Option<Rect>) {
    let dpi = screen_dpi_scale();
    let gl = unsafe { get_internal_gl() };
    gl.quad_gl.scissor(r.map(|r| {
        (
            (r.x * dpi).floor() as i32,
            (r.y * dpi).floor() as i32,
            (r.w * dpi).ceil().max(0.0) as i32,
            (r.h * dpi).ceil().max(0.0) as i32,
        )
    }));
}
