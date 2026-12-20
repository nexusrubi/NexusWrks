//! UI Creator: game screens (menus, shops, HUDs, pop-ups, loading screens) for Roblox.
//! Elements are laid out in scale units (0..1 of their parent), so a screen fits every
//! device. Each element can have an entrance, an idle loop, a hover and a click
//! animation, an animated background (stars, snow, particles, gradients...) and a
//! button action (open / close / toggle another frame).
//!
//! Beyond what Roblox has built in: 3-colour, text and border gradients, slanted
//! (parallelogram) frames, 3D tilt / flip animations, parallax depth layers,
//! staggered children, text outlines with any colour and size, and more fonts.
//!
//! Export: a .rbxm (or .rbxmx) ScreenGui with real Frames, TextLabels, TextButtons, ImageLabels,
//! UICorner, UIStroke, UIGradient and layouts, plus one LocalScript ("NexusUI") that
//! plays every animation with the same maths the editor preview uses. In Studio:
//! right-click StarterGui > Insert from File.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fmt::Write as _;

// ------------------------------------------------------------------ choices

pub const KINDS: [&str; 8] = ["Frame", "Text", "Button", "Image", "Icon", "Scroll", "Bar", "Input"];
pub const ENTER: [&str; 14] = ["None", "Fade", "Slide Up", "Slide Down", "Slide Left", "Slide Right", "Pop", "Spin In", "Bounce", "Typewriter", "Zoom", "Flip In", "Elastic", "Drop In"];
pub const IDLE: [&str; 16] = ["None", "Pulse", "Float", "Spin", "Wiggle", "Glow", "Rainbow", "Shine", "Blink", "Heartbeat", "Swing", "Loading", "Shake", "Breathe", "3D Flip", "3D Sway"];
pub const HOVER: [&str; 8] = ["None", "Grow", "Shrink", "Lift", "Brighten", "Tilt", "3D Tilt", "Glow"];
pub const CLICK: [&str; 8] = ["None", "Press", "Ripple", "Shake", "Spin", "Jelly", "Flash", "Pop"];
pub const BG: [&str; 11] = ["None", "Gradient Scroll", "Gradient Spin", "Particles", "Stars", "Snow", "Bubbles", "Confetti", "Stripes", "Waves", "Grid"];
pub const ACTIONS: [&str; 5] = ["None", "Open", "Close", "Toggle", "Close Parent"];
pub const LAYOUTS: [&str; 4] = ["Free", "List Down", "List Across", "Grid"];
pub const ALIGN: [&str; 3] = ["Center", "Left", "Right"];
/// (shown name, Roblox font family file, weight)
pub const FONTS: [(&str, &str, u32); 18] = [
    ("Gotham", "GothamSSm", 700),
    ("Fredoka", "FredokaOne", 400),
    ("Luckiest Guy", "LuckiestGuy", 400),
    ("Bangers", "Bangers", 400),
    ("Arcade", "PressStart2P", 400),
    ("Roboto", "Roboto", 400),
    ("Roboto Mono", "RobotoMono", 400),
    ("Merriweather", "Merriweather", 700),
    ("Creepster", "Creepster", 400),
    ("Source Sans", "SourceSansPro", 700),
    ("Oswald", "Oswald", 400),
    ("Michroma", "Michroma", 400),
    ("Marker", "PermanentMarker", 400),
    ("Titillium", "TitilliumWeb", 400),
    ("Nunito", "Nunito", 400),
    ("Amatic", "AmaticSC", 400),
    ("Typewriter", "SpecialElite", 400),
    ("Denk One", "DenkOne", 400),
];
/// (name, what Roblox shows: an emoji, no upload needed, natural colour for the preview)
pub const ICONS: [(&str, &str, u32); 24] = [
    ("Star", "⭐", 0xffc93c),
    ("Heart", "❤️", 0xff3b5c),
    ("Coin", "🪙", 0xf5b301),
    ("Gem", "💎", 0x4fc3ff),
    ("Settings", "⚙️", 0xb0b8c4),
    ("Home", "🏠", 0xff8a3d),
    ("Play", "▶️", 0x2f9bff),
    ("Close", "❌", 0xff3b3b),
    ("Check", "✅", 0x2bd46a),
    ("Lock", "🔒", 0xf5b301),
    ("Trophy", "🏆", 0xffc21a),
    ("Shop", "🛒", 0x7aa7ff),
    ("Gift", "🎁", 0xff4d8d),
    ("Lightning", "⚡", 0xffd43b),
    ("Fire", "🔥", 0xff6a1a),
    ("Shield", "🛡️", 0x6c8cff),
    ("Sword", "⚔️", 0xc8d2dc),
    ("Sound", "🔊", 0x9aa7b8),
    ("Bell", "🔔", 0xffc21a),
    ("Player", "👤", 0x6f7f95),
    ("Crown", "👑", 0xffc21a),
    ("Skull", "💀", 0xe8e8e8),
    ("Clock", "⏰", 0xff5d5d),
    ("Info", "ℹ️", 0x3d8bfd),
];
/// Screen shapes for the preview (width / height).
pub const DEVICES: [(&str, f32); 3] = [("Phone", 19.5 / 9.0), ("Tablet", 4.0 / 3.0), ("PC", 16.0 / 9.0)];

fn key(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase()
}

/// Finds a choice by name ("slide_up", "Slide Up", "slideup" all work).
pub fn parse_opt(list: &[&str], s: &str) -> Option<u8> {
    let k = key(s);
    list.iter().position(|o| key(o) == k).map(|i| i as u8)
}

// ------------------------------------------------------------------ data

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Default)]
pub enum Kind {
    #[default]
    Frame,
    Text,
    Button,
    Image,
    Icon,
    Scroll,
    Bar,
    /// A text box players type into (TextBox).
    Input,
}

impl Kind {
    pub fn from_index(i: usize) -> Kind {
        [Kind::Frame, Kind::Text, Kind::Button, Kind::Image, Kind::Icon, Kind::Scroll, Kind::Bar, Kind::Input][i.min(7)]
    }
    pub fn index(self) -> usize {
        self as usize
    }
    pub fn parse(s: &str) -> Option<Kind> {
        let k = key(s);
        Some(match k.as_str() {
            "frame" | "panel" | "window" | "container" => Kind::Frame,
            "text" | "label" | "textlabel" | "title" => Kind::Text,
            "button" | "textbutton" | "btn" => Kind::Button,
            "image" | "imagelabel" | "picture" => Kind::Image,
            "icon" | "emoji" => Kind::Icon,
            "scroll" | "scrollingframe" | "list" => Kind::Scroll,
            "bar" | "progress" | "progressbar" | "healthbar" => Kind::Bar,
            "input" | "textbox" | "box" | "entry" | "typebox" | "search" => Kind::Input,
            _ => return None,
        })
    }
    pub fn has_text(self) -> bool {
        matches!(self, Kind::Text | Kind::Button | Kind::Input)
    }
    /// Can be drawn slanted (a parallelogram).
    pub fn can_slant(self) -> bool {
        matches!(self, Kind::Frame | Kind::Text | Kind::Button)
    }
    pub fn container(self) -> bool {
        matches!(self, Kind::Frame | Kind::Scroll | Kind::Button)
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct El {
    pub id: u32,
    /// 0 = the screen itself.
    pub parent: u32,
    pub name: String,
    pub kind: Kind,
    /// Centre, in parent scale (0..1).
    pub pos: [f32; 2],
    /// Size, in parent scale.
    pub size: [f32; 2],
    /// Width / height kept on every screen (0 = stretch with the screen).
    pub aspect: f32,
    pub rot: f32,
    pub fill: [f32; 4],
    pub fill2: [f32; 4],
    pub gradient: bool,
    pub grad_rot: f32,
    /// Corner radius, 0..0.5 of the short side (0.5 = pill / circle).
    pub corner: f32,
    pub stroke: f32,
    pub stroke_col: [f32; 4],
    pub text: String,
    pub text_col: [f32; 4],
    pub font: u8,
    pub outline: bool,
    pub align: u8,
    pub icon: u8,
    /// rbxassetid://... for Image elements.
    pub image: String,
    /// Bars: how full (0..1).
    pub value: f32,
    pub layout: u8,
    pub enter: u8,
    pub idle: u8,
    pub hover: u8,
    pub click: u8,
    pub speed: f32,
    pub delay: f32,
    pub bg: u8,
    pub bg_col: [f32; 4],
    pub action: u8,
    pub target: String,
    pub visible: bool,
    /// Third gradient colour (Color, Color 2, Color 3).
    pub grad3: bool,
    pub fill3: [f32; 4],
    /// Text coloured top to bottom from text_col to text_col2.
    pub text_grad: bool,
    pub text_col2: [f32; 4],
    /// Border coloured from stroke_col to stroke_col2.
    pub stroke_grad: bool,
    pub stroke_col2: [f32; 4],
    pub outline_col: [f32; 4],
    /// Text outline thickness in px.
    pub outline_w: f32,
    /// Slanted sides in degrees (-45..45); 0 = straight.
    pub slant: f32,
    /// Moves against the pointer by this many px (depth / parallax layers).
    pub parallax: f32,
    /// Each child's animations start this many seconds after the previous one.
    pub stagger: f32,
    pub bold: bool,
    pub italic: bool,
}

impl Default for El {
    fn default() -> Self {
        El {
            id: 0,
            parent: 0,
            name: "Frame".into(),
            kind: Kind::Frame,
            pos: [0.5, 0.5],
            size: [0.3, 0.3],
            aspect: 0.0,
            rot: 0.0,
            fill: [0.13, 0.14, 0.19, 1.0],
            fill2: [0.3, 0.2, 0.6, 1.0],
            gradient: false,
            grad_rot: 90.0,
            corner: 0.12,
            stroke: 0.0,
            stroke_col: [1.0, 1.0, 1.0, 1.0],
            text: String::new(),
            text_col: [1.0, 1.0, 1.0, 1.0],
            font: 0,
            outline: false,
            align: 0,
            icon: 0,
            image: String::new(),
            value: 0.6,
            layout: 0,
            enter: 0,
            idle: 0,
            hover: 0,
            click: 0,
            speed: 1.0,
            delay: 0.0,
            bg: 0,
            bg_col: [1.0, 1.0, 1.0, 1.0],
            action: 0,
            target: String::new(),
            visible: true,
            grad3: false,
            fill3: [1.0, 0.45, 0.2, 1.0],
            text_grad: false,
            text_col2: [1.0, 0.8, 0.2, 1.0],
            stroke_grad: false,
            stroke_col2: [0.3, 0.6, 1.0, 1.0],
            outline_col: [0.0, 0.0, 0.0, 1.0],
            outline_w: 2.0,
            slant: 0.0,
            parallax: 0.0,
            stagger: 0.0,
            bold: false,
            italic: false,
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Doc {
    pub name: String,
    pub els: Vec<El>,
    pub next_id: u32,
}

impl Default for Doc {
    fn default() -> Self {
        Doc { name: "MyUI".into(), els: Vec::new(), next_id: 1 }
    }
}

pub fn rgb(c: u32) -> [f32; 4] {
    [((c >> 16) & 255) as f32 / 255.0, ((c >> 8) & 255) as f32 / 255.0, (c & 255) as f32 / 255.0, 1.0]
}

impl Doc {
    pub fn find(&self, id: u32) -> Option<usize> {
        self.els.iter().position(|e| e.id == id)
    }
    pub fn by_name(&self, n: &str) -> Option<usize> {
        self.els.iter().position(|e| e.name == n).or_else(|| self.els.iter().position(|e| e.name.eq_ignore_ascii_case(n)))
    }
    pub fn children(&self, id: u32) -> Vec<usize> {
        (0..self.els.len()).filter(|&i| self.els[i].parent == id).collect()
    }
    pub fn unique_name(&self, base: &str) -> String {
        if !self.els.iter().any(|e| e.name == base) {
            return base.to_string();
        }
        let stem = base.trim_end_matches(|c: char| c.is_ascii_digit());
        (2..).map(|k| format!("{stem}{k}")).find(|n| !self.els.iter().any(|e| &e.name == n)).unwrap()
    }

    /// Adds an element with good defaults for its kind. Returns its index.
    pub fn add(&mut self, kind: Kind, parent: u32, name: Option<&str>) -> usize {
        let mut e = El { id: self.next_id, parent, kind, ..Default::default() };
        self.next_id += 1;
        match kind {
            Kind::Frame => {
                e.size = [0.4, 0.5];
            }
            Kind::Text => {
                e.size = [0.4, 0.1];
                e.text = "Title".into();
                e.fill[3] = 0.0;
                e.font = 2;
                e.outline = true;
            }
            Kind::Button => {
                e.size = [0.22, 0.11];
                e.text = "PLAY".into();
                e.fill = rgb(0x2f9bff);
                e.corner = 0.25;
                e.stroke = 2.5;
                e.stroke_col = rgb(0x1a5fb4);
                e.font = 2;
                e.hover = 1;
                e.click = 1;
            }
            Kind::Image => {
                e.size = [0.18, 0.18];
                e.aspect = 1.0;
                e.fill = rgb(0x6b6f78);
            }
            Kind::Icon => {
                e.size = [0.08, 0.14];
                e.aspect = 1.0;
                e.fill[3] = 0.0;
            }
            Kind::Scroll => {
                e.size = [0.5, 0.6];
                e.layout = 1;
            }
            Kind::Bar => {
                e.size = [0.3, 0.05];
                e.fill = rgb(0x2a2a2a);
                e.fill2 = rgb(0x2bd46a);
                e.corner = 0.5;
            }
            Kind::Input => {
                e.size = [0.36, 0.09];
                e.text = "Type here...".into();
                e.fill = rgb(0x1e2230);
                e.corner = 0.25;
                e.stroke = 2.0;
                e.stroke_col = rgb(0x3d8bfd);
                e.text_col = rgb(0xd8deea);
                e.align = 1;
            }
        }
        e.name = self.unique_name(name.unwrap_or(KINDS[kind.index()]));
        self.els.push(e);
        self.els.len() - 1
    }

    /// Deletes an element and everything inside it.
    pub fn delete(&mut self, id: u32) {
        let mut gone = vec![id];
        let mut k = 0;
        while k < gone.len() {
            let p = gone[k];
            gone.extend(self.els.iter().filter(|e| e.parent == p).map(|e| e.id));
            k += 1;
        }
        self.els.retain(|e| !gone.contains(&e.id));
    }

    /// Copies an element (and its children) beside the original.
    pub fn duplicate(&mut self, id: u32) -> Option<usize> {
        let i = self.find(id)?;
        let mut map = std::collections::HashMap::new();
        let mut order = vec![id];
        let mut k = 0;
        while k < order.len() {
            let p = order[k];
            order.extend(self.els.iter().filter(|e| e.parent == p).map(|e| e.id));
            k += 1;
        }
        let mut first = None;
        for old in order {
            let src = self.els[self.find(old)?].clone();
            let mut e = src.clone();
            e.id = self.next_id;
            self.next_id += 1;
            map.insert(old, e.id);
            if old == id {
                e.name = self.unique_name(&src.name);
                e.pos[0] = (e.pos[0] + 0.04).min(1.0);
                e.pos[1] = (e.pos[1] + 0.04).min(1.0);
            } else {
                e.parent = map[&src.parent];
            }
            self.els.push(e);
            if first.is_none() {
                first = Some(self.els.len() - 1);
            }
        }
        let _ = i;
        first
    }

    /// Is `a` inside `b` (at any depth)?
    pub fn inside(&self, mut a: u32, b: u32) -> bool {
        while a != 0 {
            if a == b {
                return true;
            }
            a = self.find(a).map_or(0, |i| self.els[i].parent);
        }
        false
    }

    pub fn depth(&self, id: u32) -> usize {
        let mut d = 0;
        let mut p = self.find(id).map_or(0, |i| self.els[i].parent);
        while p != 0 && d < 32 {
            d += 1;
            p = self.find(p).map_or(0, |i| self.els[i].parent);
        }
        d
    }

    /// Elements in drawing order (parents before children, siblings in list order).
    pub fn draw_order(&self) -> Vec<usize> {
        let mut out = Vec::new();
        fn walk(d: &Doc, p: u32, out: &mut Vec<usize>, depth: usize) {
            if depth > 32 {
                return;
            }
            for c in d.children(p) {
                out.push(c);
                walk(d, d.els[c].id, out, depth + 1);
            }
        }
        walk(self, 0, &mut out, 0);
        out
    }
}

// ------------------------------------------------------------------ JSON (AI)

fn col(v: &Value) -> Option<[f32; 4]> {
    if let Some(s) = v.as_str() {
        let h = s.trim_start_matches('#');
        let n = u32::from_str_radix(h, 16).ok()?;
        return Some(if h.len() == 3 { rgb(((n >> 8) & 15) * 0x110000 + ((n >> 4) & 15) * 0x1100 + (n & 15) * 0x11) } else { rgb(n) });
    }
    let a = v.as_array()?;
    let f: Vec<f32> = a.iter().filter_map(|x| x.as_f64().map(|x| x as f32)).collect();
    if f.len() < 3 {
        return None;
    }
    let big = f.iter().any(|x| *x > 1.0);
    let k = if big { 255.0 } else { 1.0 };
    Some([f[0] / k, f[1] / k, f[2] / k, f.get(3).map_or(1.0, |a| if big && *a > 1.0 { a / 255.0 } else { *a })])
}

fn v2(v: &Value) -> Option<[f32; 2]> {
    let a = v.as_array()?;
    Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32])
}

/// Sets an element's properties from an AI command. Unknown keys are ignored.
pub fn apply_json(doc: &mut Doc, i: usize, c: &Value) -> Result<(), String> {
    let get = |k: &str| c.get(k);
    let num = |k: &str| c.get(k).and_then(|v| v.as_f64()).map(|v| v as f32);
    let mut e = doc.els[i].clone();
    if let Some(n) = get("rename").and_then(|v| v.as_str()) {
        e.name = doc.unique_name(n);
    }
    if let Some(p) = get("position").or(get("pos")).and_then(v2) {
        e.pos = p;
    }
    if let Some(p) = get("size").and_then(v2) {
        e.size = p;
    }
    if let Some(v) = num("aspect") {
        e.aspect = v.max(0.0);
    }
    if get("square").and_then(|v| v.as_bool()) == Some(true) {
        e.aspect = 1.0;
    }
    if let Some(v) = num("rotation") {
        e.rot = v;
    }
    if let Some(v) = get("color").or(get("fill")).and_then(col) {
        e.fill = v;
    }
    if let Some(v) = get("color2").or(get("gradient_color")).and_then(col) {
        e.fill2 = v;
        e.gradient = e.kind != Kind::Bar;
    }
    if let Some(v) = get("gradient").and_then(|v| v.as_bool()) {
        e.gradient = v;
    }
    if let Some(v) = num("gradient_rotation") {
        e.grad_rot = v;
    }
    if let Some(v) = num("transparency") {
        e.fill[3] = 1.0 - v.clamp(0.0, 1.0);
    }
    if let Some(v) = num("corner") {
        e.corner = if v > 0.5 { (v / 100.0).min(0.5) } else { v.max(0.0) };
    }
    if let Some(v) = num("stroke") {
        e.stroke = v.clamp(0.0, 20.0);
    }
    if let Some(v) = get("stroke_color").and_then(col) {
        e.stroke_col = v;
        if e.stroke == 0.0 {
            e.stroke = 2.0;
        }
    }
    if let Some(v) = get("text").and_then(|v| v.as_str()) {
        e.text = v.to_string();
    }
    if let Some(v) = get("text_color").and_then(col) {
        e.text_col = v;
    }
    if let Some(v) = get("font").and_then(|v| v.as_str()) {
        e.font = FONTS.iter().position(|f| key(f.0) == key(v) || key(f.1) == key(v)).ok_or(format!("font \"{v}\": use {}", FONTS.iter().map(|f| f.0).collect::<Vec<_>>().join(", ")))? as u8;
    }
    if let Some(v) = get("outline").and_then(|v| v.as_bool()) {
        e.outline = v;
    }
    if let Some(v) = get("align").and_then(|v| v.as_str()) {
        e.align = parse_opt(&ALIGN, v).unwrap_or(0);
    }
    if let Some(v) = get("icon").and_then(|v| v.as_str()) {
        e.icon = ICONS.iter().position(|ic| key(ic.0) == key(v) || ic.1 == v).ok_or(format!("icon \"{v}\": use {}", ICONS.iter().map(|f| f.0).collect::<Vec<_>>().join(", ")))? as u8;
    }
    if let Some(v) = get("image").and_then(|v| v.as_str()) {
        e.image = if v.chars().all(|c| c.is_ascii_digit()) { format!("rbxassetid://{v}") } else { v.to_string() };
    }
    if let Some(v) = num("value") {
        e.value = v.clamp(0.0, 1.0);
    }
    for (k, list, slot) in [("layout", &LAYOUTS[..], &mut e.layout), ("enter", &ENTER, &mut e.enter), ("idle", &IDLE, &mut e.idle), ("hover", &HOVER, &mut e.hover), ("click", &CLICK, &mut e.click), ("background", &BG, &mut e.bg), ("on_click", &ACTIONS, &mut e.action)] {
        if let Some(v) = c.get(k).and_then(|v| v.as_str()) {
            *slot = parse_opt(list, v).ok_or(format!("{k} \"{v}\": use {}", list.join(", ")))?;
        }
    }
    if let Some(v) = get("background_color").or(get("effect_color")).and_then(col) {
        e.bg_col = v;
    }
    if let Some(v) = num("speed") {
        e.speed = v.clamp(0.1, 10.0);
    }
    if let Some(v) = num("delay") {
        e.delay = v.clamp(0.0, 30.0);
    }
    if let Some(v) = get("target").and_then(|v| v.as_str()) {
        e.target = v.to_string();
        if e.action == 0 {
            e.action = 3;
        }
    }
    if let Some(v) = get("visible").and_then(|v| v.as_bool()) {
        e.visible = v;
    }
    if let Some(v) = get("color3").or(get("gradient_color3")).and_then(col) {
        e.fill3 = v;
        e.grad3 = true;
        e.gradient = e.kind != Kind::Bar;
    }
    if let Some(v) = get("three_colors").and_then(|v| v.as_bool()) {
        e.grad3 = v;
    }
    if let Some(v) = get("text_color2").or(get("text_gradient_color")).and_then(col) {
        e.text_col2 = v;
        e.text_grad = true;
    }
    if let Some(v) = get("text_gradient").and_then(|v| v.as_bool()) {
        e.text_grad = v;
    }
    if let Some(v) = get("stroke_color2").or(get("border_gradient_color")).and_then(col) {
        e.stroke_col2 = v;
        e.stroke_grad = true;
        if e.stroke == 0.0 {
            e.stroke = 2.0;
        }
    }
    if let Some(v) = get("stroke_gradient").and_then(|v| v.as_bool()) {
        e.stroke_grad = v;
    }
    if let Some(v) = get("outline_color").and_then(col) {
        e.outline_col = v;
        e.outline = true;
    }
    if let Some(v) = num("outline_thickness").or(num("outline_width")) {
        e.outline_w = v.clamp(0.5, 12.0);
        e.outline = true;
    }
    if let Some(v) = num("slant").or(num("skew")) {
        e.slant = v.clamp(-45.0, 45.0);
    }
    if let Some(v) = num("parallax").or(num("depth")) {
        e.parallax = v.clamp(-80.0, 80.0);
    }
    if let Some(v) = num("stagger") {
        e.stagger = v.clamp(0.0, 5.0);
    }
    if let Some(v) = get("bold").and_then(|v| v.as_bool()) {
        e.bold = v;
    }
    if let Some(v) = get("italic").and_then(|v| v.as_bool()) {
        e.italic = v;
    }
    if let Some(p) = get("parent").or(get("inside")) {
        e.parent = match p.as_str() {
            None | Some("") | Some("screen") | Some("Screen") => 0,
            Some(n) => {
                let pi = doc.by_name(n).ok_or(format!("no element named \"{n}\" to put it inside"))?;
                let pid = doc.els[pi].id;
                if pid == e.id || doc.inside(pid, e.id) {
                    return Err("an element can't go inside itself".into());
                }
                pid
            }
        };
    }
    doc.els[i] = e;
    Ok(())
}

pub fn el_json(d: &Doc, e: &El) -> Value {
    let parent = d.find(e.parent).map(|p| d.els[p].name.clone()).unwrap_or_else(|| "screen".into());
    let mut v = json!({"name": e.name, "kind": KINDS[e.kind.index()], "parent": parent, "position": e.pos, "size": e.size});
    if e.kind.has_text() {
        v["text"] = json!(e.text);
    }
    if e.kind == Kind::Icon {
        v["icon"] = json!(ICONS[e.icon as usize % ICONS.len()].0);
    }
    for (k, list, val) in [("enter", &ENTER[..], e.enter), ("idle", &IDLE, e.idle), ("hover", &HOVER, e.hover), ("click", &CLICK, e.click), ("background", &BG, e.bg), ("on_click", &ACTIONS, e.action), ("layout", &LAYOUTS, e.layout)] {
        if val != 0 {
            v[k] = json!(list[val as usize % list.len()]);
        }
    }
    if !e.target.is_empty() {
        v["target"] = json!(e.target);
    }
    if !e.visible {
        v["visible"] = json!(false);
    }
    for (k, val) in [("slant", e.slant), ("parallax", e.parallax), ("stagger", e.stagger)] {
        if val != 0.0 {
            v[k] = json!(val);
        }
    }
    v
}

/// Extra start delay from the parent's stagger (each child a bit after the last).
pub fn stagger_delay(d: &Doc, e: &El) -> f32 {
    let Some(pi) = d.find(e.parent) else { return 0.0 };
    let st = d.els[pi].stagger;
    if st <= 0.0 {
        return 0.0;
    }
    d.els.iter().filter(|c| c.parent == e.parent).position(|c| c.id == e.id).unwrap_or(0) as f32 * st
}

// ------------------------------------------------------------------ templates

pub const TEMPLATES: [&str; 7] = ["Main Menu", "Shop", "HUD", "Settings", "Loading Screen", "Daily Reward", "Inventory"];

/// Adds a ready-made screen. Returns the index of its top element.
pub fn template(d: &mut Doc, which: &str) -> Result<usize, String> {
    let t = TEMPLATES.iter().position(|t| key(t) == key(which)).ok_or(format!("template \"{which}\": use {}", TEMPLATES.join(", ")))?;
    let set = |d: &mut Doc, i: usize, v: Value| {
        let _ = apply_json(d, i, &v);
    };
    let add = |d: &mut Doc, k: Kind, p: u32, n: &str, v: Value| -> (usize, u32) {
        let i = d.add(k, p, Some(n));
        let _ = apply_json(d, i, &v);
        (i, d.els[i].id)
    };
    Ok(match t {
        0 => {
            let (root, r) = add(d, Kind::Frame, 0, "MainMenu", json!({"position": [0.5, 0.5], "size": [1, 1], "color": "#1b1440", "color2": "#3a1a6e", "gradient_rotation": 60, "corner": 0, "background": "stars", "background_color": "#ffffff"}));
            add(d, Kind::Text, r, "Title", json!({"position": [0.5, 0.2], "size": [0.6, 0.16], "text": "MY GAME", "font": "Luckiest Guy", "text_color": "#ffd84a", "enter": "bounce", "idle": "float"}));
            let mut y = 0.45;
            for (k, (n, c, c2)) in [("Play", "#2bd46a", "#178a42"), ("Shop", "#2f9bff", "#1a5fb4"), ("Settings", "#8a4fff", "#5a2fc0")].iter().enumerate() {
                let (b, _) = add(d, Kind::Button, r, n, json!({"position": [0.5, y], "size": [0.26, 0.11], "text": n.to_uppercase(), "color": c, "stroke_color": c2, "enter": "pop", "delay": 0.3 + 0.12 * k as f32, "hover": "grow", "click": "press"}));
                if k == 0 {
                    set(d, b, json!({"idle": "pulse"}));
                }
                y += 0.15;
            }
            root
        }
        1 => {
            let (root, r) = add(d, Kind::Frame, 0, "Shop", json!({"position": [0.5, 0.5], "size": [0.62, 0.78], "color": "#1f2433", "stroke": 4, "stroke_color": "#ffd84a", "corner": 0.06, "enter": "pop"}));
            add(d, Kind::Text, r, "ShopTitle", json!({"position": [0.5, 0.09], "size": [0.6, 0.12], "text": "SHOP", "font": "Luckiest Guy", "text_color": "#ffd84a"}));
            let (_, x) = add(d, Kind::Button, r, "CloseShop", json!({"position": [0.94, 0.08], "size": [0.08, 0.1], "square": true, "text": "X", "color": "#ff3b3b", "stroke_color": "#a01818", "corner": 0.5, "on_click": "close parent", "hover": "tilt"}));
            let _ = x;
            let (_, g) = add(d, Kind::Scroll, r, "Items", json!({"position": [0.5, 0.58], "size": [0.92, 0.78], "layout": "grid", "transparency": 1}));
            for (k, (n, ic, price)) in [("Sword", "Sword", "250"), ("Shield", "Shield", "180"), ("Gem Pack", "Gem", "99"), ("Crown", "Crown", "999"), ("Speed", "Lightning", "120"), ("Gift", "Gift", "60")].iter().enumerate() {
                let (_, c) = add(d, Kind::Frame, g, &format!("Item{}", k + 1), json!({"size": [0.3, 0.45], "color": "#2b3247", "corner": 0.1, "stroke": 2, "stroke_color": "#3d4763", "hover": "lift"}));
                add(d, Kind::Icon, c, &format!("{n}Icon"), json!({"icon": ic, "position": [0.5, 0.38], "size": [0.5, 0.5], "idle": if k == 3 { "swing" } else { "none" }}));
                add(d, Kind::Text, c, &format!("{n}Name"), json!({"text": n, "position": [0.5, 0.72], "size": [0.9, 0.14], "font": "Fredoka", "outline": false}));
                add(d, Kind::Button, c, &format!("Buy{}", k + 1), json!({"text": format!("{price}"), "position": [0.5, 0.88], "size": [0.7, 0.16], "color": "#2bd46a", "stroke_color": "#178a42", "font": "Fredoka", "corner": 0.3, "click": "jelly"}));
            }
            root
        }
        2 => {
            let (root, r) = add(d, Kind::Frame, 0, "HUD", json!({"position": [0.5, 0.5], "size": [1, 1], "transparency": 1, "corner": 0}));
            for (k, (n, ic, val, c)) in [("Coins", "Coin", "1,250", "#f5b301"), ("Gems", "Gem", "48", "#4fc3ff")].iter().enumerate() {
                let (_, p) = add(d, Kind::Frame, r, &format!("{n}Pill"), json!({"position": [0.12, 0.08 + 0.1 * k as f32], "size": [0.2, 0.08], "color": "#000000", "transparency": 0.45, "corner": 0.5, "stroke": 2, "stroke_color": c, "enter": "slide right", "delay": 0.1 * k as f32}));
                add(d, Kind::Icon, p, &format!("{n}Icon"), json!({"icon": ic, "position": [0.14, 0.5], "size": [0.24, 0.9], "idle": "heartbeat"}));
                add(d, Kind::Text, p, &format!("{n}Amount"), json!({"text": val, "position": [0.6, 0.5], "size": [0.7, 0.7], "font": "Fredoka", "outline": true}));
            }
            let (_, hb) = add(d, Kind::Bar, r, "HealthBar", json!({"position": [0.5, 0.93], "size": [0.34, 0.045], "value": 0.75, "color": "#1a1a1a", "color2": "#ff3b5c", "stroke": 2, "stroke_color": "#ffffff", "enter": "slide up"}));
            let _ = hb;
            add(d, Kind::Icon, r, "HealthIcon", json!({"icon": "Heart", "position": [0.31, 0.93], "size": [0.05, 0.08], "idle": "heartbeat"}));
            add(d, Kind::Button, r, "ShopButton", json!({"position": [0.94, 0.5], "size": [0.08, 0.13], "square": true, "text": "", "color": "#2f9bff", "corner": 0.3, "hover": "grow", "click": "press", "idle": "wiggle"}));
            let sb = d.by_name("ShopButton").map(|i| d.els[i].id).unwrap_or(0);
            add(d, Kind::Icon, sb, "ShopIcon", json!({"icon": "Shop", "position": [0.5, 0.5], "size": [0.7, 0.7]}));
            root
        }
        3 => {
            let (root, r) = add(d, Kind::Frame, 0, "Settings", json!({"position": [0.5, 0.5], "size": [0.46, 0.7], "color": "#20232c", "corner": 0.06, "stroke": 3, "stroke_color": "#8a4fff", "enter": "zoom"}));
            add(d, Kind::Text, r, "SettingsTitle", json!({"position": [0.5, 0.1], "size": [0.7, 0.12], "text": "SETTINGS", "font": "Gotham"}));
            add(d, Kind::Button, r, "CloseSettings", json!({"position": [0.92, 0.09], "size": [0.1, 0.11], "square": true, "text": "X", "color": "#ff3b3b", "stroke_color": "#a01818", "corner": 0.5, "on_click": "close parent"}));
            let (_, l) = add(d, Kind::Frame, r, "Options", json!({"position": [0.5, 0.58], "size": [0.88, 0.74], "transparency": 1, "layout": "list down"}));
            for (n, on) in [("Music", true), ("Sound Effects", true), ("Shadows", false), ("Low Graphics", false)] {
                let (_, row) = add(d, Kind::Frame, l, &format!("{}Row", n.replace(' ', "")), json!({"size": [1, 0.2], "color": "#2b2f3b", "corner": 0.2}));
                add(d, Kind::Text, row, &format!("{}Label", n.replace(' ', "")), json!({"text": n, "position": [0.35, 0.5], "size": [0.6, 0.55], "align": "left", "font": "Gotham", "outline": false}));
                add(d, Kind::Button, row, &format!("{}Toggle", n.replace(' ', "")), json!({"text": if on { "ON" } else { "OFF" }, "position": [0.85, 0.5], "size": [0.2, 0.62], "color": if on { "#2bd46a" } else { "#5a5f6b" }, "stroke": 0, "corner": 0.5, "font": "Gotham", "click": "press"}));
            }
            root
        }
        4 => {
            let (root, r) = add(d, Kind::Frame, 0, "LoadingScreen", json!({"position": [0.5, 0.5], "size": [1, 1], "color": "#0f2027", "color2": "#2c5364", "corner": 0, "background": "gradient scroll"}));
            add(d, Kind::Frame, r, "Particles", json!({"position": [0.5, 0.5], "size": [1, 1], "transparency": 1, "corner": 0, "background": "particles", "background_color": "#7fe3ff"}));
            add(d, Kind::Text, r, "GameName", json!({"position": [0.5, 0.38], "size": [0.6, 0.15], "text": "MY GAME", "font": "Luckiest Guy", "enter": "fade", "idle": "pulse"}));
            add(d, Kind::Bar, r, "LoadingBar", json!({"position": [0.5, 0.62], "size": [0.4, 0.035], "color": "#0b1418", "color2": "#7fe3ff", "idle": "loading", "stroke": 2, "stroke_color": "#7fe3ff"}));
            add(d, Kind::Text, r, "LoadingText", json!({"position": [0.5, 0.7], "size": [0.4, 0.06], "text": "Loading...", "font": "Gotham", "outline": false, "idle": "blink"}));
            root
        }
        5 => {
            let (root, r) = add(d, Kind::Frame, 0, "DailyReward", json!({"position": [0.5, 0.5], "size": [0.4, 0.62], "color": "#ff7a18", "color2": "#ffb347", "gradient_rotation": 90, "corner": 0.08, "stroke": 4, "stroke_color": "#ffffff", "enter": "spin in", "background": "confetti"}));
            add(d, Kind::Text, r, "RewardTitle", json!({"position": [0.5, 0.14], "size": [0.85, 0.14], "text": "DAILY REWARD!", "font": "Bangers"}));
            add(d, Kind::Icon, r, "RewardIcon", json!({"icon": "Gift", "position": [0.5, 0.45], "size": [0.4, 0.4], "idle": "wiggle", "enter": "pop", "delay": 0.4}));
            add(d, Kind::Button, r, "Claim", json!({"position": [0.5, 0.8], "size": [0.6, 0.15], "text": "CLAIM", "color": "#2bd46a", "stroke_color": "#178a42", "idle": "pulse", "on_click": "close parent", "click": "ripple"}));
            root
        }
        _ => {
            let (root, r) = add(d, Kind::Frame, 0, "Inventory", json!({"position": [0.5, 0.5], "size": [0.7, 0.75], "color": "#1c1f26", "corner": 0.04, "stroke": 3, "stroke_color": "#3d8bfd", "enter": "slide up"}));
            add(d, Kind::Text, r, "InventoryTitle", json!({"position": [0.5, 0.08], "size": [0.5, 0.1], "text": "INVENTORY", "font": "Gotham"}));
            add(d, Kind::Button, r, "CloseInventory", json!({"position": [0.95, 0.07], "size": [0.07, 0.1], "square": true, "text": "X", "color": "#ff3b3b", "stroke_color": "#a01818", "corner": 0.5, "on_click": "close parent"}));
            let (_, g) = add(d, Kind::Scroll, r, "Slots", json!({"position": [0.5, 0.56], "size": [0.92, 0.8], "layout": "grid", "transparency": 1}));
            for k in 0..12 {
                let (_, s) = add(d, Kind::Frame, g, &format!("Slot{}", k + 1), json!({"size": [0.15, 0.28], "color": "#2a2f3a", "corner": 0.12, "stroke": 2, "stroke_color": "#3a4150", "hover": "grow"}));
                if k < 5 {
                    add(d, Kind::Icon, s, &format!("Slot{}Item", k + 1), json!({"icon": (["Sword", "Shield", "Gem", "Fire", "Star"][k]), "position": [0.5, 0.5], "size": [0.7, 0.7]}));
                }
            }
            root
        }
    })
}

// ------------------------------------------------------------------ animation maths
// The LocalScript in the export uses the same formulas (see LUA_RUNTIME).

#[derive(Clone, Copy, Debug)]
pub struct Anim {
    /// Offset in parent scale units.
    pub off: [f32; 2],
    /// Offset in pixels at 720 px screen height.
    pub px: [f32; 2],
    pub scale: f32,
    pub rot: f32,
    pub alpha: f32,
    /// 0..1 of the text shown (typewriter).
    pub typed: f32,
    /// Rainbow hue, if any.
    pub hue: Option<f32>,
    /// Brighten amount 0..1.
    pub bright: f32,
    /// Glow: extra stroke strength 0..1.
    pub glow: f32,
    /// Shine band position (-0.3..1.3), if any.
    pub shine: Option<f32>,
    /// Bar fill override.
    pub fill: Option<f32>,
    /// Width / height squash (3D flips and tilts).
    pub sx: f32,
    pub sy: f32,
}

impl Default for Anim {
    fn default() -> Self {
        Anim { off: [0.0; 2], px: [0.0; 2], scale: 1.0, rot: 0.0, alpha: 1.0, typed: 1.0, hue: None, bright: 0.0, glow: 0.0, shine: None, fill: None, sx: 1.0, sy: 1.0 }
    }
}

fn back_out(p: f32) -> f32 {
    let c1 = 1.70158;
    let c3 = c1 + 1.0;
    1.0 + c3 * (p - 1.0).powi(3) + c1 * (p - 1.0).powi(2)
}
fn elastic_out(p: f32) -> f32 {
    if p <= 0.0 {
        return 0.0;
    }
    if p >= 1.0 {
        return 1.0;
    }
    2f32.powf(-10.0 * p) * ((p * 10.0 - 0.75) * std::f32::consts::TAU / 3.0).sin() + 1.0
}
fn quad_out(p: f32) -> f32 {
    1.0 - (1.0 - p) * (1.0 - p)
}
fn bounce_out(mut p: f32) -> f32 {
    let (n1, d1) = (7.5625, 2.75);
    if p < 1.0 / d1 {
        n1 * p * p
    } else if p < 2.0 / d1 {
        p -= 1.5 / d1;
        n1 * p * p + 0.75
    } else if p < 2.5 / d1 {
        p -= 2.25 / d1;
        n1 * p * p + 0.9375
    } else {
        p -= 2.625 / d1;
        n1 * p * p + 0.984375
    }
}

/// `t`: seconds since the element appeared; `hover`: 0..1; `click`: seconds since the
/// last click (None if never); `text_len` for the typewriter; `ptr`: the pointer
/// relative to the element (-1..1 each way); `screen`: the pointer relative to the screen.
#[allow(clippy::too_many_arguments)]
pub fn anim(e: &El, t: f32, hover: f32, click: Option<f32>, text_len: usize, ptr: [f32; 2], screen: [f32; 2]) -> Anim {
    let mut a = Anim::default();
    let sp = e.speed.max(0.1);
    let te = t - e.delay;
    // Entrance
    let dur = match e.enter {
        9 => (text_len as f32 * 0.04).max(0.3) / sp,
        12 => 0.9 / sp,
        _ => 0.5 / sp,
    };
    let p = (te / dur).clamp(0.0, 1.0);
    match e.enter {
        1 => a.alpha = p,
        2 => {
            a.off[1] = (1.0 - quad_out(p)) * 0.6;
            a.alpha = p;
        }
        3 => {
            a.off[1] = -(1.0 - quad_out(p)) * 0.6;
            a.alpha = p;
        }
        4 => {
            a.off[0] = -(1.0 - quad_out(p)) * 0.6;
            a.alpha = p;
        }
        5 => {
            a.off[0] = (1.0 - quad_out(p)) * 0.6;
            a.alpha = p;
        }
        6 => a.scale = back_out(p).max(0.0),
        7 => {
            let q = back_out(p);
            a.scale = q.max(0.0);
            a.rot = (1.0 - q) * -180.0;
        }
        8 => a.off[1] = -(1.0 - bounce_out(p)) * 0.6,
        9 => a.typed = p,
        10 => {
            a.scale = 1.0 + (1.0 - quad_out(p)) * 1.5;
            a.alpha = p;
        }
        11 => {
            a.sx = back_out(p).max(0.0);
            a.alpha = (p * 3.0).min(1.0);
        }
        12 => a.scale = elastic_out(p).max(0.0),
        13 => {
            let q = back_out(p);
            a.off[1] = -(1.0 - q) * 0.7;
            a.rot = (1.0 - p) * -12.0;
            a.alpha = (p * 2.0).min(1.0);
        }
        _ => {}
    }
    // Idle loop (starts with the element)
    let u = te.max(0.0) * sp;
    let w = std::f32::consts::TAU;
    match e.idle {
        1 => a.scale *= 1.0 + 0.06 * (w * u / 1.2).sin(),
        2 => a.px[1] -= 8.0 * (w * u / 2.0).sin(),
        3 => a.rot += 180.0 * u,
        4 => a.rot += 6.0 * (w * u / 0.5).sin(),
        5 => a.glow = 0.5 + 0.5 * (w * u / 1.4).sin(),
        6 => a.hue = Some((u * 0.2).fract()),
        7 => a.shine = Some((u / 1.8).fract() * 1.6 - 0.3),
        8 => a.alpha *= 0.35 + 0.65 * (0.5 + 0.5 * (w * u / 1.0).cos()),
        9 => {
            let k = (u / 1.1).fract();
            let b = |c: f32| (-((k - c) / 0.05).powi(2)).exp();
            a.scale *= 1.0 + 0.12 * b(0.08) + 0.08 * b(0.28);
        }
        10 => a.rot += 10.0 * (w * u / 1.6).sin(),
        11 => a.fill = Some((u / 2.0).fract()),
        12 => {
            a.px[0] += 2.5 * (u * 50.0).sin();
            a.px[1] += 2.5 * (u * 43.0).cos();
        }
        13 => {
            let b = (w * u / 2.4).sin();
            a.sx *= 1.0 + 0.04 * b;
            a.sy *= 1.0 - 0.04 * b;
        }
        14 => {
            let q = ((u / 3.0).fract() / 0.25).min(1.0);
            a.sx *= (w * q * 0.5).cos().abs().max(0.03);
        }
        15 => {
            let b = (w * u / 3.0).sin();
            a.sx *= 1.0 - 0.07 * (0.5 + 0.5 * b);
            a.sy *= 1.0 + 0.03 * b;
            a.rot += 2.5 * b;
            a.px[1] -= 3.0 * (w * u / 3.0).cos();
        }
        _ => {}
    }
    // Hover
    match e.hover {
        1 => a.scale *= 1.0 + 0.08 * hover,
        2 => a.scale *= 1.0 - 0.06 * hover,
        3 => a.px[1] -= 6.0 * hover,
        4 => a.bright = 0.25 * hover,
        5 => a.rot += 4.0 * hover,
        6 => {
            let (rx, ry) = (ptr[0].clamp(-1.0, 1.0), ptr[1].clamp(-1.0, 1.0));
            a.scale *= 1.0 + 0.04 * hover;
            a.sx *= 1.0 - 0.08 * rx.abs() * hover;
            a.sy *= 1.0 - 0.08 * ry.abs() * hover;
            a.rot += 3.0 * rx * ry * hover;
            a.px[0] += 4.0 * rx * hover;
            a.px[1] += 4.0 * ry * hover;
        }
        7 => a.glow = a.glow.max(hover),
        _ => {}
    }
    // Parallax: layers move against the pointer for depth.
    if e.parallax != 0.0 {
        a.px[0] -= e.parallax * screen[0].clamp(-1.0, 1.0);
        a.px[1] -= e.parallax * screen[1].clamp(-1.0, 1.0);
    }
    // Click
    if let Some(c) = click {
        match e.click {
            1 if c < 0.3 => a.scale *= 1.0 - 0.1 * (std::f32::consts::PI * c / 0.3).sin(),
            3 if c < 0.4 => a.px[0] += (c * 60.0).sin() * 8.0 * (1.0 - c / 0.4),
            4 if c < 0.5 => a.rot += 360.0 * quad_out(c / 0.5),
            5 if c < 0.8 => a.scale *= 1.0 + 0.15 * (c * 25.0).sin() * (-c * 6.0).exp(),
            6 if c < 0.3 => a.bright = a.bright.max(0.6 * (1.0 - c / 0.3)),
            7 if c < 0.35 => a.scale *= 1.0 + 0.2 * (std::f32::consts::PI * c / 0.35).sin(),
            _ => {}
        }
    }
    a
}

/// Deterministic 0..1 random numbers for background particles.
pub fn hash(i: u32, k: u32) -> f32 {
    let mut x = i.wrapping_mul(374761393).wrapping_add(k.wrapping_mul(668265263)) ^ 0x5bd1e995;
    x = (x ^ (x >> 13)).wrapping_mul(1274126177);
    x ^= x >> 16;
    (x % 10000) as f32 / 10000.0
}

/// One background particle at time u (speed-scaled seconds): centre (0..1 of the
/// element), size in px at 720 p, alpha, rotation and colour index. None = not drawn.
pub fn particle(bg: u8, i: u32, u: f32) -> Option<([f32; 2], f32, f32, f32, u32)> {
    let (r1, r2, r3, r4) = (hash(i, 1), hash(i, 2), hash(i, 3), hash(i, 4));
    let tau = std::f32::consts::TAU;
    Some(match bg {
        3 if i < 24 => {
            let k = (u * 0.08 * (0.5 + r2) + r3).fract();
            ([r1, 1.05 - k * 1.1], 4.0 + 7.0 * r4, (std::f32::consts::PI * k).sin(), 0.0, 0)
        }
        4 if i < 40 => ([r1, r2], 2.0 + 3.0 * r3, 0.3 + 0.7 * (0.5 + 0.5 * (u * 2.0 * (0.5 + r3) + r4 * tau).sin()), 0.0, 0),
        5 if i < 40 => {
            let k = (u * 0.1 * (0.6 + r2) + r3).fract();
            ([r1 + 0.03 * (u * 1.5 + r4 * tau).sin(), k * 1.1 - 0.05], 3.0 + 4.0 * r4, 0.9, 0.0, 0)
        }
        6 if i < 16 => {
            let k = (u * 0.07 * (0.5 + r2) + r3).fract();
            ([r1 + 0.04 * (u * 2.0 + r4 * 6.0).sin(), 1.1 - k * 1.2], 10.0 + 18.0 * r4, 0.8, 0.0, 0)
        }
        7 if i < 36 => {
            let k = (u * 0.15 * (0.6 + r2) + r3).fract();
            ([r1 + 0.05 * (u + r4 * 6.0).sin(), k * 1.1 - 0.05], 8.0, 1.0, u * 200.0 * (r2 - 0.5), i % 5)
        }
        _ => return None,
    })
}

pub const CONFETTI: [u32; 5] = [0xff3b5c, 0xffd43b, 0x2bd46a, 0x2f9bff, 0xb44fff];

// ------------------------------------------------------------------ Roblox export

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
fn n(v: f32) -> String {
    if !v.is_finite() || v.abs() < 1e-7 {
        return "0".into();
    }
    let s = format!("{v:.5}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}
fn c3(name: &str, c: [f32; 4]) -> String {
    format!("<Color3 name=\"{name}\"><R>{}</R><G>{}</G><B>{}</B></Color3>", n(c[0]), n(c[1]), n(c[2]))
}
fn udim2(name: &str, xs: f32, xo: f32, ys: f32, yo: f32) -> String {
    format!("<UDim2 name=\"{name}\"><XS>{}</XS><XO>{}</XO><YS>{}</YS><YO>{}</YO></UDim2>", n(xs), n(xo), n(ys), n(yo))
}
fn udim(name: &str, s: f32, o: f32) -> String {
    format!("<UDim name=\"{name}\"><S>{}</S><O>{}</O></UDim>", n(s), n(o))
}
fn fl(name: &str, v: f32) -> String {
    format!("<float name=\"{name}\">{}</float>", n(v))
}
fn st(name: &str, v: &str) -> String {
    format!("<string name=\"{name}\">{}</string>", esc(v))
}
fn bo(name: &str, v: bool) -> String {
    format!("<bool name=\"{name}\">{v}</bool>")
}
fn tok(name: &str, v: u32) -> String {
    format!("<token name=\"{name}\">{v}</token>")
}
fn int(name: &str, v: i32) -> String {
    format!("<int name=\"{name}\">{v}</int>")
}
fn v2x(name: &str, x: f32, y: f32) -> String {
    format!("<Vector2 name=\"{name}\"><X>{}</X><Y>{}</Y></Vector2>", n(x), n(y))
}

struct Xml {
    s: String,
    refs: u32,
}

impl Xml {
    fn open(&mut self, class: &str, props: &[String]) {
        self.refs += 1;
        let _ = write!(self.s, "<Item class=\"{class}\" referent=\"RBXUI{:06}\"><Properties>", self.refs);
        for p in props {
            self.s.push_str(p);
        }
        self.s.push_str("</Properties>");
    }
    fn close(&mut self) {
        self.s.push_str("</Item>\n");
    }
    fn leaf(&mut self, class: &str, props: &[String]) {
        self.open(class, props);
        self.close();
    }
}

/// Names that are unique among their siblings (the script finds elements by path).
fn export_names(d: &Doc) -> Vec<String> {
    let mut names: Vec<String> = d.els.iter().map(|e| e.name.replace('/', "_")).collect();
    for i in 0..d.els.len() {
        let mut k = 2;
        while (0..i).any(|j| d.els[j].parent == d.els[i].parent && names[j] == names[i]) {
            names[i] = format!("{}{k}", d.els[i].name.replace('/', "_"));
            k += 1;
        }
    }
    names
}

fn path_of(d: &Doc, names: &[String], i: usize) -> String {
    let mut parts = vec![names[i].clone()];
    let mut p = d.els[i].parent;
    let mut guard = 0;
    while p != 0 && guard < 40 {
        let Some(j) = d.find(p) else { break };
        parts.push(names[j].clone());
        p = d.els[j].parent;
        guard += 1;
    }
    parts.reverse();
    parts.join("/")
}

fn lua_str(s: &str) -> String {
    let mut o = String::from("\"");
    for ch in s.chars() {
        match ch {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn lua_col(c: [f32; 4]) -> String {
    format!("Color3.new({},{},{})", n(c[0]), n(c[1]), n(c[2]))
}

/// Drawn as a parallelogram (built by the LocalScript from slanted pieces).
pub fn slanted(e: &El) -> bool {
    e.kind.can_slant() && e.slant.abs() >= 1.0
}

/// Border stroke present (set, or added for a glow animation).
fn border_stroke(e: &El) -> bool {
    e.stroke > 0.0 || e.idle == 5 || e.hover == 7
}

/// The text goes in its own child label, so gradients, outlines and slanted shapes
/// only touch the letters.
pub fn split_text(e: &El) -> bool {
    matches!(e.kind, Kind::Text | Kind::Button) && (slanted(e) || (e.text_grad && e.fill[3] >= 0.01) || (e.outline && border_stroke(e)))
}

fn seq_prop(cols: &[[f32; 4]]) -> String {
    let mut seq = String::new();
    let last = (cols.len().max(2) - 1) as f32;
    for (k, c) in cols.iter().enumerate() {
        let _ = write!(seq, "{} {} {} {} 0 ", n(k as f32 / last), n(c[0]), n(c[1]), n(c[2]));
    }
    format!("<ColorSequence name=\"Color\">{seq}</ColorSequence>")
}

/// Text, font, colour and alignment of a text element.
fn text_props(e: &El) -> Vec<String> {
    let (txt, font) = if e.kind == Kind::Icon { (ICONS[e.icon as usize % ICONS.len()].1.to_string(), 0) } else { (e.text.clone(), e.font as usize % FONTS.len()) };
    let f = FONTS[font];
    let weight = if e.bold && e.kind != Kind::Icon { if f.2 >= 700 { 800 } else { 700 } } else { f.2 };
    let style = if e.italic && e.kind != Kind::Icon { "Italic" } else { "Normal" };
    let tc = if e.text_grad && e.kind != Kind::Icon { [1.0, 1.0, 1.0, e.text_col[3]] } else { e.text_col };
    vec![
        st("Text", if e.kind == Kind::Input { "" } else { &txt }),
        format!("<Font name=\"FontFace\"><Family><url>rbxasset://fonts/families/{}.json</url></Family><Weight>{}</Weight><Style>{}</Style></Font>", f.1, weight, style),
        bo("TextScaled", true),
        bo("TextWrapped", true),
        fl("TextSize", 24.0),
        c3("TextColor3", tc),
        fl("TextTransparency", 1.0 - e.text_col[3]),
        fl("TextStrokeTransparency", 1.0),
        tok("TextXAlignment", [2, 0, 1][e.align as usize % 3]),
        tok("TextYAlignment", 1),
    ]
}

/// The ScreenGui as Roblox XML (.rbxmx).
pub fn to_rbxmx(d: &Doc) -> String {
    let names = export_names(d);
    let mut x = Xml { s: String::new(), refs: 0 };
    x.s.push_str("<roblox xmlns:xmime=\"http://www.w3.org/2005/05/xmlmime\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xsi:noNamespaceSchemaLocation=\"http://www.roblox.com/roblox.xsd\" version=\"4\">\n<External>null</External><External>nil</External>\n");
    x.open("ScreenGui", &[st("Name", if d.name.trim().is_empty() { "MyUI" } else { d.name.trim() }), bo("ResetOnSpawn", false), tok("ZIndexBehavior", 1), bo("IgnoreGuiInset", true)]);
    fn walk(d: &Doc, names: &[String], x: &mut Xml, parent: u32, layout: u8) {
        for i in d.children(parent) {
            element(d, names, x, i, layout);
        }
    }
    fn element(d: &Doc, names: &[String], x: &mut Xml, i: usize, parent_layout: u8) {
        let e = &d.els[i];
        let class = match e.kind {
            Kind::Frame | Kind::Bar => "Frame",
            Kind::Text | Kind::Icon => "TextLabel",
            Kind::Button => "TextButton",
            Kind::Image => "ImageLabel",
            Kind::Scroll => "ScrollingFrame",
            Kind::Input => "TextBox",
        };
        let slant = slanted(e);
        let split = split_text(e);
        let mut p = vec![st("Name", &names[i])];
        let anchor = if parent_layout == 0 { 0.5 } else { 0.0 };
        p.push(v2x("AnchorPoint", anchor, anchor));
        p.push(udim2("Position", e.pos[0], 0.0, e.pos[1], 0.0));
        p.push(udim2("Size", e.size[0], 0.0, e.size[1], 0.0));
        p.push(fl("Rotation", e.rot));
        p.push(c3("BackgroundColor3", if e.gradient { [1.0, 1.0, 1.0, e.fill[3]] } else { e.fill }));
        p.push(fl("BackgroundTransparency", 1.0 - e.fill[3]));
        p.push(int("BorderSizePixel", 0));
        p.push(bo("Visible", e.visible));
        let order = d.children(e.parent).iter().position(|&c| c == i).unwrap_or(0) as i32;
        p.push(int("LayoutOrder", order));
        match e.kind {
            Kind::Text | Kind::Button | Kind::Icon | Kind::Input => {
                if split {
                    p.push(st("Text", ""));
                    p.push(bo("TextScaled", true));
                } else {
                    p.extend(text_props(e));
                }
                if e.kind == Kind::Button {
                    p.push(bo("AutoButtonColor", e.hover == 0));
                }
                if e.kind == Kind::Input {
                    p.push(st("PlaceholderText", &e.text));
                    p.push(c3("PlaceholderColor3", [e.text_col[0] * 0.65, e.text_col[1] * 0.65, e.text_col[2] * 0.65, 1.0]));
                    p.push(bo("ClearTextOnFocus", false));
                }
            }
            Kind::Image => {
                p.push(format!("<Content name=\"Image\"><url>{}</url></Content>", esc(&e.image)));
                p.push(tok("ScaleType", 3));
            }
            Kind::Scroll => {
                p.push(int("ScrollBarThickness", 6));
                p.push(udim2("CanvasSize", 0.0, 0.0, 0.0, 0.0));
                p.push(tok("AutomaticCanvasSize", if e.layout == 2 { 1 } else { 2 }));
                p.push(tok("ScrollingDirection", if e.layout == 2 { 1 } else { 2 }));
            }
            _ => {}
        }
        if e.bg != 0 || e.idle == 7 || e.click == 2 {
            p.push(bo("ClipsDescendants", true));
        }
        x.open(class, &p);
        if e.corner > 0.0 && !slant {
            x.leaf("UICorner", &[udim("CornerRadius", e.corner.min(0.5), 0.0)]);
        }
        if border_stroke(e) && !slant {
            let th = if e.stroke > 0.0 { e.stroke } else { 3.0 };
            let c = if e.stroke > 0.0 { e.stroke_col } else { [1.0, 1.0, 1.0, 1.0] };
            x.open("UIStroke", &[fl("Thickness", th), c3("Color", if e.stroke_grad { [1.0; 4] } else { c }), fl("Transparency", if e.stroke > 0.0 { 1.0 - c[3] } else { 1.0 }), tok("ApplyStrokeMode", 1)]);
            if e.stroke_grad && e.stroke > 0.0 {
                x.leaf("UIGradient", &[st("Name", "NexusStrokeGradient"), seq_prop(&[e.stroke_col, e.stroke_col2]), fl("Rotation", e.grad_rot)]);
            }
            x.close();
        }
        if !split && e.kind.has_text() && e.outline {
            x.leaf("UIStroke", &[st("Name", "NexusOutline"), fl("Thickness", e.outline_w), c3("Color", e.outline_col), fl("Transparency", 1.0 - e.outline_col[3]), tok("ApplyStrokeMode", 0), tok("LineJoinMode", 0)]);
        }
        if !split && e.kind.has_text() && e.text_grad && e.fill[3] < 0.01 {
            x.leaf("UIGradient", &[st("Name", "NexusTextGradient"), seq_prop(&[e.text_col, e.text_col2]), fl("Rotation", 90.0)]);
        }
        if e.gradient && e.kind != Kind::Bar {
            let (a, b) = (e.fill, e.fill2);
            let cols: Vec<[f32; 4]> = if e.bg == 1 { vec![a, b, a] } else if e.grad3 { vec![a, b, e.fill3] } else { vec![a, b] };
            x.leaf("UIGradient", &[st("Name", "NexusGradient"), seq_prop(&cols), fl("Rotation", e.grad_rot)]);
        }
        if split {
            let mut lp = vec![st("Name", "NexusText"), v2x("AnchorPoint", 0.5, 0.5), udim2("Position", 0.5, 0.0, 0.5, 0.0), udim2("Size", if slant { 0.84 } else { 1.0 }, 0.0, 1.0, 0.0), fl("BackgroundTransparency", 1.0), int("ZIndex", 2)];
            lp.extend(text_props(e));
            x.open("TextLabel", &lp);
            if e.outline {
                x.leaf("UIStroke", &[st("Name", "NexusOutline"), fl("Thickness", e.outline_w), c3("Color", e.outline_col), fl("Transparency", 1.0 - e.outline_col[3]), tok("ApplyStrokeMode", 0), tok("LineJoinMode", 0)]);
            }
            if e.text_grad {
                x.leaf("UIGradient", &[st("Name", "NexusTextGradient"), seq_prop(&[e.text_col, e.text_col2]), fl("Rotation", 90.0)]);
            }
            x.close();
        }
        if e.aspect > 0.0 {
            x.leaf("UIAspectRatioConstraint", &[fl("AspectRatio", e.aspect)]);
        }
        match e.layout {
            1 | 2 => x.leaf(
                "UIListLayout",
                &[tok("FillDirection", if e.layout == 1 { 1 } else { 0 }), udim("Padding", 0.03, 0.0), tok("SortOrder", 2), tok("HorizontalAlignment", 0), tok("VerticalAlignment", if e.layout == 1 { 1 } else { 0 })],
            ),
            3 => {
                let first = d.children(e.id).first().map(|&c| d.els[c].size).unwrap_or([0.3, 0.3]);
                x.leaf("UIGridLayout", &[udim2("CellSize", first[0], 0.0, first[1], 0.0), udim2("CellPadding", 0.025, 0.0, 0.025, 0.0), tok("SortOrder", 2), tok("HorizontalAlignment", 0)]);
            }
            _ => {}
        }
        if e.layout != 0 {
            x.leaf("UIPadding", &[udim("PaddingTop", 0.03, 0.0), udim("PaddingBottom", 0.03, 0.0), udim("PaddingLeft", 0.02, 0.0), udim("PaddingRight", 0.02, 0.0)]);
        }
        if e.kind == Kind::Bar {
            x.open("Frame", &[st("Name", "Fill"), udim2("Size", e.value, 0.0, 1.0, 0.0), c3("BackgroundColor3", e.fill2), fl("BackgroundTransparency", 1.0 - e.fill2[3]), int("BorderSizePixel", 0)]);
            if e.corner > 0.0 {
                x.leaf("UICorner", &[udim("CornerRadius", e.corner.min(0.5), 0.0)]);
            }
            x.close();
        }
        walk(d, names, x, e.id, e.layout);
        x.close();
    }
    walk(d, &names, &mut x, 0, 0);
    let src = lua(d, &names);
    x.open("LocalScript", &[st("Name", "NexusUI"), format!("<ProtectedString name=\"Source\"><![CDATA[{}]]></ProtectedString>", src.replace("]]>", "]] >")), bo("Disabled", false)]);
    x.close();
    x.close();
    x.s.push_str("</roblox>\n");
    x.s
}

/// The ScreenGui as a binary Roblox model (.rbxm). Built from the same items as
/// the .rbxmx, so both files always hold the same UI.
pub fn to_rbxm(d: &Doc) -> Vec<u8> {
    xml_to_tree(&to_rbxmx(d)).to_rbxm()
}

fn intern(s: &str) -> &'static str {
    static SEEN: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
    let mut v = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(x) = v.iter().find(|x| **x == s) {
        return x;
    }
    let x: &'static str = Box::leak(s.to_string().into_boxed_str());
    v.push(x);
    x
}

fn unesc(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

/// Text between <tag> and </tag> inside `s`.
fn sub<'a>(s: &'a str, tag: &str) -> &'a str {
    let (o, c) = (format!("<{tag}>"), format!("</{tag}>"));
    s.find(&o).and_then(|i| s[i + o.len()..].find(&c).map(|j| &s[i + o.len()..i + o.len() + j])).unwrap_or("")
}

/// Reads back the XML this module writes (not a general XML parser).
fn xml_to_tree(x: &str) -> crate::rbx_export::Tree {
    use crate::rbx_export::{Tree, PV};
    let f = |s: &str| s.trim().parse::<f32>().unwrap_or(0.0);
    let i = |s: &str| s.trim().parse::<f32>().map(|v| v.round() as i32).unwrap_or(0);
    let mut t = Tree::default();
    let mut stack: Vec<usize> = Vec::new();
    let mut o = 0;
    while let Some(k) = x[o..].find('<') {
        let at = o + k;
        let rest = &x[at..];
        if rest.starts_with("<Item ") {
            let end = rest.find('>').unwrap_or(rest.len() - 1);
            let head = &rest[..end];
            let cls = head.split("class=\"").nth(1).and_then(|r| r.split('"').next()).unwrap_or("Folder");
            let pstart = at + end + 1;
            let body_end = x[pstart..].find("</Properties>").map_or(pstart, |j| pstart + j);
            let body = x[pstart..body_end].strip_prefix("<Properties>").unwrap_or(&x[pstart..body_end]);
            let mut props: Vec<(&'static str, PV)> = Vec::new();
            let mut name = cls.to_string();
            let mut q = 0;
            while let Some(k2) = body[q..].find('<') {
                let b = &body[q + k2..];
                let Some(sp) = b.find(' ') else { break };
                let ty = &b[1..sp];
                let Some(nm) = b.split("name=\"").nth(1).and_then(|r| r.split('"').next()) else { break };
                let open_end = b.find('>').unwrap_or(0) + 1;
                let close = format!("</{ty}>");
                let inner_full = &b[open_end..];
                let (inner, used) = if let Some(cd) = inner_full.strip_prefix("<![CDATA[") {
                    let e = cd.find(&format!("]]>{close}")).unwrap_or(cd.len());
                    (&cd[..e], open_end + 9 + e + 3 + close.len())
                } else {
                    let e = inner_full.find(&close).unwrap_or(inner_full.len());
                    (&inner_full[..e], open_end + e + close.len())
                };
                q += k2 + used.min(b.len());
                let v = match ty {
                    "string" => PV::Str(unesc(inner)),
                    "ProtectedString" => PV::Str(inner.to_string()),
                    "bool" => PV::Bool(inner.trim() == "true"),
                    "int" => PV::Int(i(inner)),
                    "float" => PV::Float(f(inner)),
                    "token" => PV::Token(inner.trim().parse().unwrap_or(0)),
                    "Color3" => PV::Color3([f(sub(inner, "R")), f(sub(inner, "G")), f(sub(inner, "B"))]),
                    "UDim" => PV::UDim(f(sub(inner, "S")), i(sub(inner, "O"))),
                    "UDim2" => PV::UDim2(f(sub(inner, "XS")), i(sub(inner, "XO")), f(sub(inner, "YS")), i(sub(inner, "YO"))),
                    "Vector2" => PV::V2([f(sub(inner, "X")), f(sub(inner, "Y"))]),
                    "Content" => PV::Content(unesc(sub(inner, "url"))),
                    "Font" => PV::Font(unesc(sub(sub(inner, "Family"), "url")), sub(inner, "Weight").trim().parse().unwrap_or(400), (sub(inner, "Style").trim() == "Italic") as u8),
                    "ColorSequence" | "NumberSequence" => {
                        let nums: Vec<f32> = inner.split_whitespace().map(f).collect();
                        if ty == "ColorSequence" {
                            PV::ColorSeq(nums.chunks_exact(5).map(|c| [c[0], c[1], c[2], c[3], c[4]]).collect())
                        } else {
                            PV::NumSeq(nums.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect())
                        }
                    }
                    _ => continue,
                };
                if nm == "Name" {
                    if let PV::Str(s) = &v {
                        name = s.clone();
                    }
                    continue;
                }
                props.push((intern(nm), v));
            }
            let id = t.add(stack.last().copied(), intern(cls), &name, props);
            stack.push(id);
            o = body_end + "</Properties>".len().min(x.len() - body_end);
        } else if rest.starts_with("</Item>") {
            stack.pop();
            o = at + 7;
        } else {
            o = at + 1;
        }
    }
    t
}

/// The LocalScript: a data table of every animated element plus the runtime.
pub fn lua(d: &Doc, names: &[String]) -> String {
    let mut data = String::new();
    for (i, e) in d.els.iter().enumerate() {
        if e.enter == 0 && e.idle == 0 && e.hover == 0 && e.click == 0 && e.bg == 0 && e.action == 0 && !slanted(e) && e.parallax == 0.0 {
            continue;
        }
        let target = if e.action == 4 { String::new() } else { e.target.clone() };
        let _ = writeln!(
            data,
            "\t{{p={}, k={}, enter={}, idle={}, hover={}, click={}, bg={}, act={}, tgt={}, spd={}, dly={}, c1={}, c2={}, bc={}, glowc={}, sl={}, px={}}},",
            lua_str(&path_of(d, names, i)),
            lua_str(KINDS[e.kind.index()]),
            e.enter,
            e.idle,
            e.hover,
            e.click,
            e.bg,
            e.action,
            lua_str(&target),
            n(e.speed),
            n(e.delay + stagger_delay(d, e)),
            lua_col(e.fill),
            lua_col(e.fill2),
            lua_col(e.bg_col),
            lua_col(if e.stroke > 0.0 { e.stroke_col } else { [1.0, 1.0, 1.0, 1.0] }),
            n(if slanted(e) { e.slant } else { 0.0 }),
            n(e.parallax),
        );
    }
    format!("-- Made with NexusWorks UI Creator. Animations, effects and buttons for this screen.\n-- Edit the table below or the elements themselves; the runtime under it plays them.\nlocal D = {{\n{data}}}\n{LUA_RUNTIME}")
}

const LUA_RUNTIME: &str = r#"
local RunService = game:GetService("RunService")
local UIS = game:GetService("UserInputService")
local TweenService = game:GetService("TweenService")
local gui = script.Parent
local TAU = math.pi * 2

local function find(p)
	local o = gui
	for part in string.gmatch(p, "[^/]+") do
		o = o and o:FindFirstChild(part)
	end
	return o
end

local function hash(i, k)
	local x = bit32.bxor((i * 374761393 + k * 668265263) % 4294967296, 0x5bd1e995)
	x = (bit32.bxor(x, bit32.rshift(x, 13)) * 1274126177) % 4294967296
	x = bit32.bxor(x, bit32.rshift(x, 16))
	return (x % 10000) / 10000
end

local function elasticOut(p)
	if p <= 0 then return 0 elseif p >= 1 then return 1 end
	return 2 ^ (-10 * p) * math.sin((p * 10 - 0.75) * TAU / 3) + 1
end
local function backOut(p) local c1 = 1.70158 local c3 = c1 + 1 return 1 + c3 * (p - 1) ^ 3 + c1 * (p - 1) ^ 2 end
local function quadOut(p) return 1 - (1 - p) * (1 - p) end
local function bounceOut(p)
	local n1, d1 = 7.5625, 2.75
	if p < 1 / d1 then return n1 * p * p
	elseif p < 2 / d1 then p = p - 1.5 / d1 return n1 * p * p + 0.75
	elseif p < 2.5 / d1 then p = p - 2.25 / d1 return n1 * p * p + 0.9375
	else p = p - 2.625 / d1 return n1 * p * p + 0.984375 end
end

local items = {}
local byObj = {}

local function baseTrans(o)
	local t = {}
	for _, x in ipairs(o:GetDescendants()) do
		if x:IsA("GuiObject") then t[x] = {x.BackgroundTransparency, (x:IsA("TextLabel") or x:IsA("TextButton") or x:IsA("TextBox")) and x.TextTransparency or nil, (x:IsA("ImageLabel") or x:IsA("ImageButton")) and x.ImageTransparency or nil} end
	end
	t[o] = {o.BackgroundTransparency, (o:IsA("TextLabel") or o:IsA("TextButton") or o:IsA("TextBox")) and o.TextTransparency or nil, (o:IsA("ImageLabel") or o:IsA("ImageButton")) and o.ImageTransparency or nil}
	return t
end

local function setAlpha(it, a)
	if it.lastA == a then return end
	it.lastA = a
	for x, b in pairs(it.trans) do
		if x.Parent then
			x.BackgroundTransparency = 1 - (1 - b[1]) * a
			if b[2] then x.TextTransparency = 1 - (1 - b[2]) * a end
			if b[3] then x.ImageTransparency = 1 - (1 - b[3]) * a end
		end
	end
end

-- Slanted shapes: a body plus two clipped, rotated caps, refitted when the size changes.
local function makeSlant(o, sl)
	local col, tr = o.BackgroundColor3, o.BackgroundTransparency
	local grad = o:FindFirstChild("NexusGradient")
	o.BackgroundTransparency = 1
	local box = Instance.new("Frame")
	box.Name = "NexusSlant" box.BackgroundTransparency = 1 box.Size = UDim2.fromScale(1, 1) box.ZIndex = 0 box.LayoutOrder = -2
	local function piece(parent)
		local f = Instance.new("Frame")
		f.BorderSizePixel = 0 f.BackgroundColor3 = col f.BackgroundTransparency = tr f.ZIndex = 0
		if grad then local g = grad:Clone() g.Parent = f end
		f.Parent = parent
		return f
	end
	local body = piece(box)
	body.Name = "Body"
	local clips, caps = {}, {}
	for s = 1, 2 do
		local c = Instance.new("Frame")
		c.Name = s == 1 and "Left" or "Right" c.BackgroundTransparency = 1 c.ClipsDescendants = true c.ZIndex = 0
		c.Parent = box
		clips[s] = c
		caps[s] = piece(c)
		caps[s].AnchorPoint = Vector2.new(0.5, 0.5)
	end
	box.Parent = o
	local th = math.rad(math.clamp(math.abs(sl), 1, 45))
	local g = sl > 0 and 1 or -1
	local function fit()
		local w, h = math.max(o.AbsoluteSize.X, 1), math.max(o.AbsoluteSize.Y, 1)
		local d = math.min(h * math.tan(th), w * 0.45)
		local dx = d / w
		body.Position = UDim2.fromScale(dx, 0) body.Size = UDim2.fromScale(1 - 2 * dx, 1)
		clips[1].Position = UDim2.fromScale(0, 0) clips[1].Size = UDim2.fromScale(dx, 1)
		clips[2].Position = UDim2.fromScale(1 - dx, 0) clips[2].Size = UDim2.fromScale(dx, 1)
		local a = math.atan2(d, h)
		local L = 2 * (h + d)
		local c, s = math.cos(a), math.sin(a)
		for k = 1, 2 do
			local sgn = k == 1 and 1 or -1
			local cx, cy = d / 2 + sgn * c * L / 2, h / 2 + sgn * g * s * L / 2
			caps[k].Position = UDim2.fromScale(cx / math.max(d, 0.01), cy / h)
			caps[k].Size = UDim2.fromScale(L / math.max(d, 0.01), L / h)
			caps[k].Rotation = g * math.deg(a)
		end
	end
	fit()
	o:GetPropertyChangedSignal("AbsoluteSize"):Connect(fit)
end

local function makeFx(it)
	local o, d = it.o, it.d
	if d.bg == 0 then return end
	if d.bg == 1 or d.bg == 2 then
		local g = o:FindFirstChild("NexusGradient") or Instance.new("UIGradient")
		if not g.Parent then
			g.Name = "NexusGradient"
			g.Color = ColorSequence.new({ColorSequenceKeypoint.new(0, d.c1), ColorSequenceKeypoint.new(0.5, d.c2), ColorSequenceKeypoint.new(1, d.c1)})
			o.BackgroundColor3 = Color3.new(1, 1, 1)
			g.Parent = o
		end
		it.grad = g
		return
	end
	local box = Instance.new("Frame")
	box.Name = "NexusFX"
	box.BackgroundTransparency = 1
	box.Size = UDim2.fromScale(1, 1)
	box.ClipsDescendants = true
	box.ZIndex = 0
	box.LayoutOrder = -1
	box.Parent = o
	it.fx = {}
	if d.bg >= 3 and d.bg <= 7 then
		for i = 0, 39 do
			local f = Instance.new("Frame")
			f.BorderSizePixel = 0
			f.AnchorPoint = Vector2.new(0.5, 0.5)
			f.BackgroundColor3 = d.bc
			f.ZIndex = 0
			if d.bg == 7 then
				local cols = {Color3.fromRGB(255,59,92), Color3.fromRGB(255,212,59), Color3.fromRGB(43,212,106), Color3.fromRGB(47,155,255), Color3.fromRGB(180,79,255)}
				f.BackgroundColor3 = cols[(i % 5) + 1]
			else
				local c = Instance.new("UICorner") c.CornerRadius = UDim.new(0.5, 0) c.Parent = f
			end
			if d.bg == 6 then
				f.BackgroundTransparency = 1
				local s = Instance.new("UIStroke") s.Color = d.bc s.Thickness = 2 s.Parent = f
			end
			f.Parent = box
			it.fx[i] = f
		end
	elseif d.bg == 8 then
		for i = 0, 13 do
			local f = Instance.new("Frame")
			f.BorderSizePixel = 0 f.BackgroundColor3 = d.bc f.BackgroundTransparency = 0.85 f.Rotation = 30
			f.AnchorPoint = Vector2.new(0.5, 0.5) f.Size = UDim2.fromScale(0.05, 3) f.ZIndex = 0
			f.Parent = box
			it.fx[i] = f
		end
	elseif d.bg == 9 then
		for i = 0, 2 do
			local f = Instance.new("Frame")
			f.BorderSizePixel = 0 f.BackgroundColor3 = d.bc f.BackgroundTransparency = 0.55 + 0.12 * i
			f.AnchorPoint = Vector2.new(0.5, 0) f.Size = UDim2.fromScale(1.6, 0.6) f.ZIndex = 0
			local c = Instance.new("UICorner") c.CornerRadius = UDim.new(0.5, 0) c.Parent = f
			f.Parent = box
			it.fx[i] = f
		end
	elseif d.bg == 10 then
		for i = 0, 19 do
			local f = Instance.new("Frame")
			f.BorderSizePixel = 0 f.BackgroundColor3 = d.bc f.BackgroundTransparency = 0.85 f.ZIndex = 0
			f.AnchorPoint = Vector2.new(0.5, 0.5)
			f.Size = i < 12 and UDim2.new(0, 1, 1, 0) or UDim2.new(1, 0, 0, 1)
			f.Parent = box
			it.fx[i] = f
		end
	end
end

local function particle(bg, i, u)
	local r1, r2, r3, r4 = hash(i, 1), hash(i, 2), hash(i, 3), hash(i, 4)
	if bg == 3 and i < 24 then
		local k = (u * 0.08 * (0.5 + r2) + r3) % 1
		return r1, 1.05 - k * 1.1, 4 + 7 * r4, math.sin(math.pi * k), 0
	elseif bg == 4 then
		return r1, r2, 2 + 3 * r3, 0.3 + 0.7 * (0.5 + 0.5 * math.sin(u * 2 * (0.5 + r3) + r4 * TAU)), 0
	elseif bg == 5 then
		local k = (u * 0.1 * (0.6 + r2) + r3) % 1
		return r1 + 0.03 * math.sin(u * 1.5 + r4 * TAU), k * 1.1 - 0.05, 3 + 4 * r4, 0.9, 0
	elseif bg == 6 and i < 16 then
		local k = (u * 0.07 * (0.5 + r2) + r3) % 1
		return r1 + 0.04 * math.sin(u * 2 + r4 * 6), 1.1 - k * 1.2, 10 + 18 * r4, 0.8, 0
	elseif bg == 7 and i < 36 then
		local k = (u * 0.15 * (0.6 + r2) + r3) % 1
		return r1 + 0.05 * math.sin(u + r4 * 6), k * 1.1 - 0.05, 8, 1, u * 200 * (r2 - 0.5)
	end
	return nil
end

local function stepFx(it, u)
	local d, o = it.d, it.o
	if it.grad then
		if d.bg == 1 then it.grad.Offset = Vector2.new(math.sin(u * 0.5) * 0.5, 0) else it.grad.Rotation = (u * 60) % 360 end
	end
	if not it.fx then return end
	local h = math.max(o.AbsoluteSize.Y, 1)
	local k = math.max(gui.AbsoluteSize.Y, 1) / 720
	if d.bg >= 3 and d.bg <= 7 then
		for i, f in pairs(it.fx) do
			local x, y, sz, a, r = particle(d.bg, i, u)
			if x then
				f.Visible = true
				f.Position = UDim2.fromScale(x, y)
				f.Size = UDim2.fromOffset(sz * k, (d.bg == 7 and sz * 1.5 or sz) * k)
				if d.bg ~= 6 then f.BackgroundTransparency = 1 - a end
				f.Rotation = r
			else
				f.Visible = false
			end
		end
	elseif d.bg == 8 then
		for i, f in pairs(it.fx) do f.Position = UDim2.fromScale(((i / 14 + u * 0.05) % 1) * 1.6 - 0.3, 0.5) end
	elseif d.bg == 9 then
		for i, f in pairs(it.fx) do f.Position = UDim2.fromScale(0.5 + 0.05 * math.sin(u * 0.7 + i), 0.72 + 0.06 * i + 0.03 * math.sin(u * 1.2 + i * 2)) end
	elseif d.bg == 10 then
		for i, f in pairs(it.fx) do
			if i < 12 then f.Position = UDim2.fromScale(((i / 12 + u * 0.03) % 1), 0.5) else f.Position = UDim2.fromScale(0.5, (((i - 12) / 8 + u * 0.03) % 1)) end
		end
	end
end

local function shineOf(it)
	if it.shine then return it.shine end
	local f = Instance.new("Frame")
	f.Name = "NexusShine" f.BorderSizePixel = 0 f.BackgroundColor3 = Color3.new(1, 1, 1) f.BackgroundTransparency = 0.6
	f.Size = UDim2.fromScale(0.22, 1.6) f.AnchorPoint = Vector2.new(0.5, 0.5) f.Rotation = 20 f.ZIndex = it.o.ZIndex + 2
	local g = Instance.new("UIGradient")
	g.Transparency = NumberSequence.new({NumberSequenceKeypoint.new(0, 1), NumberSequenceKeypoint.new(0.5, 0), NumberSequenceKeypoint.new(1, 1)})
	g.Parent = f
	f.Parent = it.o
	it.shine = f
	return f
end

local function ripple(o)
	local r = Instance.new("Frame")
	r.BackgroundColor3 = Color3.new(1, 1, 1) r.BackgroundTransparency = 0.6 r.BorderSizePixel = 0
	r.AnchorPoint = Vector2.new(0.5, 0.5) r.Position = UDim2.fromScale(0.5, 0.5) r.Size = UDim2.fromScale(0, 0) r.ZIndex = o.ZIndex + 3
	local c = Instance.new("UICorner") c.CornerRadius = UDim.new(0.5, 0) c.Parent = r
	local a = Instance.new("UIAspectRatioConstraint") a.Parent = r
	r.Parent = o
	local tw = TweenService:Create(r, TweenInfo.new(0.5, Enum.EasingStyle.Quad), {Size = UDim2.fromScale(2.5, 2.5), BackgroundTransparency = 1})
	tw:Play()
	tw.Completed:Connect(function() r:Destroy() end)
end

local function show(o, on)
	local it = byObj[o]
	if on then
		o.Visible = true
		if it then it.t0 = os.clock() it.closing = nil end
	elseif it and it.d.enter ~= 0 then
		it.closing = os.clock()
	else
		o.Visible = false
	end
end

for _, d in ipairs(D) do
	local o = find(d.p)
	if o then
		if d.sl ~= 0 then makeSlant(o, d.sl) end
		local lbl = o:FindFirstChild("NexusText") or o
		local it = {o = o, d = d, lbl = lbl, t0 = os.clock(), hover = 0, hoverT = 0, pos = o.Position, size = o.Size, rot = o.Rotation, color = o.BackgroundColor3, trans = baseTrans(o), text = (lbl:IsA("TextLabel") or lbl:IsA("TextButton")) and lbl.Text ~= "" and lbl.Text or nil}
		it.scale = Instance.new("UIScale")
		it.scale.Parent = o
		it.stroke = o:FindFirstChildOfClass("UIStroke")
		it.strokeT = it.stroke and it.stroke.Transparency or 1
		it.fill = o:FindFirstChild("Fill")
		it.fillW = it.fill and it.fill.Size.X.Scale or 0
		makeFx(it)
		table.insert(items, it)
		byObj[o] = it
		o.MouseEnter:Connect(function() it.hoverT = 1 end)
		o.MouseLeave:Connect(function() it.hoverT = 0 end)
		local function clicked()
			it.clickT = os.clock()
			if d.click == 2 then ripple(o) end
			if d.act ~= 0 then
				local t
				if d.act == 4 then t = o.Parent else t = gui:FindFirstChild(d.tgt, true) end
				if t and t:IsA("GuiObject") then
					if d.act == 1 then show(t, true)
					elseif d.act == 2 or d.act == 4 then show(t, false)
					else show(t, not t.Visible) end
				end
			end
		end
		if o:IsA("GuiButton") then
			o.Activated:Connect(clicked)
		else
			o.InputBegan:Connect(function(i)
				if i.UserInputType == Enum.UserInputType.MouseButton1 or i.UserInputType == Enum.UserInputType.Touch then clicked() end
			end)
		end
	end
end

RunService.RenderStepped:Connect(function(dt)
	local now = os.clock()
	local k = math.max(gui.AbsoluteSize.Y, 1) / 720
	local m = UIS:GetMouseLocation()
	local gs = gui.AbsoluteSize
	local scrX, scrY = math.clamp((m.X - gs.X / 2) / math.max(gs.X / 2, 1), -1, 1), math.clamp((m.Y - gs.Y / 2) / math.max(gs.Y / 2, 1), -1, 1)
	for _, it in ipairs(items) do
		local o, d = it.o, it.d
		if o.Parent and o.Visible then
			local sp = math.max(d.spd, 0.1)
			local te = now - it.t0 - d.dly
			local offx, offy, pxx, pxy, scale, rot, alpha, sx, sy, bright = 0, 0, 0, 0, 1, 0, 1, 1, 1, 0
			local len = it.text and utf8.len(it.text) or 0
			local dur = d.enter == 9 and math.max(len * 0.04, 0.3) / sp or (d.enter == 12 and 0.9 / sp or 0.5 / sp)
			local p = math.clamp(te / dur, 0, 1)
			if it.closing then p = 1 - math.clamp((now - it.closing) / (0.25 / sp), 0, 1) if p <= 0 then o.Visible = false it.closing = nil end end
			local e = d.enter
			if e == 1 then alpha = p
			elseif e == 2 then offy = (1 - quadOut(p)) * 0.6 alpha = p
			elseif e == 3 then offy = -(1 - quadOut(p)) * 0.6 alpha = p
			elseif e == 4 then offx = -(1 - quadOut(p)) * 0.6 alpha = p
			elseif e == 5 then offx = (1 - quadOut(p)) * 0.6 alpha = p
			elseif e == 6 then scale = math.max(backOut(p), 0)
			elseif e == 7 then local q = backOut(p) scale = math.max(q, 0) rot = (1 - q) * -180
			elseif e == 8 then offy = -(1 - bounceOut(p)) * 0.6
			elseif e == 9 and it.text then it.lbl.MaxVisibleGraphemes = p >= 1 and -1 or math.floor(p * len)
			elseif e == 10 then scale = 1 + (1 - quadOut(p)) * 1.5 alpha = p
			elseif e == 11 then sx = math.max(backOut(p), 0) alpha = math.min(p * 3, 1)
			elseif e == 12 then scale = math.max(elasticOut(p), 0)
			elseif e == 13 then local q = backOut(p) offy = -(1 - q) * 0.7 rot = (1 - p) * -12 alpha = math.min(p * 2, 1) end
			local u = math.max(te, 0) * sp
			local i = d.idle
			if i == 1 then scale = scale * (1 + 0.06 * math.sin(TAU * u / 1.2))
			elseif i == 2 then pxy = pxy - 8 * math.sin(TAU * u / 2)
			elseif i == 3 then rot = rot + 180 * u
			elseif i == 4 then rot = rot + 6 * math.sin(TAU * u / 0.5)
			elseif i == 5 and it.stroke then it.stroke.Color = d.glowc it.stroke.Transparency = 1 - (1 - math.min(it.strokeT, 0.6)) * (0.5 + 0.5 * math.sin(TAU * u / 1.4))
			elseif i == 6 then
				local c = Color3.fromHSV((u * 0.2) % 1, 0.75, 1)
				if it.text and o.BackgroundTransparency >= 0.99 then it.lbl.TextColor3 = c else o.BackgroundColor3 = c end
			elseif i == 7 then shineOf(it).Position = UDim2.fromScale(((u / 1.8) % 1) * 1.6 - 0.3, 0.5)
			elseif i == 8 then alpha = alpha * (0.35 + 0.65 * (0.5 + 0.5 * math.cos(TAU * u)))
			elseif i == 9 then
				local q = (u / 1.1) % 1
				scale = scale * (1 + 0.12 * math.exp(-((q - 0.08) / 0.05) ^ 2) + 0.08 * math.exp(-((q - 0.28) / 0.05) ^ 2))
			elseif i == 10 then rot = rot + 10 * math.sin(TAU * u / 1.6)
			elseif i == 11 and it.fill then it.fill.Size = UDim2.fromScale((u / 2) % 1, 1)
			elseif i == 12 then pxx = pxx + 2.5 * math.sin(u * 50) pxy = pxy + 2.5 * math.cos(u * 43)
			elseif i == 13 then local b = math.sin(TAU * u / 2.4) sx = sx * (1 + 0.04 * b) sy = sy * (1 - 0.04 * b)
			elseif i == 14 then local q = math.min(((u / 3) % 1) / 0.25, 1) sx = sx * math.max(math.abs(math.cos(TAU * q * 0.5)), 0.03)
			elseif i == 15 then local b = math.sin(TAU * u / 3) sx = sx * (1 - 0.07 * (0.5 + 0.5 * b)) sy = sy * (1 + 0.03 * b) rot = rot + 2.5 * b pxy = pxy - 3 * math.cos(TAU * u / 3) end
			it.hover = it.hover + (it.hoverT - it.hover) * math.min(dt * 14, 1)
			local h = it.hover
			if d.hover == 1 then scale = scale * (1 + 0.08 * h)
			elseif d.hover == 2 then scale = scale * (1 - 0.06 * h)
			elseif d.hover == 3 then pxy = pxy - 6 * h
			elseif d.hover == 4 then bright = 0.25 * h
			elseif d.hover == 5 then rot = rot + 4 * h
			elseif d.hover == 6 and h > 0.001 then
				local ap, as = o.AbsolutePosition, o.AbsoluteSize
				local rx = math.clamp((m.X - ap.X - as.X / 2) / math.max(as.X / 2, 1), -1, 1)
				local ry = math.clamp((m.Y - ap.Y - as.Y / 2) / math.max(as.Y / 2, 1), -1, 1)
				scale = scale * (1 + 0.04 * h) sx = sx * (1 - 0.08 * math.abs(rx) * h) sy = sy * (1 - 0.08 * math.abs(ry) * h)
				rot = rot + 3 * rx * ry * h pxx = pxx + 4 * rx * h pxy = pxy + 4 * ry * h
			elseif d.hover == 7 and it.stroke and i ~= 5 then it.stroke.Color = d.glowc it.stroke.Transparency = it.strokeT * (1 - h) end
			if d.px ~= 0 then pxx = pxx - d.px * scrX pxy = pxy - d.px * scrY end
			if it.clickT then
				local c = now - it.clickT
				if d.click == 1 and c < 0.3 then scale = scale * (1 - 0.1 * math.sin(math.pi * c / 0.3))
				elseif d.click == 3 and c < 0.4 then pxx = pxx + math.sin(c * 60) * 8 * (1 - c / 0.4)
				elseif d.click == 4 and c < 0.5 then rot = rot + 360 * quadOut(c / 0.5)
				elseif d.click == 5 and c < 0.8 then scale = scale * (1 + 0.15 * math.sin(c * 25) * math.exp(-c * 6))
				elseif d.click == 6 and c < 0.3 then bright = math.max(bright, 0.6 * (1 - c / 0.3))
				elseif d.click == 7 and c < 0.35 then scale = scale * (1 + 0.2 * math.sin(math.pi * c / 0.35)) end
			end
			if (bright > 0 or it.bright) and i ~= 6 then
				o.BackgroundColor3 = it.color:Lerp(Color3.new(1, 1, 1), bright)
				it.bright = bright > 0 or nil
			end
			if sx ~= 1 or sy ~= 1 or it.squashed then
				local b = it.size
				o.Size = UDim2.new(b.X.Scale * sx, b.X.Offset * sx, b.Y.Scale * sy, b.Y.Offset * sy)
				it.squashed = (sx ~= 1 or sy ~= 1) or nil
			end
			it.scale.Scale = scale
			o.Rotation = it.rot + rot
			o.Position = it.pos + UDim2.new(offx, pxx * k, offy, pxy * k)
			setAlpha(it, math.clamp(alpha, 0, 1))
			stepFx(it, u)
		end
	end
end)
"#;

// ------------------------------------------------------------------ tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_export_well_formed() {
        let mut d = Doc::default();
        for t in TEMPLATES {
            template(&mut d, t).unwrap();
        }
        assert!(d.els.len() > 60);
        let x = to_rbxmx(&d);
        assert_eq!(x.matches("<Item ").count(), x.matches("</Item>").count());
        assert!(x.contains("class=\"ScreenGui\""));
        assert!(x.contains("class=\"LocalScript\""));
        assert!(x.contains("UIGridLayout"));
        assert!(x.contains("rbxasset://fonts/families/LuckiestGuy.json"));
        // Every animated element is found by a path that exists.
        let names = export_names(&d);
        for i in 0..d.els.len() {
            let p = path_of(&d, &names, i);
            assert!(!p.is_empty());
        }
    }

    #[test]
    fn ai_commands_apply() {
        let mut d = Doc::default();
        let f = d.add(Kind::Frame, 0, Some("Shop"));
        let b = d.add(Kind::Button, 0, Some("Open"));
        apply_json(&mut d, b, &json!({"text": "SHOP", "on_click": "toggle", "target": "Shop", "enter": "slide_up", "idle": "pulse", "color": "#ff0000"})).unwrap();
        assert_eq!(d.els[b].action, 3);
        assert_eq!(d.els[b].enter, 2);
        assert_eq!(d.els[b].fill[0], 1.0);
        apply_json(&mut d, b, &json!({"parent": "Shop"})).unwrap();
        assert_eq!(d.els[b].parent, d.els[f].id);
        assert!(apply_json(&mut d, f, &json!({"parent": "Open"})).is_err());
        assert!(apply_json(&mut d, b, &json!({"idle": "nope"})).is_err());
        let x = to_rbxmx(&d);
        assert!(x.contains("p=\"Shop/Open\""));
    }

    #[test]
    fn binary_matches_xml() {
        let mut d = Doc::default();
        for t in TEMPLATES {
            template(&mut d, t).unwrap();
        }
        let xml = to_rbxmx(&d);
        let tree = xml_to_tree(&xml);
        assert_eq!(tree.nodes.len(), xml.matches("<Item ").count());
        assert_eq!(tree.nodes.iter().filter(|n| n.parent.is_none()).count(), 1);
        assert_eq!(tree.nodes[0].cls, "ScreenGui");
        let src = tree.nodes.iter().find(|n| n.cls == "LocalScript").unwrap();
        let has_src = src.props.iter().any(|(k, v)| *k == "Source" && matches!(v, crate::rbx_export::PV::Str(s) if s.contains("RenderStepped")));
        assert!(has_src);
        let b = to_rbxm(&d);
        if let Ok(p) = std::env::var("NEXUS_DUMP_RBXM") {
            std::fs::write(p, &b).unwrap();
        }
        assert!(b.starts_with(b"<roblox!"));
        assert!(b.ends_with(b"</roblox>"));
    }

    #[test]
    fn new_effects_export() {
        let mut d = Doc::default();
        let f = d.add(Kind::Frame, 0, Some("Card"));
        apply_json(&mut d, f, &json!({"color": "#ff0000", "color2": "#00ff00", "color3": "#0000ff", "slant": 15, "parallax": 12, "stagger": 0.1})).unwrap();
        let b = d.add(Kind::Button, 0, Some("Go"));
        apply_json(&mut d, b, &json!({"parent": "Card", "text": "GO", "text_color2": "#ffd84a", "outline_color": "#000000", "outline_thickness": 3, "bold": true, "italic": true, "font": "Oswald", "hover": "3d tilt", "click": "pop", "idle": "3d flip", "enter": "elastic", "stroke_color2": "#ffffff"})).unwrap();
        let b2 = d.add(Kind::Button, 0, Some("Go2"));
        apply_json(&mut d, b2, &json!({"parent": "Card"})).unwrap();
        let t = d.add(Kind::Input, 0, Some("Name"));
        apply_json(&mut d, t, &json!({"text": "Your name"})).unwrap();
        assert_eq!(Kind::parse("textbox"), Some(Kind::Input));
        assert!((stagger_delay(&d, &d.els[b2]) - 0.1).abs() < 1e-6);
        let x = to_rbxmx(&d);
        assert!(x.contains("class=\"TextBox\""));
        assert!(x.contains("<string name=\"PlaceholderText\">Your name</string>"));
        assert!(x.contains("NexusText"));
        assert!(x.contains("NexusTextGradient"));
        assert!(x.contains("NexusStrokeGradient"));
        assert!(x.contains("Oswald.json</url></Family><Weight>700</Weight><Style>Italic</Style>"));
        assert!(x.contains("sl=15, px=12"));
        assert!(x.contains("dly=0.1,"));
        // Slanted frames get no corner (pieces are made by the script).
        let card = x.split("class=\"Frame\"").nth(1).unwrap();
        assert!(!card.split("<Item class=\"TextButton\"").next().unwrap().contains("UICorner"));
        assert!(x.contains("makeSlant"));
        let bin = to_rbxm(&d);
        assert!(bin.starts_with(b"<roblox!"));
        // 3D flip squashes the width at times; hover tilt leans toward the pointer.
        let e = &d.els[b];
        let a = anim(e, 9.375, 0.0, None, 2, [0.0; 2], [0.0; 2]);
        assert!(a.sx < 0.5);
        let mut e2 = e.clone();
        e2.idle = 0;
        let a = anim(&e2, 10.0, 1.0, None, 2, [1.0, 0.0], [0.0; 2]);
        assert!(a.px[0] > 3.0 && a.sx < 1.0);
        let fr = &d.els[f];
        let a = anim(fr, 1.0, 0.0, None, 0, [0.0; 2], [1.0, 0.0]);
        assert!((a.px[0] + 12.0).abs() < 1e-4);
    }

    #[test]
    fn animation_settles() {
        let e = El { enter: 6, idle: 0, ..Default::default() };
        let a = anim(&e, 5.0, 0.0, None, 0, [0.0; 2], [0.0; 2]);
        assert!((a.scale - 1.0).abs() < 1e-4 && a.alpha == 1.0);
        let e = El { enter: 2, ..Default::default() };
        assert!(anim(&e, 0.0, 0.0, None, 0, [0.0; 2], [0.0; 2]).off[1] > 0.5);
    }
}
