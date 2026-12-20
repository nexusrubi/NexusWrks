//! Theme colours, crisp text, rounded shapes and vector icons (Blender-like dark theme).

use macroquad::prelude::*;
use std::f32::consts::{PI, TAU};

pub fn hex(c: u32) -> Color {
    Color::from_rgba((c >> 16) as u8, (c >> 8) as u8, c as u8, 255)
}

/// One colour scheme for the whole interface.
pub struct Palette {
    pub name: &'static str,
    pub gap: u32,
    pub header: u32,
    pub region: u32,
    pub panel: u32,
    pub panel_head: u32,
    pub widget: u32,
    pub widget_hover: u32,
    pub field: u32,
    pub accent: u32,
    pub text: u32,
    pub text_dim: u32,
    pub viewport: u32,
    pub grid: u32,
    pub sel: u32,
    pub active: u32,
    pub key: u32,
    pub row: u32,
    pub row_hover: u32,
    pub outline: u32,
    pub menu: u32,
    pub dark: bool,
}

pub const THEMES: [Palette; 8] = [
    Palette {
        name: "Blender Dark", gap: 0x161616, header: 0x303030, region: 0x2b2b2b, panel: 0x3a3a3a, panel_head: 0x424242, widget: 0x545454,
        widget_hover: 0x656565, field: 0x1d1d1d, accent: 0x4772b3, text: 0xe6e6e6, text_dim: 0x9a9a9a, viewport: 0x3d3d3d, grid: 0x545454,
        sel: 0xf15800, active: 0xffaa40, key: 0xe6c230, row: 0x262626, row_hover: 0x2e2e2e, outline: 0x555555, menu: 0x171717, dark: true,
    },
    Palette {
        name: "Blender Light", gap: 0x9e9e9e, header: 0xb8b8b8, region: 0xc6c6c6, panel: 0xd3d3d3, panel_head: 0xc0c0c0, widget: 0xe6e6e6,
        widget_hover: 0xf2f2f2, field: 0xf5f5f5, accent: 0x5680c2, text: 0x161616, text_dim: 0x4c4c4c, viewport: 0x9b9b9b, grid: 0x7f7f7f,
        sel: 0xe96a00, active: 0xffb34d, key: 0xc89b00, row: 0xbdbdbd, row_hover: 0xcacaca, outline: 0x8a8a8a, menu: 0xe9e9e9, dark: false,
    },
    Palette {
        name: "Midnight", gap: 0x0b0e14, header: 0x161b26, region: 0x121722, panel: 0x1c2333, panel_head: 0x232b3e, widget: 0x2e3850,
        widget_hover: 0x3a4664, field: 0x0d1119, accent: 0x5b7cfa, text: 0xe3e8f5, text_dim: 0x8a94ad, viewport: 0x1b2130, grid: 0x34405a,
        sel: 0xff7a3d, active: 0xffc24d, key: 0xf0cf4a, row: 0x111622, row_hover: 0x1a2130, outline: 0x3a4664, menu: 0x0e121b, dark: true,
    },
    Palette {
        name: "Nexus", gap: 0x050505, header: 0x141414, region: 0x101010, panel: 0x1a1a1a, panel_head: 0x222222, widget: 0x2c2c2c,
        widget_hover: 0x3a3a3a, field: 0x0a0a0a, accent: 0xe8743b, text: 0xf2f2f2, text_dim: 0x8f8f8f, viewport: 0x1e1e1e, grid: 0x3a3a3a,
        sel: 0x3d8bfd, active: 0x7fb5ff, key: 0xe8743b, row: 0x0e0e0e, row_hover: 0x1c1c1c, outline: 0x333333, menu: 0x0c0c0c, dark: true,
    },
    Palette {
        name: "Forest", gap: 0x10140f, header: 0x1e261c, region: 0x192017, panel: 0x232d21, panel_head: 0x2b3729, widget: 0x3a4a37,
        widget_hover: 0x485c44, field: 0x0f140e, accent: 0x5fa34a, text: 0xe5eedf, text_dim: 0x92a08b, viewport: 0x2a3327, grid: 0x45543f,
        sel: 0xf0a030, active: 0xffd166, key: 0xe9c46a, row: 0x161c14, row_hover: 0x1f281d, outline: 0x3f4f3b, menu: 0x121810, dark: true,
    },
    Palette {
        name: "High Contrast", gap: 0x000000, header: 0x101010, region: 0x000000, panel: 0x141414, panel_head: 0x1f1f1f, widget: 0x333333,
        widget_hover: 0x4d4d4d, field: 0x000000, accent: 0x0a84ff, text: 0xffffff, text_dim: 0xd0d0d0, viewport: 0x202020, grid: 0x5a5a5a,
        sel: 0xffcc00, active: 0xffff66, key: 0xffcc00, row: 0x0a0a0a, row_hover: 0x262626, outline: 0xbbbbbb, menu: 0x050505, dark: true,
    },
    // Square, bevelled, pixel-font look inspired by voxel games.
    Palette {
        name: "Blocky", gap: 0x161616, header: 0x3a3a3a, region: 0x2c2c2c, panel: 0x474747, panel_head: 0x575757, widget: 0x6b6b6b,
        widget_hover: 0x868686, field: 0x121212, accent: 0x5b9a35, text: 0xfcfcfc, text_dim: 0xb0b0b0, viewport: 0x34414f, grid: 0x56636f,
        sel: 0xffaa00, active: 0xffff55, key: 0xffcc33, row: 0x242424, row_hover: 0x333333, outline: 0x0c0c0c, menu: 0x1c1c1c, dark: true,
    },
    // Flat greys with a bright blue accent, in the spirit of Roblox Studio's dark theme.
    Palette {
        name: "Studio", gap: 0x1b1b1b, header: 0x353535, region: 0x2e2e2e, panel: 0x2e2e2e, panel_head: 0x383838, widget: 0x3d3d3d,
        widget_hover: 0x4b4b4b, field: 0x232323, accent: 0x0e8ef0, text: 0xeaeaea, text_dim: 0xa8a8a8, viewport: 0x575757, grid: 0x6b6b6b,
        sel: 0x1fa2ff, active: 0x7ccbff, key: 0xffc21a, row: 0x2a2a2a, row_hover: 0x393939, outline: 0x1f1f1f, menu: 0x2b2b2b, dark: true,
    },
];

/// Index of the Studio theme, the default look.
pub const STUDIO: usize = 7;

/// Index of the Blocky (voxel-game) theme.
pub const BLOCKY: usize = 6;

/// True when widgets should be square and bevelled, with the pixel font.
pub fn blocky() -> bool {
    theme_index() == BLOCKY
}

static THEME_IDX: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(STUDIO);

pub fn set_theme(i: usize) {
    THEME_IDX.store(i.min(THEMES.len() - 1), std::sync::atomic::Ordering::Relaxed);
}

pub fn theme_index() -> usize {
    THEME_IDX.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn theme_by_name(n: &str) -> Option<usize> {
    let n = n.to_ascii_lowercase().replace(['_', '-'], " ");
    THEMES.iter().position(|t| t.name.to_ascii_lowercase() == n).or_else(|| match n.as_str() {
        "dark" | "default" | "blender" => Some(0),
        "light" => Some(1),
        "blue" | "night" => Some(2),
        "orange" | "black" => Some(3),
        "green" => Some(4),
        "contrast" | "high" => Some(5),
        "roblox" | "roblox studio" | "zalinius" => Some(STUDIO),
        "minecraft" | "pixel" | "voxel" | "block" | "blocks" => Some(BLOCKY),
        _ => None,
    })
}

fn pal() -> &'static Palette {
    &THEMES[theme_index()]
}

pub struct Theme;
impl Theme {
    pub fn gap() -> Color { hex(pal().gap) }
    pub fn header() -> Color { hex(pal().header) }
    pub fn region() -> Color { hex(pal().region) }
    pub fn panel() -> Color { hex(pal().panel) }
    pub fn panel_head() -> Color { hex(pal().panel_head) }
    pub fn widget() -> Color { hex(pal().widget) }
    pub fn widget_hover() -> Color { hex(pal().widget_hover) }
    pub fn field() -> Color { hex(pal().field) }
    pub fn accent() -> Color { hex(pal().accent) }
    pub fn text() -> Color { hex(pal().text) }
    pub fn text_dim() -> Color { hex(pal().text_dim) }
    pub fn viewport() -> Color { hex(pal().viewport) }
    pub fn grid() -> Color { hex(pal().grid) }
    pub fn sel() -> Color { hex(pal().sel) }
    pub fn active() -> Color { hex(pal().active) }
    pub fn x() -> Color { hex(0xff3352) }
    pub fn y() -> Color { hex(0x8bdc00) }
    pub fn z() -> Color { hex(0x2890ff) }
    pub fn key() -> Color { hex(pal().key) }
    pub fn playhead() -> Color { hex(pal().accent) }
    pub fn menu() -> Color { with_alpha(hex(pal().menu), 0.97) }
    /// List rows / editor backgrounds.
    pub fn row() -> Color { hex(pal().row) }
    pub fn row_hover() -> Color { hex(pal().row_hover) }
    pub fn outline() -> Color { hex(pal().outline) }
    /// Text on accent-coloured widgets.
    pub fn on_accent() -> Color { WHITE }
    pub fn dark() -> bool { pal().dark }
}

/// A rectangle fading from `top` to `bottom`.
pub fn vgradient(r: Rect, top: Color, bottom: Color) {
    if r.h <= 0.0 || r.w <= 0.0 {
        return;
    }
    let v = |x: f32, y: f32, c: Color| Vertex::new(x, y, 0.0, 0.0, 0.0, c);
    let mesh = Mesh {
        vertices: vec![v(r.x, r.y, top), v(r.x + r.w, r.y, top), v(r.x + r.w, r.y + r.h, bottom), v(r.x, r.y + r.h, bottom)],
        indices: vec![0, 1, 2, 0, 2, 3],
        texture: None,
    };
    draw_mesh(&mesh);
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
    /// Pixel font for the Blocky theme. It only has Latin glyphs, so other text keeps `font`.
    pub pixel: Font,
}

impl Fonts {
    pub fn load() -> Self {
        let font = load_ttf_font_from_bytes(include_bytes!("../assets/DejaVuSans.ttf")).expect("font");
        let mut pixel = load_ttf_font_from_bytes(include_bytes!("../assets/Minecraft.ttf")).unwrap_or_else(|_| font.clone());
        pixel.set_filter(FilterMode::Nearest);
        Fonts { font, pixel }
    }

    /// The font for this text: the pixel font in the Blocky theme when it can show every character.
    fn pick(&self, text: &str) -> &Font {
        if blocky() && text.bytes().all(|b| (32..127).contains(&b)) {
            &self.pixel
        } else {
            &self.font
        }
    }

    fn params(&self, text: &str, size: f32, color: Color) -> TextParams<'_> {
        let dpi = screen_dpi_scale().max(1.0);
        TextParams {
            font: Some(self.pick(text)),
            font_size: (size * dpi).round().max(1.0) as u16,
            font_scale: 1.0 / dpi,
            color,
            ..Default::default()
        }
    }

    pub fn width(&self, text: &str, size: f32) -> f32 {
        let dpi = screen_dpi_scale().max(1.0);
        measure_text(text, Some(self.pick(text)), (size * dpi).round().max(1.0) as u16, 1.0 / dpi).width
    }

    /// Draws text vertically centred on `cy`.
    pub fn draw(&self, text: &str, x: f32, cy: f32, size: f32, color: Color) {
        draw_text_ex(text, x.round(), (cy + size * 0.36).round(), self.params(text, size, color));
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
    if blocky() {
        block_rect(r, color);
        return;
    }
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

/// A square block with a light top-left edge and a dark bottom-right edge.
pub fn block_rect(r: Rect, color: Color) {
    draw_rectangle(r.x, r.y, r.w, r.h, color);
    if r.w < 14.0 || r.h < 14.0 || color.a < 0.5 {
        return;
    }
    let e = (r.h.min(r.w) / 14.0).clamp(1.0, 3.0).round();
    let hi = Color::new((color.r + 0.12).min(1.0), (color.g + 0.12).min(1.0), (color.b + 0.12).min(1.0), color.a);
    let lo = Color::new(color.r * 0.62, color.g * 0.62, color.b * 0.62, color.a);
    draw_rectangle(r.x, r.y, r.w, e, hi);
    draw_rectangle(r.x, r.y + e, e, r.h - e, hi);
    draw_rectangle(r.x, r.y + r.h - e, r.w, e, lo);
    draw_rectangle(r.x + r.w - e, r.y, e, r.h - e, lo);
}

pub fn round_rect_outline(r: Rect, rad: f32, t: f32, color: Color) {
    if blocky() {
        draw_rectangle_lines(r.x, r.y, r.w, r.h, t.max(1.0) * 2.0, color);
        return;
    }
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
    BrushDraw,
    BrushInflate,
    BrushSmooth,
    BrushGrab,
    BrushFlatten,
    BrushPinch,
    Paint,
    Eraser,
    Fill,
    Graph,
    Palette,
    Sculpt,
    Minus,
    Mirror,
    Bone,
    Physics,
    Stop,
    Sparkle,
    Sound,
    People,
    List,
    Sliders,
    Tools,
    Persp,
    Frame,
    Layers,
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
        Icon::List => {
            for i in -1..=1 {
                let y = i as f32 * 0.55;
                draw_circle(c.x - h * 0.7, c.y + y * h, t * 0.9, color);
                l(p(-0.35, y), p(0.8, y));
            }
        }
        Icon::Sliders => {
            for (i, k) in [(-0.6f32, 0.3f32), (0.0, -0.4), (0.6, 0.2)] {
                l(p(i, -0.85), p(i, 0.85));
                draw_rectangle(c.x + i * h - h * 0.22, c.y + k * h - h * 0.12, h * 0.44, h * 0.24, color);
            }
        }
        Icon::Tools => {
            // A pen-like diamond.
            let q = [p(0.0, -0.85), p(0.7, -0.15), p(0.0, 0.85), p(-0.7, -0.15)];
            for i in 0..4 {
                l(q[i], q[(i + 1) % 4]);
            }
            l(p(-0.7, -0.15), p(0.7, -0.15));
        }
        Icon::Persp => {
            let q = [p(-0.45, -0.6), p(0.45, -0.6), p(0.85, 0.6), p(-0.85, 0.6)];
            for i in 0..4 {
                l(q[i], q[(i + 1) % 4]);
            }
        }
        Icon::Frame => {
            let k = 0.35;
            for (sx, sy) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                l(p(sx * 0.8, sy * 0.8), p(sx * (0.8 - k), sy * 0.8));
                l(p(sx * 0.8, sy * 0.8), p(sx * 0.8, sy * (0.8 - k)));
            }
            draw_circle_lines(c.x, c.y, h * 0.22, t, color);
        }
        Icon::Layers => {
            for (i, y) in [-0.35f32, 0.0, 0.35].iter().enumerate() {
                let q = [p(-0.8, *y), p(0.0, y - 0.35), p(0.8, *y), p(0.0, y + 0.35)];
                if i == 0 {
                    for j in 0..4 {
                        l(q[j], q[(j + 1) % 4]);
                    }
                } else {
                    l(q[0], q[3]);
                    l(q[3], q[2]);
                }
            }
        }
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
        Icon::BrushDraw => {
            // A bump rising from a surface
            l(p(-0.9, 0.6), p(-0.45, 0.6));
            l(p(0.45, 0.6), p(0.9, 0.6));
            arc(p(0.0, 0.6), h * 0.45, PI, TAU, t, color);
            draw_circle(c.x, c.y - h * 0.55, h * 0.16, color);
        }
        Icon::BrushInflate => {
            draw_circle_lines(c.x, c.y, h * 0.45, t, color);
            for a in [0.0f32, 0.5, 1.0, 1.5] {
                let d = vec2((a * PI).cos(), (a * PI).sin());
                l(c + d * h * 0.62, c + d * h * 0.92);
            }
        }
        Icon::BrushSmooth => {
            for k in 0..3 {
                let y = -0.45 + k as f32 * 0.45;
                let mut prev = p(-0.85, y);
                for i in 1..=8 {
                    let x = -0.85 + i as f32 * 0.2125;
                    let q = p(x, y + (x * 4.0).sin() * 0.12);
                    l(prev, q);
                    prev = q;
                }
            }
        }
        Icon::BrushGrab => {
            draw_circle_lines(c.x - h * 0.15, c.y + h * 0.15, h * 0.45, t, color);
            l(p(0.1, -0.1), p(0.8, -0.8));
            draw_triangle(p(0.9, -0.9), p(0.35, -0.8), p(0.8, -0.35), color);
        }
        Icon::BrushFlatten => {
            l(p(-0.85, 0.2), p(0.85, 0.2));
            draw_rectangle(c.x - h * 0.6, c.y - h * 0.65, h * 1.2, h * 0.35, color);
            l(p(0.0, -0.3), p(0.0, 0.05));
            draw_triangle(p(0.0, 0.15), p(-0.2, -0.1), p(0.2, -0.1), color);
        }
        Icon::BrushPinch => {
            for sx in [-1.0f32, 1.0] {
                l(p(0.85 * sx, 0.0), p(0.2 * sx, 0.0));
                draw_triangle(p(0.1 * sx, 0.0), p(0.35 * sx, -0.22), p(0.35 * sx, 0.22), color);
            }
            l(p(0.0, -0.8), p(0.0, 0.8));
        }
        Icon::Paint | Icon::Sculpt => {
            // Brush: handle + tip
            l(p(0.75, -0.75), p(-0.1, 0.1));
            draw_triangle(p(-0.25, -0.05), p(0.05, 0.25), p(-0.75, 0.75), color);
            if ic == Icon::Sculpt {
                draw_circle_lines(c.x + h * 0.4, c.y + h * 0.45, h * 0.3, t, color);
            }
        }
        Icon::Bone => {
            // Octahedral bone, diagonal.
            let hd = p(-0.7, 0.7);
            let tl = p(0.75, -0.75);
            let a = p(-0.05, 0.45);
            let b = p(-0.45, 0.05);
            l(hd, a);
            l(hd, b);
            l(a, tl);
            l(b, tl);
            draw_circle(hd.x, hd.y, t * 1.4, color);
        }
        Icon::Physics => {
            // A ball bouncing off the ground.
            draw_circle(c.x + h * 0.25, c.y - h * 0.3, h * 0.42, color);
            l(p(-0.9, 0.85), p(0.9, 0.85));
            l(p(-0.75, -0.75), p(-0.45, -0.45));
            l(p(-0.85, -0.2), p(-0.45, -0.2));
            l(p(-0.6, 0.45), p(-0.25, 0.15));
        }
        Icon::Stop => draw_rectangle(c.x - h * 0.6, c.y - h * 0.6, h * 1.2, h * 1.2, color),
        Icon::Sparkle => {
            let star = |cx: f32, cy: f32, r: f32| {
                let q = |x: f32, y: f32| vec2(c.x + (cx + x) * h, c.y + (cy + y) * h);
                draw_triangle(q(0.0, -r), q(r * 0.28, 0.0), q(-r * 0.28, 0.0), color);
                draw_triangle(q(0.0, r), q(r * 0.28, 0.0), q(-r * 0.28, 0.0), color);
                draw_triangle(q(-r, 0.0), q(0.0, r * 0.28), q(0.0, -r * 0.28), color);
                draw_triangle(q(r, 0.0), q(0.0, r * 0.28), q(0.0, -r * 0.28), color);
            };
            star(-0.2, 0.15, 0.75);
            star(0.55, -0.55, 0.38);
        }
        Icon::Sound => {
            draw_rectangle(c.x - h * 0.85, c.y - h * 0.28, h * 0.4, h * 0.56, color);
            draw_triangle(p(-0.5, -0.28), p(-0.5, 0.28), p(0.05, -0.75), color);
            draw_triangle(p(-0.5, 0.28), p(0.05, 0.75), p(0.05, -0.75), color);
            arc(p(0.0, 0.0), h * 0.45, -0.8, 0.8, t, color);
            arc(p(0.0, 0.0), h * 0.8, -0.8, 0.8, t, color);
        }
        Icon::Minus => {
            draw_circle_lines(c.x, c.y, h * 0.8, t, color);
            l(p(-0.45, 0.0), p(0.45, 0.0));
        }
        Icon::Mirror => {
            // Dashed mirror plane with a triangle on each side.
            for i in 0..4 {
                let y0 = -0.9 + i as f32 * 0.5;
                l(p(0.0, y0), p(0.0, y0 + 0.28));
            }
            draw_triangle(p(-0.2, -0.55), p(-0.2, 0.55), p(-0.85, 0.55), color);
            draw_triangle_lines(p(0.2, -0.55), p(0.2, 0.55), p(0.85, 0.55), t, color);
        }
        Icon::Eraser => {
            let a = p(-0.2, -0.75);
            let b = p(0.75, 0.2);
            let d = p(0.2, 0.75);
            let e = p(-0.75, -0.2);
            l(a, b);
            l(b, d);
            l(d, e);
            l(e, a);
            draw_triangle(e, p(0.0, 0.55), d, color);
            l(p(-0.5, 0.8), p(0.85, 0.8));
        }
        Icon::Fill => {
            let pts = [p(-0.55, -0.25), p(0.15, -0.8), p(0.7, -0.2), p(0.0, 0.45)];
            for i in 0..4 {
                l(pts[i], pts[(i + 1) % 4]);
            }
            draw_circle(c.x + h * 0.6, c.y + h * 0.5, h * 0.2, color);
            draw_triangle(p(0.6, 0.05), p(0.42, 0.45), p(0.78, 0.45), color);
        }
        Icon::Graph => {
            l(p(-0.85, 0.85), p(-0.85, -0.85));
            l(p(-0.85, 0.85), p(0.85, 0.85));
            let mut prev = p(-0.75, 0.6);
            for i in 1..=10 {
                let x = -0.75 + i as f32 * 0.155;
                let y = 0.6 - ((x + 0.75) / 1.55 * PI).sin() * 1.1;
                let q = p(x, y.max(-0.85));
                l(prev, q);
                prev = q;
            }
        }
        Icon::Palette => {
            draw_circle_lines(c.x, c.y, h * 0.8, t, color);
            for (x, y) in [(-0.35, -0.35), (0.15, -0.5), (0.45, -0.1), (-0.45, 0.15)] {
                draw_circle(c.x + x * h, c.y + y * h, h * 0.14, color);
            }
            draw_circle(c.x + h * 0.2, c.y + h * 0.4, h * 0.18, color);
        }
        Icon::Ai => {
            for (x, y, r) in [(-0.45, -0.3, 0.22), (0.45, -0.3, 0.22), (0.0, 0.5, 0.22)] {
                draw_circle_lines(c.x + x * h, c.y + y * h, r * h, t, color);
            }
            l(p(-0.25, -0.3), p(0.25, -0.3));
            l(p(-0.35, -0.1), p(-0.1, 0.35));
            l(p(0.35, -0.1), p(0.1, 0.35));
        }
        Icon::People => {
            // Two people: heads and shoulders.
            let dim = Color::new(color.r, color.g, color.b, color.a * 0.75);
            draw_circle(c.x + 0.38 * h, c.y - 0.38 * h, 0.27 * h, dim);
            draw_circle(c.x + 0.38 * h, c.y + 0.62 * h, 0.5 * h, dim);
            draw_circle(c.x - 0.25 * h, c.y - 0.3 * h, 0.33 * h, color);
            draw_circle(c.x - 0.25 * h, c.y + 0.78 * h, 0.62 * h, color);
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
