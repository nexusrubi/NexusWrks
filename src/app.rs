//! Application state, 3D viewport (rendering, navigation, picking, gizmos) and input.

use crate::gfx::*;
use crate::anim::{AnimView, KeyDrag};
use crate::edit::{EditOp, EditState, SelMode};
use crate::scene::Interp;
use crate::sculpt::{Brushes, Mode, PaintBrush, SculptBrush, Stroke};
use crate::mesh::{apply_modifiers, wire_shape, EvalMesh};
use crate::scene::*;
use macroquad::prelude::*;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const IS_MOBILE: bool = cfg!(any(target_os = "android", target_os = "ios"));

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Select,
    Move,
    Rotate,
    Scale,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shading {
    Wire,
    Solid,
    Material,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PropTab {
    Tool,
    Bone,
    Game,
    Physics,
    Render,
    World,
    Object,
    Modifiers,
    Data,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Workspace {
    Layout,
    Modeling,
    Shading,
    Animation,
}

impl Workspace {
    pub const ALL: [Workspace; 4] = [Workspace::Layout, Workspace::Modeling, Workspace::Shading, Workspace::Animation];
    pub fn label(self) -> &'static str {
        match self {
            Workspace::Layout => "Layout",
            Workspace::Modeling => "Modeling",
            Workspace::Shading => "Shading",
            Workspace::Animation => "Animation",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MenuId {
    File,
    Edit,
    Render,
    Window,
    Help,
    View,
    Select,
    Add,
    Object,
    More,
    /// Phone layout: the ☰ menu with everything.
    Main,
    Workspace,
    Mode,
    Mesh,
    AddModifier,
    Sculpt,
    Paint,
    AnimEditor,
    Keys,
    Theme,
    Armature,
    Pose,
    /// Shift S.
    Snap,
    /// Ctrl A.
    Apply,
    /// Animator: presets, easing, reference video.
    AnimPresets,
    AnimEase,
    AnimVideo,
    /// Object > Boolean / Set Origin.
    ObjTools,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PanelId {
    Outliner,
    Props,
    Viewport,
    Other,
    Menu,
    Shortcuts,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Modal {
    None,
    Splash,
    Render,
    Shortcuts,
    TextInput,
    Open,
    Prefs,
    /// Team Create / multiplayer / Discord.
    Team,
    /// Script editor (game scripts).
    Script,
    /// Every tool, searchable (toolbox.rs).
    Tools,
    ImportImage,
    MeshGen,
    /// Import a model file (.rbxm, .rbxmx, .glb, .obj).
    ImportModel,
    /// Roblox Check results.
    RobloxCheck,
    /// Roblox UI Creator (uicreator_ui.rs).
    UiCreator,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    New,
    Demo,
    Quit,
    Undo,
    Redo,
    Duplicate,
    Delete,
    ParentToActive,
    InsertKey,
    ClearKeys,
    Render,
    /// Preferences > AI: connect ChatGPT, Claude...
    Ai,
    Ws(Workspace),
    ToggleSide,
    UiBigger,
    UiSmaller,
    Splash,
    Joystick,
    AiOutput,
    /// Open / close the Animator.
    Animator,
    AnimPreset(u8),
    AnimEase(Interp),
    AnimVideoPick,
    AnimVideoLink,
    AnimVideoFile(u8),
    AnimVideoView(u8),
    AnimVideoAlpha(u8),
    AnimVideoStartHere,
    AnimVideoRemove,
    Shortcuts,
    FrameAll,
    FrameSel,
    ViewAxis(Vec3),
    ViewCamera,
    AlignCamera,
    TogglePersp,
    Play,
    SelAll,
    SelNone,
    SelInvert,
    Add(Kind),
    Hide,
    UnhideAll,
    ClearLoc,
    ClearRot,
    ClearScale,
    Shade(Shading),
    Tool(Tool),
    ToggleSnap,
    ToggleAutokey,
    ToggleEdit,
    SelMode(SelMode),
    Edit(EditOp),
    ShadeSmooth(bool),
    Rename,
    Save,
    SaveAs,
    Open,
    ExportObj,
    ExportRoblox,
    ConvertToMesh,
    AddModifier(u8),
    Prefs,
    SetMode(Mode),
    Sculpt(SculptBrush),
    Paint(PaintBrush),
    SculptDetail,
    ToggleInvert,
    ToggleSymmetry,
    NewTexture,
    SaveTexture,
    Anim(AnimView),
    KeyInterp(Interp),
    DeleteKeys,
    SelectAllKeys,
    Theme(u8),
    AddHumanRig,
    /// Roblox character rig: false = R6, true = R15.
    AddRobloxRig(bool),
    AddPart(crate::physics::Part),
    /// Start / stop the physics playtest (F5).
    PhysPlay,
    /// Play the game (F5): player character, behaviours, scripts, physics.
    GamePlay,
    AddGamePart(crate::game::GamePart),
    /// A ready-made build from `blueprints` (what, params as JSON text).
    AddBuild(&'static str, &'static str),
    NewGame,
    Team,
    PhysEnable,
    PhysRemove,
    BoneExtrude,
    BoneAdd,
    ParentArmature,
    ClearParent,
    ClearPose,
    /// Opens a menu (from the Tools window).
    OpenMenu(MenuId),
    /// The Tools window (F3).
    Tools,
    ImportImage,
    /// Import window with a role picked (index into its role buttons).
    ImportAs(u8),
    MeshGen,
    /// Makes one generated mesh (index into meshgen::KINDS).
    Generate(u8),
    RobloxMesh,
    JoinMeshes,
    CopyCrashReport,
    ImportModel,
    ExportGlb,
    UiCreator,
    RobloxCheck,
    SnapStuds,
    /// Roblox part types: 0 wedge, 1 corner wedge, 2 spawn, 3 seat, 4 truss.
    AddRobloxPart(u8),
    /// Boolean: 0 union, 1 difference, 2 intersect.
    Boolean(u8),
    /// Join selected meshes into the active one (Ctrl J).
    JoinObjects,
    /// Set Origin: 0 geometry, 1 3D cursor, 2 geometry to origin, 3 bottom.
    SetOrigin(u8),
    /// Apply Transform: 0 all, 1 location, 2 rotation, 3 scale, 4 rotation & scale.
    ApplyXform(u8),
    /// Snap: 0 cursor to selected, 1 selection to cursor, 2 cursor to origin, 3 selection to grid.
    Snap(u8),
}

pub enum MenuItem {
    Item(&'static str, &'static str, Action),
    Header(&'static str),
    Sep,
}

/// Orbit ("turntable") navigation, Z-up like Blender.
#[derive(Clone, Copy)]
pub struct OrbitView {
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub dist: f32,
    pub ortho: bool,
    /// Set when an axis view switched to orthographic automatically.
    pub auto_ortho: bool,
    pub cam_view: bool,
    pub axis_name: Option<&'static str>,
}

impl OrbitView {
    pub fn default_view() -> Self {
        OrbitView {
            target: Vec3::ZERO,
            yaw: -42.0,
            pitch: 14.0,
            dist: 24.0,
            ortho: false,
            auto_ortho: false,
            cam_view: false,
            axis_name: None,
        }
    }
    pub fn dir(&self) -> Vec3 {
        let (y, p) = (self.yaw.to_radians(), self.pitch.to_radians());
        vec3(p.cos() * y.cos(), p.cos() * y.sin(), p.sin())
    }
    pub fn eye(&self) -> Vec3 {
        self.target + self.dir() * self.dist
    }
}

pub const FOVY: f32 = 0.70;

/// Everything needed to draw / project for one 3D view.
pub struct RenderView {
    pub cam: Camera3D,
    pub m: Mat4,
    pub inv: Mat4,
    pub vp: Rect,
    pub eye: Vec3,
    pub fwd: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub ortho: bool,
}

impl RenderView {
    pub fn new(vp: Rect, eye: Vec3, target: Vec3, up: Vec3, fovy: f32, ortho: bool) -> Self {
        let dpi = screen_dpi_scale();
        let sh = screen_height();
        let cam = Camera3D {
            position: eye,
            target,
            up,
            fovy,
            aspect: Some(vp.w.max(1.0) / vp.h.max(1.0)),
            projection: if ortho { Projection::Orthographics } else { Projection::Perspective },
            render_target: None,
            viewport: Some((
                (vp.x * dpi).round() as i32,
                ((sh - vp.y - vp.h) * dpi).round() as i32,
                (vp.w * dpi).round().max(1.0) as i32,
                (vp.h * dpi).round().max(1.0) as i32,
            )),
            z_near: if ortho { -500.0 } else { 0.05 },
            z_far: 1000.0,
        };
        let m = cam.matrix();
        let fwd = (target - eye).normalize();
        let right = fwd.cross(up).normalize();
        let up2 = right.cross(fwd).normalize();
        RenderView { cam, m, inv: m.inverse(), vp, eye, fwd, right, up: up2, ortho }
    }

    pub fn project(&self, p: Vec3) -> Option<Vec2> {
        let c = self.m * p.extend(1.0);
        if c.w <= 1e-5 {
            return None;
        }
        let n = c.truncate() / c.w;
        Some(vec2(self.vp.x + (n.x + 1.0) * 0.5 * self.vp.w, self.vp.y + (1.0 - n.y) * 0.5 * self.vp.h))
    }

    pub fn ray(&self, s: Vec2) -> (Vec3, Vec3) {
        let nx = (s.x - self.vp.x) / self.vp.w * 2.0 - 1.0;
        let ny = 1.0 - (s.y - self.vp.y) / self.vp.h * 2.0;
        let a = self.inv.project_point3(vec3(nx, ny, -1.0));
        let b = self.inv.project_point3(vec3(nx, ny, 1.0));
        (a, (b - a).normalize())
    }

    /// World units per screen pixel at point `p`.
    pub fn wpp(&self, p: Vec3) -> f32 {
        if self.ortho {
            self.cam.fovy / self.vp.h
        } else {
            let depth = (p - self.eye).dot(self.fwd).max(0.01);
            2.0 * depth * (self.cam.fovy / 2.0).tan() / self.vp.h
        }
    }

    pub fn view_dir_at(&self, p: Vec3) -> Vec3 {
        if self.ortho {
            self.fwd
        } else {
            (p - self.eye).normalize_or_zero()
        }
    }
}

/// NEXUS_PERF=1: prints average CPU milliseconds per frame for named sections.
pub fn perf_log(name: &'static str, secs: f64) {
    use std::cell::RefCell;
    thread_local! {
        static ON: bool = std::env::var("NEXUS_PERF").is_ok();
        static ACC: RefCell<Vec<(&'static str, f64, u32)>> = RefCell::new(Vec::new());
    }
    if !ON.with(|o| *o) {
        return;
    }
    ACC.with(|a| {
        let mut a = a.borrow_mut();
        match a.iter_mut().find(|e| e.0 == name) {
            Some(e) => {
                e.1 += secs;
                e.2 += 1;
            }
            None => a.push((name, secs, 1)),
        }
        if name == "frame" && a.iter().find(|e| e.0 == "frame").is_some_and(|e| e.2 >= 120) {
            let line: Vec<String> = a.iter().map(|e| format!("{} {:.2}ms", e.0, e.1 * 1000.0 / e.2 as f64)).collect();
            eprintln!("perf: {}", line.join(", "));
            a.clear();
        }
    });
}

/// Batches coloured triangles into meshes small enough for macroquad's buffers.
pub struct Batch {
    verts: Vec<Vertex>,
    idx: Vec<u16>,
    pub texture: Option<Texture2D>,
}

impl Batch {
    pub fn new() -> Self {
        Batch { verts: Vec::with_capacity(3000), idx: Vec::with_capacity(3000), texture: None }
    }
    pub fn tri(&mut self, a: Vec3, b: Vec3, c: Vec3, col: Color) {
        if self.verts.len() + 3 > 2400 {
            self.flush();
        }
        let base = self.verts.len() as u16;
        for p in [a, b, c] {
            self.verts.push(Vertex::new2(p, Vec2::ZERO, col));
        }
        self.idx.extend_from_slice(&[base, base + 1, base + 2]);
    }
    pub fn tri3(&mut self, p: [Vec3; 3], c: [Color; 3]) {
        if self.verts.len() + 3 > 2400 {
            self.flush();
        }
        let base = self.verts.len() as u16;
        for i in 0..3 {
            self.verts.push(Vertex::new2(p[i], Vec2::ZERO, c[i]));
        }
        self.idx.extend_from_slice(&[base, base + 1, base + 2]);
    }
    pub fn tri_uv(&mut self, p: [Vec3; 3], uv: [Vec2; 3], c: [Color; 3]) {
        if self.verts.len() + 3 > 2400 {
            self.flush();
        }
        let base = self.verts.len() as u16;
        for i in 0..3 {
            self.verts.push(Vertex::new2(p[i], uv[i], c[i]));
        }
        self.idx.extend_from_slice(&[base, base + 1, base + 2]);
    }
    pub fn quad(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3, col: Color) {
        self.tri(a, b, c, col);
        self.tri(a, c, d, col);
    }
    pub fn flush(&mut self) {
        if self.verts.is_empty() {
            return;
        }
        let mesh = Mesh { vertices: std::mem::take(&mut self.verts), indices: std::mem::take(&mut self.idx), texture: self.texture.clone() };
        draw_mesh(&mesh);
        self.verts = mesh.vertices;
        self.idx = mesh.indices;
        self.verts.clear();
        self.idx.clear();
    }
}

pub struct TDrag {
    pub tool: Tool,
    pub axis: Option<usize>,
    pub start_mouse: Vec2,
    pub last_mouse: Vec2,
    pub center_s: Vec2,
    pub starts: Vec<(usize, Vec3, Vec3, Vec3)>,
    pub len_world: f32,
    pub axis_s: Vec2,
    pub axis_len_s: f32,
    pub right: Vec3,
    pub up: Vec3,
    pub wpp: f32,
    pub acc_angle: f32,
    pub toward_viewer: bool,
    pub view_axis: Vec3,
    /// Edit mode: (vertex index, start world position), object inverse matrix, pivot.
    pub edit_starts: Vec<(usize, Vec3)>,
    pub edit_inv: Mat4,
    pub pivot: Vec3,
    /// Pose Mode bones being transformed.
    pub rig: Option<crate::rig::RigDrag>,
}

pub enum Drag {
    None,
    Pending { origin: PanelId, hit_selected: bool },
    Orbit,
    Pan,
    Transform(Box<TDrag>),
    NavOrbit,
    NavZoom,
    NavPan,
    Field { id: String, start_val: f32, start_x: f32 },
    Scroll(PanelId),
    Scrub,
    /// Sculpt / texture paint stroke.
    Stroke,
    /// Dope Sheet / Graph Editor key drag.
    Keys(Box<KeyDrag>),
    /// Dragging a part during the physics playtest.
    Grab,
    /// Animator: posing a body part.
    Pose,
}

pub struct FieldPress {
    pub id: String,
}

/// Per-frame pointer state.
/// Fingers that were on the screen when the app went away. Their "lifted"
/// never arrives, so they're ignored until the system drops them.
static STALE_TOUCHES: std::sync::Mutex<Vec<u64>> = std::sync::Mutex::new(Vec::new());

/// The fingers on the screen now (without ones left over from before leaving the app).
pub fn live_touches() -> Vec<Touch> {
    let stale = STALE_TOUCHES.lock().map(|s| s.clone()).unwrap_or_default();
    let mut ts = touches();
    if !stale.is_empty() {
        ts.retain(|t| !stale.contains(&t.id));
    }
    ts
}

#[derive(Default)]
pub struct Pointer {
    pub pos: Vec2,
    pub last: Vec2,
    pub delta: Vec2,
    pub down: bool,
    pub pressed: bool,
    pub released: bool,
    pub press_pos: Vec2,
    pub moved: bool,
    pub cancel: bool,
    pub wheel: f32,
    pub button: Option<MouseButton>,
    pub touch: bool,
    pub gesture: bool,
    pub g_center: Vec2,
    pub g_spread: f32,
    pub gesture_vp: bool,
}

#[derive(Clone, Copy, Default)]
pub struct Layout {
    pub s: f32,
    pub narrow: bool,
    pub top: Rect,
    pub viewport: Rect,
    pub timeline: Rect,
    pub status: Rect,
    pub outliner: Rect,
    pub props: Rect,
    /// Narrow layout: the tabbed panel area holding outliner/properties.
    pub bottom: Rect,
    /// Phone on its side: one icon bar on top, a side rail on the right, and
    /// the Outliner / Properties as a floating panel over the 3D view.
    pub phone: bool,
    pub rail: Rect,
}

#[derive(Clone, Copy, PartialEq)]
pub enum PrefTab { Display, Local, Hosted }

pub struct App {
    pub pref_tab: PrefTab,
    pub scene: Scene,
    pub view: OrbitView,
    pub tool: Tool,
    pub shading: Shading,
    pub ws: Workspace,
    pub prop_tab: PropTab,
    pub narrow_tab: PanelId,
    pub side_visible: bool,
    /// Phone layout: which floating panel is open (Outliner or Props).
    pub phone_panel: Option<PanelId>,
    pub snap: bool,
    pub autokey: bool,
    pub frame: i32,
    pub frame_f: f32,
    pub frame_start: i32,
    pub frame_end: i32,
    pub fps: f32,
    pub playing: bool,
    pub res: (f32, f32),
    pub world_color: Color,
    pub world_strength: f32,
    pub undo: Vec<Scene>,
    pub redo: Vec<Scene>,
    pub menu: Option<(MenuId, Vec2)>,
    pub menu_rect: Option<Rect>,
    pub modal: Modal,
    pub toast: Option<(String, f64)>,
    /// Android: the "Exported" card (file name, when) with its Share button.
    pub export_card: Option<(String, f64)>,
    pub ptr: Pointer,
    pub drag: Drag,
    pub field_press: Option<FieldPress>,
    pub layer: i8,
    pub lay: Layout,
    pub overlay_rects: Vec<Rect>,
    pub next_overlay_rects: Vec<Rect>,
    pub scroll: HashMap<u8, f32>,
    pub collapsed: HashSet<&'static str>,
    pub eval_cache: RefCell<HashMap<u64, (u64, Rc<EvalMesh>)>>,
    /// Built triangles per object for the scene shader (see gpu.rs).
    pub gpu_cache: RefCell<HashMap<u64, crate::gpu::GpuMesh>>,
    pub scene_mat: Option<Material>,
    /// Frames in a row that panicked (see `frame`).
    pub panic_streak: u32,
    /// Image downloads in progress (see image_import.rs).
    pub image_jobs: Vec<crate::image_import::Job>,
    pub uic: crate::uicreator_ui::Editor,
    /// Running AI jobs while the phone app is in the background (background.rs).
    pub in_background: bool,
    pub bg: crate::background::State,
    /// Recent failed image imports (for the AI).
    pub image_errors: Vec<String>,
    /// Picture-to-mesh detail (1-5) and thickness/height for the next import.
    pub import_detail: u32,
    pub import_role: crate::image_import::Role,
    pub import_proj: crate::image_import::Projection,
    /// Tools window search text.
    pub tool_query: String,
    pub gen_detail: u32,
    pub gen_seed: u32,
    pub import_depth: f32,
    /// The last caught error, for the AI's status and bug reports.
    pub last_crash: Option<String>,
    pub frame_no: u64,
    pub edit: Option<EditState>,
    /// The 3D cursor (Shift S snaps it; Spin and Set Origin use it).
    pub cursor3d: Vec3,
    /// Armature Edit / Pose Mode.
    pub rig: Option<crate::rig::RigState>,
    /// Running physics playtest.
    pub phys: Option<crate::physics::PhysSim>,
    pub phys_world: crate::physics::PhysWorld,
    pub fx: crate::fx::Fx,
    pub sounds: Option<crate::sfx::SoundBank>,
    /// Synthesised timeline sounds (by recipe and pitch).
    /// False until the first played frame (so a sound on the start frame plays).
    pub play_started: bool,
    pub clip_cache: std::collections::HashMap<String, macroquad::audio::Sound>,
    pub sounds_this_frame: u32,
    // Game maker
    pub game: Option<crate::game::GameRun>,
    pub game_settings: crate::game::GameSettings,
    pub pending_touch: Vec<(u64, u32)>,
    pub script_edit: Option<crate::game_ui::ScriptEditor>,
    /// Behaviour whose text the text box edits: (object uid, behaviour index).
    pub beh_edit: Option<(u64, usize)>,
    // Multiplayer / Discord
    pub net: Option<crate::net::Net>,
    pub player_name: String,
    pub account: crate::account::Account,
    /// While a scrolled panel draws: only this part of it takes clicks.
    pub clip_r: Option<Rect>,
    pub relay_addr: String,
    pub join_code: String,
    pub discord_webhook: String,
    pub discord_announce: bool,
    pub discord_tx: std::sync::mpsc::Sender<String>,
    pub discord_rx: std::sync::mpsc::Receiver<String>,
    pub fonts: Fonts,
    pub logo: Texture2D,
    pub logo_small: Texture2D,
    pub ui_zoom: f32,
    /// Safe-area insets in pixels (left, top, right, bottom): notch, home bar.
    pub safe: [f32; 4],
    /// Scroll offset and last content height of the open window (modal).
    pub modal_scroll: f32,
    /// Multiplayer window: show the advanced options.
    pub mp_more: bool,
    pub modal_content_h: f32,
    pub quit: bool,
    pub nav_press: u8,
    /// Right edge of the viewport toolbar (previous frame), for placing overlay text.
    pub toolbar_right: f32,
    /// Phone/tablet sizing (always on Android/iOS; NEXUS_MOBILE=1 previews it on desktop).
    pub mobile: bool,
    /// On-screen joystick to move around the 3D view (on by default on phones and tablets).
    pub joystick_on: bool,
    /// The joystick is being held: (which control: 0 stick, 1 up, 2 down).
    pub joy_hold: Option<u8>,
    /// Joystick: where the stick's base sits while held (it follows the thumb).
    pub joy_origin: Option<Vec2>,
    /// Smoothed fly speed of the view (joystick and WASD), so it glides.
    pub joy_vel: Vec3,
    /// Right mouse held in the 3D view: (where, flew with WASD). The context menu
    /// opens on release unless it was used to fly.
    pub rmb_fly: Option<(Vec2, bool)>,
    /// When the last frame started (to spot coming back from the background).
    pub last_frame_at: f64,
    // Files
    pub current_file: Option<String>,
    /// What connected AIs are doing (aioutput.rs).
    pub ai_feed: crate::aioutput::AiFeed,
    /// Saved projects listed on the home screen (read when it opens).
    pub home_files: Option<Vec<crate::files::FileEntry>>,
    pub text_input: String,
    pub text_purpose: crate::files::TextPurpose,
    pub open_confirm: Option<String>,
    // Rendering
    pub engine_pt: bool,
    pub pt_samples: u32,
    pub pt_bounces: u32,
    pub res_pct: f32,
    pub pt_job: Option<crate::pathtrace::Job>,
    // AI control
    pub mcp: Option<crate::mcp::McpServer>,
    pub hosted: crate::hosted::Hosted,
    pub mcp_lan: bool,
    /// Modal shown in the previous frame (a modal opened by this frame's click must not close on the same release).
    pub prev_modal: Modal,
    // Sculpt / Texture Paint
    pub sculpt_obj: Option<usize>,
    pub paint_obj: Option<usize>,
    pub stroke: Option<Stroke>,
    pub brushes: Brushes,
    pub tex_cache: RefCell<HashMap<u64, (u64, Texture2D)>>,
    // Animation editors
    pub anim_view: AnimView,
    /// The Animator (animator.rs), while open.
    pub animator: Option<crate::animator::Animator>,
    /// A reference video being read.
    pub video_job: Option<crate::videoref::VideoJob>,
    /// The next AI screenshot is a grid of this many video frames.
    pub video_sheet: Option<usize>,
    pub sel_keys: HashSet<(u64, i32)>,
    pub graph_mask: u16,
    pub graph_range: Option<(f32, f32)>,
    pub key_drag_undo: bool,
    pub pending_shots: Vec<(serde_json::Value, u32, std::sync::mpsc::Sender<serde_json::Value>)>,
}

pub fn hit(r: Rect, p: Vec2) -> bool {
    p.x >= r.x && p.y >= r.y && p.x < r.x + r.w && p.y < r.y + r.h
}

impl App {
    pub fn new() -> Self {
        let logo = Texture2D::from_file_with_format(include_bytes!("../assets/logo_512.png"), Some(ImageFormat::Png));
        logo.set_filter(FilterMode::Linear);
        let logo_small = Texture2D::from_file_with_format(include_bytes!("../assets/logo_128.png"), Some(ImageFormat::Png));
        logo_small.set_filter(FilterMode::Linear);
        let (dtx, drx) = std::sync::mpsc::channel();
        let mut app = App {
            scene: Scene::default_scene(),
            view: OrbitView::default_view(),
            tool: Tool::Move,
            shading: Shading::Solid,
            ws: Workspace::Layout,
            prop_tab: PropTab::Object,
            narrow_tab: PanelId::Props,
            side_visible: true,
            phone_panel: None,
            snap: false,
            autokey: false,
            frame: 1,
            frame_f: 1.0,
            frame_start: 1,
            frame_end: 120,
            fps: 24.0,
            playing: false,
            res: (1920.0, 1080.0),
            world_color: hex(0x303845),
            world_strength: 1.0,
            undo: Vec::new(),
            redo: Vec::new(),
            menu: None,
            menu_rect: None,
            modal: Modal::Splash,
            toast: None,
            export_card: None,
            ptr: Pointer::default(),
            drag: Drag::None,
            field_press: None,
            layer: 0,
            lay: Layout::default(),
            overlay_rects: Vec::new(),
            next_overlay_rects: Vec::new(),
            scroll: HashMap::new(),
            collapsed: HashSet::new(),
            eval_cache: RefCell::new(HashMap::new()),
            gpu_cache: RefCell::new(HashMap::new()),
            panic_streak: 0,
            image_jobs: Vec::new(),
            uic: Default::default(),
            in_background: false,
            bg: Default::default(),
            image_errors: Vec::new(),
            import_detail: 3,
            import_role: crate::image_import::Role::Plane,
            import_proj: crate::image_import::Projection::Front,
            tool_query: String::new(),
            gen_detail: 3,
            gen_seed: (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(1) | 1),
            import_depth: 0.0,
            last_crash: crate::crash::previous(),
            scene_mat: if std::env::var("NEXUS_CPU_SHADE").is_ok() { None } else { crate::gpu::scene_material() },
            frame_no: 0,
            edit: None,
            cursor3d: Vec3::ZERO,
            fonts: Fonts::load(),
            logo,
            logo_small,
            ui_zoom: 1.0,
            safe: [0.0; 4],
            modal_scroll: 0.0,
            mp_more: false,
            modal_content_h: 0.0,
            quit: false,
            nav_press: 0,
            toolbar_right: 50.0,
            mobile: IS_MOBILE || std::env::var("NEXUS_MOBILE").map_or(false, |v| v == "1"),
            joystick_on: IS_MOBILE || std::env::var("NEXUS_MOBILE").map_or(false, |v| v == "1"),
            joy_hold: None,
            joy_origin: None,
            joy_vel: Vec3::ZERO,
            rmb_fly: None,
            last_frame_at: 0.0,
            current_file: None,
            ai_feed: Default::default(),
            home_files: None,
            text_input: String::new(),
            text_purpose: crate::files::TextPurpose::SaveAs,
            open_confirm: None,
            engine_pt: true,
            pt_samples: 32,
            pt_bounces: 4,
            res_pct: 50.0,
            pt_job: None,
            mcp: None,
            hosted: Default::default(),
            mcp_lan: false,
            pref_tab: PrefTab::Display,
            pending_shots: Vec::new(),
            prev_modal: Modal::Splash,
            sculpt_obj: None,
            rig: None,
            phys: None,
            phys_world: Default::default(),
            fx: Default::default(),
            sounds: None,
            clip_cache: Default::default(),
            play_started: false,
            sounds_this_frame: 0,
            game: None,
            game_settings: Default::default(),
            pending_touch: Vec::new(),
            script_edit: None,
            beh_edit: None,
            net: None,
            player_name: String::new(),
            account: Default::default(),
            clip_r: None,
            relay_addr: String::new(),
            join_code: String::new(),
            discord_webhook: String::new(),
            discord_announce: false,
            discord_tx: dtx,
            discord_rx: drx,
            paint_obj: None,
            stroke: None,
            brushes: Brushes::default(),
            tex_cache: RefCell::new(HashMap::new()),
            anim_view: AnimView::Timeline,
            animator: None,
            video_job: None,
            video_sheet: None,
            sel_keys: HashSet::new(),
            graph_mask: 0b000_111_111,
            graph_range: None,
            key_drag_undo: false,
        };
        app.load_prefs();
        if app.hosted.on {
            app.hosted.start();
        }
        // The AI (MCP) server is on by default on desktop; phones turn it on in Preferences.
        let mcp_env = std::env::var("NEXUS_MCP").ok();
        if mcp_env.as_deref() == Some("lan") {
            app.start_mcp(true);
        } else if mcp_env.as_deref() != Some("0") && !IS_MOBILE {
            app.start_mcp(false);
        }
        app
    }

    // ------------------------------------------------------------------ frame

    pub fn frame(&mut self) {
        let t0 = std::time::Instant::now();
        // A bug in one frame must never close the app (on phones a panic
        // otherwise kills it): catch it, log it, reset what was in progress
        // and keep going.
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.frame_inner()));
        match r {
            Ok(()) => self.panic_streak = 0,
            Err(_) => self.recover_from_panic(),
        }
        perf_log("frame", t0.elapsed().as_secs_f64());
    }

    fn recover_from_panic(&mut self) {
        let msg = crate::crash::take_last().unwrap_or_else(|| "unknown error".into());
        self.panic_streak += 1;
        // Undo half-done drawing state.
        clip(None);
        gl_use_default_material();
        set_default_camera();
        // Drop whatever was in progress.
        self.drag = Drag::None;
        self.menu = None;
        if self.panic_streak >= 3 {
            // The same thing keeps failing: get back to a plain editor.
            self.modal = Modal::None;
            self.game = None;
            self.phys = None;
            self.gpu_cache.borrow_mut().clear();
            if self.panic_streak >= 6 {
                // Fall back to the CPU viewport, the oldest and safest path.
                self.scene_mat = None;
            }
        }
        self.last_crash = Some(msg);
        if self.panic_streak == 1 || self.panic_streak == 3 {
            self.toast("Something went wrong; Zalinius caught it and kept going (Help > Copy crash report)");
        }
    }

    fn frame_inner(&mut self) {
        self.frame_no += 1;
        self.mcp_poll();
        self.background_update(true);
        self.image_poll();
        self.take_dropped_files();
        if self.frame_no == 20 {
            // 90/120 Hz screens: ask for their fastest mode (otherwise phones sit at 60).
            if let Some(hz) = crate::share::high_refresh() {
                eprintln!("display: {hz:.0} Hz");
            }
        }
        if self.frame_no == 30 {
            if let Some(e) = crate::crash::take_new() {
                let short: String = e.chars().take(90).collect();
                self.toast(format!("Zalinius hit an error last time: {short} (Help > Copy crash report to send it)"));
            }
        }
        self.net_poll();
        self.discord_poll();
        self.account_poll();
        if self.game.is_some() {
            return self.frame_game();
        }
        if let Some(j) = &mut self.pt_job {
            j.poll();
        }
        let t = std::time::Instant::now();
        self.read_input();
        self.lay = self.compute_layout();
        if self.video_job.is_some() && self.frame_no % 8 == 0 {
            self.poll_video();
        }
        self.keyboard();
        self.gestures();
        self.viewport_press();
        self.update_drag();
        self.tick_animation();
        // Children follow parents moved by hand, by the AI or by animation.
        self.scene.update_parents();
        self.sounds_this_frame = 0;
        if self.phys.is_some() {
            self.phys_frame(get_frame_time());
        } else {
            self.fx_update(get_frame_time());
        }
        // Emitters (campfires, fountains...) also run in the editor and playtests.
        self.game_emitters();
        perf_log("update", t.elapsed().as_secs_f64());

        clear_background(Theme::gap());
        self.next_overlay_rects.clear();
        self.layer = 0;
        // The render screen is fullscreen: skip the editor so its depth buffer stays clean.
        // The home screen is a page of its own: no editor behind it.
        if self.modal != Modal::Render && self.modal != Modal::Splash {
            let t = std::time::Instant::now();
            self.draw_viewport();
            perf_log("viewport", t.elapsed().as_secs_f64());
            let t = std::time::Instant::now();
            self.draw_top_bar();
            perf_log("top", t.elapsed().as_secs_f64());
            let t = std::time::Instant::now();
            self.draw_panels();
            perf_log("panels", t.elapsed().as_secs_f64());
            let t = std::time::Instant::now();
            if self.animator.is_some() {
                self.draw_animator();
            } else {
                self.draw_timeline();
            }
            self.draw_status();
            if self.lay.phone {
                self.draw_rail();
            }
            perf_log("timeline", t.elapsed().as_secs_f64());
        }
        self.layer = 1;
        self.draw_menu();
        self.layer = 2;
        self.draw_modal();
        self.prev_modal = self.modal;
        self.draw_toast();
        self.overlay_rects = std::mem::take(&mut self.next_overlay_rects);
        let t = std::time::Instant::now();
        self.mcp_capture();
        perf_log("capture", t.elapsed().as_secs_f64());

        if self.ptr.released || !self.ptr.down {
            self.finish_drag();
            self.field_press = None;
        }
    }

    /// Play mode: the game fills the screen.
    fn frame_game(&mut self) {
        self.read_input();
        self.lay = self.compute_layout();
        self.sounds_this_frame = 0;
        if self.modal == Modal::None {
            self.game_hud_input();
            if is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::F5) {
                let client = self.game.as_ref().map_or(false, |g| g.client);
                self.game_stop(!client);
            }
            if is_key_pressed(KeyCode::Enter) && self.net.is_some() {
                self.begin_text(crate::files::TextPurpose::Chat, String::new());
            }
        } else if self.modal != Modal::TextInput && is_key_pressed(KeyCode::Escape) {
            self.close_modal();
        }
        if self.game.is_some() {
            self.game_frame(get_frame_time());
        }
        clear_background(BLACK);
        self.next_overlay_rects.clear();
        self.layer = 0;
        if self.game.is_some() {
            self.draw_game();
        }
        self.layer = 2;
        self.draw_modal();
        self.prev_modal = self.modal;
        self.overlay_rects = std::mem::take(&mut self.next_overlay_rects);
        self.mcp_capture();
        if self.ptr.released || !self.ptr.down {
            self.drag = Drag::None;
            self.field_press = None;
        }
    }

    /// Back from the background (or a long stall): forget every finger and
    /// half-done drag, so the next touch starts clean.
    fn reset_touch_state(&mut self) {
        let ids: Vec<u64> = touches().iter().map(|t| t.id).collect();
        if let Ok(mut s) = STALE_TOUCHES.lock() {
            *s = ids;
        }
        let p = &mut self.ptr;
        p.down = false;
        p.pressed = false;
        p.released = false;
        p.moved = false;
        p.gesture = false;
        p.gesture_vp = false;
        p.cancel = true;
        p.button = None;
        if matches!(self.drag, Drag::Transform(_)) {
            // A move/rotate/scale left half done: put things back.
            if let Drag::Transform(td) = &self.drag {
                for (i, pos, r, sc) in td.starts.clone() {
                    if let Some(o) = self.scene.objects.get_mut(i) {
                        o.pos = pos;
                        o.rot = r;
                        o.scale = sc;
                    }
                }
            }
            self.undo.pop();
        }
        self.drag = Drag::None;
        self.joy_hold = None;
        self.joy_origin = None;
        self.joy_vel = Vec3::ZERO;
        self.rmb_fly = None;
        self.field_press = None;
        if let Some(g) = &mut self.game {
            g.drop_touches();
        }
    }

    fn read_input(&mut self) {
        self.clip_r = None;
        // A gap of over half a second between frames means the app was away.
        let now = get_time();
        if self.last_frame_at > 0.0 && now - self.last_frame_at > 0.5 {
            self.reset_touch_state();
        }
        self.last_frame_at = now;
        // Drop leftover fingers once the system has forgotten them.
        if let Ok(mut s) = STALE_TOUCHES.lock() {
            if !s.is_empty() {
                let now_ids: Vec<u64> = touches().iter().map(|t| t.id).collect();
                s.retain(|id| now_ids.contains(id));
            }
        }
        self.safe = crate::device::safe_insets();
        let p = &mut self.ptr;
        let (mx, my) = mouse_position();
        p.last = p.pos;
        p.pos = vec2(mx, my);
        p.delta = p.pos - p.last;
        let tl = live_touches();
        if !tl.is_empty() {
            p.touch = true;
        }
        let fingers = tl.iter().filter(|t| !matches!(t.phase, TouchPhase::Ended | TouchPhase::Cancelled)).count();
        let btns = [MouseButton::Left, MouseButton::Middle, MouseButton::Right];
        let pressed_btn = btns.iter().copied().find(|b| is_mouse_button_pressed(*b));
        p.pressed = pressed_btn.is_some() && !p.down;
        let any_down = btns.iter().any(|b| is_mouse_button_down(*b));
        p.released = p.down && !any_down;
        if p.pressed {
            p.down = true;
            p.press_pos = p.pos;
            p.delta = Vec2::ZERO;
            p.moved = false;
            p.cancel = false;
            p.button = pressed_btn;
        }
        // Touch screens: no finger left on the glass means released, even if
        // the system missed telling us (a finger lifted while the app was away).
        if p.touch && p.down && !p.pressed && !p.released && fingers == 0 && tl.is_empty() {
            p.released = true;
        }
        if p.released {
            p.down = false;
        }
        // A touch "press" teleports the pointer; ignore that jump.
        if p.pressed {
            p.last = p.pos;
        }
        let thresh = if p.touch { 10.0 * self.lay.s.max(1.0) } else { 4.0 };
        if p.down && (p.pos - p.press_pos).length() > thresh {
            p.moved = true;
        }
        p.wheel = mouse_wheel().1;
        if p.wheel.abs() > 0.0 {
            p.wheel = p.wheel.signum() * p.wheel.abs().min(3.0).max(1.0);
        }
    }

    pub fn s(&self) -> f32 {
        self.lay.s
    }

    fn compute_layout(&self) -> Layout {
        let (full_w, full_h) = (screen_width(), screen_height());
        let [sl, st, sr, sb] = self.safe;
        // Everything is laid out inside the safe area, then shifted into place.
        let (w, h) = ((full_w - sl - sr).max(100.0), (full_h - st - sb).max(100.0));
        let landscape = full_w > full_h;
        let base = if self.mobile {
            match crate::device::density() {
                // Size by real points, not by pixel count: same size on every phone.
                Some(d) => {
                    let pt_min = full_w.min(full_h) / d;
                    let k = if pt_min >= 600.0 {
                        1.15 // tablet
                    } else if landscape {
                        0.8 // phone on its side: little height, keep it compact
                    } else {
                        1.0
                    };
                    d * k
                }
                None => (full_w.min(full_h) / 360.0 * if landscape { 0.85 } else { 1.0 }).clamp(1.0, 3.5),
            }
        } else {
            1.0
        };
        let s = base * self.ui_zoom;
        // A phone on its side: no status bar, timeline only in Animation.
        let compact = self.mobile && h / s < 520.0;
        let narrow = w < h * 0.95 || w < 560.0 * s;
        let g = 2.0;
        let top = Rect::new(0.0, 0.0, w, 30.0 * s);
        let mut l = Layout { s, narrow, top, ..Default::default() };
        let editor = self.anim_view != AnimView::Timeline;
        let tl_h = match self.ws {
            Workspace::Animation if compact => (h * 0.4).min(if editor { 170.0 } else { 80.0 } * s),
            Workspace::Animation => if editor { (h * 0.38).clamp(150.0 * s, 300.0 * s) } else { 150.0 * s },
            Workspace::Modeling => 0.0,
            _ if compact && !narrow => if editor { (h * 0.4).min(170.0 * s) } else { 0.0 },
            _ => if editor { (h * 0.28).clamp(80.0 * s, 220.0 * s) } else { 80.0 * s },
        };
        let tl_h = if self.mobile && !narrow {
            tl_h.min(h * 0.30)
        } else { tl_h };
        // The Animator needs room for its tracks.
        let anim = self.animator.is_some();
        let tl_h = if anim { (h * 0.36).clamp(170.0 * s, 330.0 * s).min(h * 0.5) } else { tl_h };
        let y0 = top.h + g;
        if self.mobile && !narrow {
            // Phone on its side (and tablets): Axion-style layout.
            l.phone = true;
            let rail_w = 64.0 * s;
            l.rail = Rect::new(w - rail_w, 0.0, rail_w, h);
            let card_w = w - rail_w - g;
            l.top = Rect::new(0.0, 0.0, card_w, 36.0 * s);
            let bar = 34.0 * s;
            let tl_h = if anim { (h * 0.46).clamp(150.0 * s, 230.0 * s).min(h * 0.55) } else if self.ws == Workspace::Animation || editor { (h * 0.42).clamp(bar, 190.0 * s) } else { bar };
            l.timeline = Rect::new(0.0, h - tl_h, card_w, tl_h);
            l.viewport = Rect::new(0.0, l.top.h, card_w, (h - tl_h - l.top.h).max(50.0));
            l.status = Rect::new(0.0, h, card_w, 0.0);
            let vp = l.viewport;
            let pw = (vp.w * 0.46).min(310.0 * s);
            let panel = Rect::new(vp.x + vp.w - pw - 6.0 * s, vp.y + 6.0 * s, pw, vp.h - 12.0 * s);
            l.outliner = panel;
            l.props = panel;
            l.bottom = Rect::new(0.0, h, 0.0, 0.0);
        } else if narrow {
            let bottom_h = if self.side_visible { (h * if self.mobile { 0.30 } else { 0.36 }).max(180.0 * s).min(h - 260.0 * s).max(120.0 * s) } else { 0.0 };
            let status_h = 0.0;
            let bottom = Rect::new(0.0, h - bottom_h - status_h, w, bottom_h);
            let tl_h = if anim { tl_h.min((h * 0.34).max(200.0 * s)) } else { tl_h.min(if editor { (h * 0.26).max(110.0 * s) } else { 110.0 * s }) };
            let tl_y = bottom.y - if bottom_h > 0.0 { g } else { 0.0 } - tl_h;
            l.timeline = Rect::new(0.0, tl_y, w, tl_h);
            let vp_bottom = if tl_h > 0.0 { tl_y - g } else { bottom.y - g };
            l.viewport = Rect::new(0.0, y0, w, (vp_bottom - y0).max(50.0));
            l.bottom = bottom;
            let tab_h = 30.0 * s;
            let content = Rect::new(bottom.x, bottom.y + tab_h, bottom.w, (bottom.h - tab_h).max(0.0));
            l.outliner = content;
            l.props = content;
            l.status = Rect::new(0.0, h, w, 0.0);
        } else {
            let status_h = if compact { 0.0 } else { 24.0 * s };
            l.status = Rect::new(0.0, h - status_h, w, status_h);
            let side_w = if !self.side_visible {
                0.0
            } else if compact {
                (w * 0.3).clamp(200.0 * s, 270.0 * s)
            } else {
                (w * 0.27).clamp(230.0 * s, 330.0 * s)
            };
            let main_w = w - side_w - if side_w > 0.0 { g } else { 0.0 };
            let bottom_y = l.status.y - g;
            let tl_y = bottom_y - tl_h;
            l.timeline = Rect::new(0.0, tl_y, main_w, tl_h);
            let vp_bottom = if tl_h > 0.0 { tl_y - g } else { bottom_y };
            l.viewport = Rect::new(0.0, y0, main_w, (vp_bottom - y0).max(50.0));
            if side_w > 0.0 {
                let x = main_w + g;
                let total = bottom_y - y0;
                let oh = if compact { (total * 0.32).max(90.0 * s) } else { (total * 0.3).max(120.0 * s) };
                l.outliner = Rect::new(x, y0, side_w, oh);
                l.props = Rect::new(x, y0 + oh + g, side_w, total - oh - g);
            }
        }
        if sl != 0.0 || st != 0.0 {
            let mv = |r: Rect| Rect::new(r.x + sl, r.y + st, r.w, r.h);
            l.top = mv(l.top);
            l.viewport = mv(l.viewport);
            l.timeline = mv(l.timeline);
            l.status = mv(l.status);
            l.outliner = mv(l.outliner);
            l.props = mv(l.props);
            l.bottom = mv(l.bottom);
            l.rail = mv(l.rail);
        }
        l
    }

    /// Which drawing layer may receive input at `p`. -1 = nothing (click closes menu).
    pub fn input_layer(&self, p: Vec2) -> i8 {
        if self.modal != Modal::None {
            return 2;
        }
        if self.menu.is_some() {
            return match self.menu_rect {
                Some(r) if hit(r, p) => 1,
                _ => -1,
            };
        }
        0
    }

    fn in_clip(&self, p: Vec2) -> bool {
        self.clip_r.map_or(true, |c| hit(c, p))
    }

    pub fn hover(&self, r: Rect) -> bool {
        self.in_clip(self.ptr.pos)
            && !self.ptr.touch && hit(r, self.ptr.pos) && self.input_layer(self.ptr.pos) == self.layer && matches!(self.drag, Drag::None | Drag::Pending { .. })
    }

    pub fn click(&self, r: Rect) -> bool {
        self.ptr.released
            && !self.ptr.cancel
            && !self.ptr.moved
            && hit(r, self.ptr.press_pos)
            && hit(r, self.ptr.pos)
            && self.in_clip(self.ptr.press_pos)
            && self.input_layer(self.ptr.press_pos) == self.layer
    }

    pub fn press_in(&self, r: Rect) -> bool {
        self.ptr.pressed && !self.ptr.cancel && hit(r, self.ptr.pos) && self.in_clip(self.ptr.pos) && self.input_layer(self.ptr.pos) == self.layer
    }

    pub fn overlay(&mut self, r: Rect) {
        self.next_overlay_rects.push(r);
    }

    pub fn toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), get_time()));
    }

    // ------------------------------------------------------------------ undo

    pub fn close_modal(&mut self) {
        if self.modal == Modal::Render {
            // Keep the finished image around (for MCP), but stop unfinished work.
            if let Some(j) = &self.pt_job {
                if !j.is_done() && j.autosave.is_none() {
                    j.cancel();
                    self.pt_job = None;
                }
            }
        }
        self.modal = Modal::None;
    }

    pub fn push_undo(&mut self) {
        self.undo.push(self.scene.clone());
        let cap = if self.scene.objects.iter().any(|o| o.texture.is_some()) { 24 } else { 64 };
        while self.undo.len() > cap {
            self.undo.remove(0);
        }
        // Phones close apps that use too much memory: keep undo within a budget
        // (each step is a full copy of the scene), dropping the oldest steps.
        let budget: usize = if self.mobile { 96 << 20 } else { 512 << 20 };
        let mut total: usize = self.undo.iter().map(|s| s.approx_bytes()).sum();
        while total > budget && self.undo.len() > 2 {
            total -= self.undo[0].approx_bytes();
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    // ------------------------------------------------------------------ actions

    pub fn act(&mut self, a: Action) {
        self.menu = None;
        if matches!(a, Action::New | Action::Demo) {
            self.phys_stop();
        }
        if self.in_brush_mode() {
            match a {
                Action::Add(_) | Action::AddHumanRig | Action::New | Action::Demo | Action::Open | Action::Hide | Action::ConvertToMesh | Action::Delete | Action::Duplicate => {
                    self.sculpt_obj = None;
                    self.paint_obj = None;
                    self.stroke = None;
                }
                Action::SelAll | Action::SelNone | Action::SelInvert => return,
                _ => {}
            }
        }
        // Armature Edit / Pose Mode: selection and delete act on bones.
        if self.in_rig() {
            let pose = self.in_pose();
            match a {
                Action::SelAll | Action::SelNone | Action::SelInvert => return self.rig_select_all(a),
                Action::Delete if !pose => return self.rig_delete(),
                Action::Delete | Action::Duplicate => return self.toast(if pose { "Bones can't be deleted in Pose Mode" } else { "Use Extrude (E) to add bones" }),
                Action::ClearLoc if pose => return self.rig_clear_pose(0),
                Action::ClearRot if pose => return self.rig_clear_pose(1),
                Action::ClearScale if pose => return self.rig_clear_pose(2),
                Action::Edit(EditOp::Extrude) if !pose => return self.rig_extrude(),
                Action::Add(_) | Action::AddHumanRig | Action::New | Action::Demo | Action::Open | Action::Hide | Action::ConvertToMesh | Action::ParentArmature => self.rig = None,
                _ => {}
            }
        }
        // Object-level actions leave Edit Mode first; selection/delete act on vertices inside it.
        if self.in_edit() {
            match a {
                Action::SelAll | Action::SelNone | Action::SelInvert => return self.edit_select(a),
                Action::Delete => return self.edit_op(EditOp::Delete),
                Action::Duplicate => return self.edit_op(EditOp::Duplicate),
                Action::Boolean(_) | Action::JoinObjects | Action::SetOrigin(_) | Action::ApplyXform(_) => self.edit = None,
                Action::Add(_) | Action::AddHumanRig | Action::New | Action::Demo | Action::Open | Action::Hide | Action::ConvertToMesh | Action::ParentArmature => self.edit = None,
                _ => {}
            }
        }
        match a {
            Action::ToggleEdit => {
                // Armatures, like Blender: Tab goes Pose → Edit → back to Pose.
                let m = match self.mode() {
                    Mode::Object | Mode::Pose => Mode::Edit,
                    Mode::Edit if self.rig.as_ref().map_or(false, |r| r.from_pose) => Mode::Pose,
                    _ => Mode::Object,
                };
                self.act(Action::SetMode(m));
            }
            Action::SetMode(m) => {
                if let Err(e) = self.set_mode(m) {
                    self.toast(e);
                } else if m == Mode::Object {
                    self.toast("Object Mode");
                }
            }
            Action::Sculpt(b) => {
                self.brushes.sculpt = b;
                if self.mode() != Mode::Sculpt {
                    self.act(Action::SetMode(Mode::Sculpt));
                }
            }
            Action::Paint(b) => {
                self.brushes.paint = b;
                if self.mode() != Mode::Paint {
                    self.act(Action::SetMode(Mode::Paint));
                }
            }
            Action::SculptDetail => match self.sculpt_add_detail() {
                Ok(n) => self.toast(format!("Detail added - {n} vertices")),
                Err(e) => self.toast(e),
            },
            Action::ToggleInvert => self.brushes.invert = !self.brushes.invert,
            Action::ToggleSymmetry => {
                self.brushes.symmetry_x = !self.brushes.symmetry_x;
                self.toast(if self.brushes.symmetry_x { "X symmetry on" } else { "X symmetry off" });
            }
            Action::NewTexture => {
                if let Some(i) = self.paint_obj.or(self.scene.active) {
                    self.push_undo();
                    match self.ensure_texture(i, true) {
                        Ok(_) => self.toast("New texture"),
                        Err(e) => self.toast(e),
                    }
                }
            }
            Action::SaveTexture => {
                let r = self.paint_obj.or(self.scene.active).ok_or_else(|| "No object".to_string()).and_then(|i| self.save_texture_png(i));
                match r {
                    Ok(p) => self.toast(format!("Saved {}", crate::files::nice_path(&p))),
                    Err(e) => self.toast(e),
                }
            }
            Action::Anim(v) => {
                self.anim_view = v;
                if v != AnimView::Timeline && self.lay.timeline.h < 1.0 {
                    self.ws = Workspace::Animation;
                }
            }
            Action::KeyInterp(ip) => {
                let n = self.set_selected_interp(ip);
                if n == 0 {
                    self.toast("Select keyframes in the Dope Sheet or Graph Editor first");
                } else {
                    self.toast(format!("{} interpolation on {n} key(s)", ip.label()));
                }
            }
            Action::DeleteKeys => {
                let n = self.delete_selected_keys();
                self.toast(if n == 0 { "No keyframes selected".to_string() } else { format!("Deleted {n} keyframe(s)") });
            }
            Action::SelectAllKeys => self.select_all_keys(),
            Action::Theme(i) => {
                crate::gfx::set_theme(i as usize);
                self.save_prefs();
                self.toast(format!("Theme: {}", crate::gfx::THEMES[i as usize].name));
            }
            Action::SelMode(m) => {
                if let Some(e) = &mut self.edit {
                    e.mode = m;
                }
            }
            Action::Edit(op) => self.edit_op(op),
            Action::ShadeSmooth(v) => {
                self.push_undo();
                let ids: Vec<usize> = match &self.edit {
                    Some(e) => vec![e.obj],
                    None => (0..self.scene.objects.len()).filter(|&i| self.scene.objects[i].selected).collect(),
                };
                for i in ids {
                    let o = &mut self.scene.objects[i];
                    o.smooth = v;
                    o.touch();
                }
                self.toast(if v { "Shade Smooth" } else { "Shade Flat" });
            }
            Action::Rename => self.begin_rename(),
            Action::Save => self.save_current(),
            Action::SaveAs => self.begin_save_as(),
            Action::Open => self.open_browser(),
            Action::ExportObj => self.export_obj_ui(),
            Action::ExportRoblox => {
                let n = self.current_file.clone().unwrap_or_else(|| "Zalinius".into());
                self.begin_text(crate::files::TextPurpose::ExportRoblox, n);
            }
            Action::ConvertToMesh => {
                let ids: Vec<usize> = (0..self.scene.objects.len()).filter(|&i| self.scene.objects[i].selected && self.scene.objects[i].mesh.is_some()).collect();
                if ids.is_empty() {
                    return self.toast("Select a mesh object");
                }
                self.push_undo();
                for i in ids {
                    let o = &mut self.scene.objects[i];
                    let m = crate::mesh::apply_modifiers(o.mesh.as_ref().unwrap(), &o.modifiers);
                    o.mesh = Some(m);
                    o.modifiers.clear();
                    o.kind = Kind::Mesh;
                    o.touch();
                }
                self.toast("Modifiers applied");
            }
            Action::AddModifier(k) => {
                let Some(i) = self.scene.active.filter(|&i| self.scene.objects.get(i).map_or(false, |o| o.mesh.is_some())) else {
                    return self.toast("Select a mesh object");
                };
                if let Some(m) = crate::mesh::Modifier::default_of(crate::mesh::Modifier::KINDS[k as usize]) {
                    self.push_undo();
                    let o = &mut self.scene.objects[i];
                    o.modifiers.push(crate::mesh::ModSlot { modifier: m, enabled: true });
                    if k == 0 {
                        o.smooth = true;
                    }
                    o.touch();
                    self.prop_tab = PropTab::Modifiers;
                }
            }
            Action::Prefs => self.modal = Modal::Prefs,
            Action::OpenMenu(id) => {
                let anchor = vec2(self.lay.viewport.x + 8.0 * self.s(), self.lay.viewport.y + 8.0 * self.s());
                self.open_menu(id, anchor);
            }
            Action::Tools => {
                while get_char_pressed().is_some() {}
                self.tool_query.clear();
                self.modal_scroll = 0.0;
                self.modal = Modal::Tools;
            }
            Action::ImportImage => {
                self.modal_scroll = 0.0;
                self.modal = Modal::ImportImage;
            }
            Action::ImportAs(k) => {
                self.import_role = [crate::image_import::Role::Plane, crate::image_import::Role::Reference, crate::image_import::Role::Texture, crate::image_import::Role::Extrude, crate::image_import::Role::Heightmap][k as usize % 5];
                self.modal_scroll = 0.0;
                self.modal = Modal::ImportImage;
            }
            Action::MeshGen => {
                self.modal_scroll = 0.0;
                self.modal = Modal::MeshGen;
            }
            Action::ImportModel => {
                self.modal_scroll = 0.0;
                self.modal = Modal::ImportModel;
            }
            Action::UiCreator => self.open_ui_creator(),
            Action::RobloxCheck => {
                self.modal_scroll = 0.0;
                self.modal = Modal::RobloxCheck;
            }
            Action::ExportGlb => {
                let n = self.current_file.clone().unwrap_or_else(|| "Zalinius".into());
                match self.export_glb_named(&n, false) {
                    Ok(p) => self.toast(format!("Saved to {} - opens in Blender, Roblox Studio (Import 3D) and game engines", crate::files::nice_path(&p))),
                    Err(e) => self.toast(format!("Export failed: {e}")),
                }
            }
            Action::SnapStuds => {
                let sel: Vec<usize> = (0..self.scene.objects.len()).filter(|&i| self.scene.objects[i].selected).collect();
                if sel.is_empty() {
                    self.toast("Select objects to snap to the stud grid");
                } else {
                    self.push_undo();
                    for i in sel {
                        let o = &mut self.scene.objects[i];
                        let r = |v: f32, step: f32| (v / step).round() * step;
                        o.scale = vec3(r(o.scale.x, 0.5).max(0.1), r(o.scale.y, 0.5).max(0.1), r(o.scale.z, 0.5).max(0.1));
                        o.pos = vec3(r(o.pos.x, 0.5), r(o.pos.y, 0.5), r(o.pos.z, 0.5));
                        o.rot = vec3(r(o.rot.x, 15.0), r(o.rot.y, 15.0), r(o.rot.z, 15.0));
                        o.touch();
                    }
                    self.scene.update_parents();
                    self.toast("Snapped to whole studs (sizes 1 stud, turns 15 degrees)");
                }
            }
            Action::AddRobloxPart(k) => {
                self.push_undo();
                let (name, kind, scale, color) = match k {
                    0 => ("Wedge", Kind::Mesh, vec3(1.0, 2.0, 0.5), Color::from_rgba(163, 162, 165, 255)),
                    1 => ("CornerWedge", Kind::Mesh, vec3(1.0, 1.0, 1.0), Color::from_rgba(163, 162, 165, 255)),
                    2 => ("SpawnLocation", Kind::Cube, vec3(3.0, 3.0, 0.5), Color::from_rgba(99, 95, 98, 255)),
                    3 => ("Seat", Kind::Cube, vec3(1.0, 1.0, 0.5), Color::from_rgba(105, 64, 40, 255)),
                    _ => ("Truss", Kind::Cube, vec3(1.0, 1.0, 5.0), Color::from_rgba(163, 162, 165, 255)),
                };
                let mut o = Object::new(self.scene.unique_name(name), kind);
                o.mesh = if kind == Kind::Mesh { Some(crate::model_import::wedge_nw(k == 1)) } else { kind.primitive() };
                o.scale = scale;
                o.color = color;
                let at = self.cursor_or_origin();
                o.pos = vec3(at.x + scale.x, at.y, scale.z);
                o.touch();
                self.scene.deselect_all();
                o.selected = true;
                self.scene.objects.push(o);
                self.scene.active = Some(self.scene.objects.len() - 1);
                self.toast(format!("Added {name} - it exports to Roblox as a real {name}"));
            }
            Action::Generate(_) => {
                self.modal = Modal::MeshGen;
            }
            Action::Boolean(k) => {
                let op = [crate::csg::BoolOp::Union, crate::csg::BoolOp::Difference, crate::csg::BoolOp::Intersect][k.min(2) as usize];
                let r = self.boolean_op(op);
                self.obj_tool_result(r);
            }
            Action::JoinObjects => {
                let r = self.join_objects();
                self.obj_tool_result(r);
            }
            Action::SetOrigin(k) => {
                use crate::obj_tools::OriginTo::*;
                let r = self.set_origin([Geometry, Cursor, GeometryToOrigin, Bottom][k.min(3) as usize]);
                self.obj_tool_result(r);
            }
            Action::ApplyXform(k) => {
                let (l, r_, sc) = match k {
                    1 => (true, false, false),
                    2 => (false, true, false),
                    3 => (false, false, true),
                    4 => (false, true, true),
                    _ => (true, true, true),
                };
                let r = self.apply_xform(l, r_, sc);
                self.obj_tool_result(r);
            }
            Action::Snap(k) => {
                use crate::obj_tools::SnapTo::*;
                let r = self.snap([CursorToSelected, SelectionToCursor, CursorToOrigin, SelectionToGrid][k.min(3) as usize]);
                self.obj_tool_result(r);
            }
            Action::RobloxMesh => self.roblox_mesh_ui(false),
            Action::JoinMeshes => self.roblox_mesh_ui(true),
            Action::CopyCrashReport => {
                let r = crate::crash::report();
                crate::clip::copy(&r);
                self.toast("Crash report copied - paste it in a message to the developer");
            }
            Action::Ai => {
                self.pref_tab = PrefTab::Hosted;
                self.modal_scroll = 0.0;
                self.modal = Modal::Prefs;
            }
            Action::New => {
                if self.game.is_some() {
                    self.game_stop(true);
                }
                self.game_settings = crate::game::GameSettings::default();
                self.push_undo();
                self.scene = Scene::default_scene();
                self.view = OrbitView::default_view();
                self.frame = 1;
                self.frame_f = 1.0;
                self.toast("New file");
            }
            Action::Demo => {
                if self.game.is_some() {
                    self.game_stop(true);
                }
                self.push_undo();
                self.load_demo();
                self.toast("Demo scene loaded - press Play");
            }
            Action::Quit => self.quit = true,
            Action::Undo => {
                if let Some(s) = self.undo.pop() {
                    let keep = self.brush_keep();
                    self.redo.push(std::mem::replace(&mut self.scene, s));
                    self.validate_modes();
                    self.brush_reattach(keep);
                    self.toast("Undo");
                } else {
                    self.toast("Nothing to undo");
                }
            }
            Action::Redo => {
                if let Some(s) = self.redo.pop() {
                    let keep = self.brush_keep();
                    self.undo.push(std::mem::replace(&mut self.scene, s));
                    self.validate_modes();
                    self.brush_reattach(keep);
                    self.toast("Redo");
                } else {
                    self.toast("Nothing to redo");
                }
            }
            Action::ParentToActive => {
                let Some(a) = self.scene.active else { return self.toast("Select the children, then the parent last") };
                let kids: Vec<usize> = (0..self.scene.objects.len()).filter(|&i| i != a && self.scene.objects[i].selected).collect();
                if kids.is_empty() {
                    return self.toast("Select the children, then the parent last");
                }
                self.push_undo();
                self.scene.update_parents();
                let mut n = 0;
                for k in kids {
                    if self.scene.set_parent(k, Some(a)).is_ok() {
                        n += 1;
                    }
                }
                let pn = self.scene.objects[a].name.clone();
                self.toast(format!("Parented {n} object(s) to {pn}"));
            }
            Action::Duplicate => {
                let sel: Vec<usize> = (0..self.scene.objects.len()).filter(|&i| self.scene.objects[i].selected).collect();
                if sel.is_empty() {
                    self.toast("Nothing selected");
                    return;
                }
                self.push_undo();
                self.scene.deselect_all();
                for i in sel {
                    let mut o = self.scene.objects[i].clone();
                    let base = o.name.split('.').next().unwrap_or("Object").to_string();
                    o.name = self.scene.unique_name(&base);
                    o.uid = crate::scene::next_id();
                    o.pos += vec3(1.0, 1.0, 0.0);
                    o.selected = true;
                    for k in &mut o.keys {
                        k.pos += vec3(1.0, 1.0, 0.0);
                    }
                    self.scene.objects.push(o);
                    self.scene.active = Some(self.scene.objects.len() - 1);
                }
                self.toast("Duplicated");
            }
            Action::Delete => {
                let n = self.scene.selected_count();
                if n == 0 {
                    self.toast("Nothing selected");
                    return;
                }
                self.push_undo();
                let active_name = self.scene.active_obj().map(|o| o.name.clone());
                self.scene.objects.retain(|o| !o.selected);
                self.scene.active = active_name.and_then(|n| self.scene.objects.iter().position(|o| o.name == n));
                self.toast(format!("Deleted {} object(s)", n));
            }
            Action::InsertKey => {
                let f = self.frame;
                let mut n = 0;
                if self.scene.selected_count() == 0 {
                    self.toast("Select an object to keyframe");
                    return;
                }
                self.push_undo();
                for o in self.scene.objects.iter_mut().filter(|o| o.selected) {
                    o.insert_key(f);
                    n += 1;
                }
                self.toast(format!("Inserted keyframe on {} object(s) at frame {}", n, f));
            }
            Action::ClearKeys => {
                self.push_undo();
                for o in self.scene.objects.iter_mut().filter(|o| o.selected) {
                    o.keys.clear();
                }
                self.toast("Keyframes cleared");
            }
            Action::Render => {
                if self.scene.objects.iter().any(|o| o.kind == Kind::Camera) {
                    if self.engine_pt {
                        if let Err(e) = self.start_path_render() {
                            return self.toast(e);
                        }
                    } else {
                        self.pt_job = None;
                    }
                    self.modal = Modal::Render;
                } else {
                    self.toast("No camera in scene - add one (Add > Camera)");
                }
            }
            Action::Ws(w) => {
                self.ws = w;
                match w {
                    Workspace::Shading => {
                        self.shading = Shading::Material;
                        self.prop_tab = PropTab::Data;
                    }
                    Workspace::Modeling => self.shading = Shading::Solid,
                    Workspace::Animation => {
                        self.prop_tab = PropTab::Object;
                        if self.anim_view == AnimView::Timeline {
                            self.anim_view = AnimView::DopeSheet;
                        }
                        // A character in the scene: animate it in the Animator.
                        if self.animator.is_none() && !self.rig_names().is_empty() {
                            self.open_animator();
                        }
                    }
                    Workspace::Layout => {}
                }
                if w != Workspace::Animation && self.animator.is_some() {
                    self.close_animator();
                }
            }
            Action::ToggleSide => self.side_visible = !self.side_visible,
            Action::UiBigger => {
                self.ui_zoom = (self.ui_zoom + 0.1).min(2.0);
                self.save_prefs();
            }
            Action::UiSmaller => {
                self.ui_zoom = (self.ui_zoom - 0.1).max(0.6);
                self.save_prefs();
            }
            Action::Splash => self.modal = Modal::Splash,
            Action::Shortcuts => self.modal = Modal::Shortcuts,
            Action::Joystick => {
                self.joystick_on = !self.joystick_on;
                self.toast(if self.joystick_on { "Joystick on: drag it to move around" } else { "Joystick off" });
            }
            Action::Animator => {
                if self.animator.is_some() {
                    self.close_animator();
                } else {
                    self.open_animator();
                }
            }
            Action::AnimPreset(k) => self.anim_preset(k as usize),
            Action::AnimEase(ip) => self.anim_set_ease(ip),
            Action::AnimVideoPick => match crate::videoref::pick() {
                Ok(j) => {
                    self.video_job = Some(j);
                }
                Err(e) => self.toast(e),
            },
            Action::AnimVideoLink => match crate::clip::paste().map(|t| t.trim().to_string()).filter(|t| t.starts_with("http")) {
                Some(link) => self.start_video(Some(link)),
                None => self.begin_text(crate::files::TextPurpose::VideoLink, String::new()),
            },
            Action::AnimVideoFile(k) => {
                let f = self.animator.as_ref().and_then(|a| a.video_files.get(k as usize).cloned());
                self.start_video(f);
            }
            Action::AnimVideoView(k) => {
                if let Some(a) = &mut self.animator {
                    a.video_view = [crate::animator::VideoView::Over, crate::animator::VideoView::Behind, crate::animator::VideoView::Corner][k as usize % 3];
                }
            }
            Action::AnimVideoAlpha(k) => {
                if let Some(a) = &mut self.animator {
                    a.video_alpha = [0.3, 0.5, 0.75, 1.0][k as usize % 4];
                }
            }
            Action::AnimVideoStartHere => {
                let f = self.frame;
                if let Some(v) = self.animator.as_mut().and_then(|a| a.video.as_mut()) {
                    v.offset = f;
                }
            }
            Action::AnimVideoRemove => {
                if let Some(a) = &mut self.animator {
                    a.video = None;
                }
            }
            Action::AiOutput => {
                self.ai_feed.open = !self.ai_feed.open;
                self.ai_feed.scroll = 0.0;
            }
            Action::FrameAll => self.frame_objects(false),
            Action::FrameSel => self.frame_objects(true),
            Action::ViewAxis(a) => self.view_axis(a),
            Action::ViewCamera => {
                if self.scene.objects.iter().any(|o| o.kind == Kind::Camera) {
                    self.view.cam_view = !self.view.cam_view;
                } else {
                    self.toast("No camera in scene");
                }
            }
            Action::AlignCamera => self.align_camera_to_view(),
            Action::TogglePersp => {
                self.exit_cam_view();
                self.view.ortho = !self.view.ortho;
                self.view.auto_ortho = false;
            }
            Action::Play => self.playing = !self.playing,
            Action::SelAll => {
                for o in &mut self.scene.objects {
                    o.selected = o.visible && !o.locked;
                }
            }
            Action::SelNone => self.scene.deselect_all(),
            Action::SelInvert => {
                for o in &mut self.scene.objects {
                    o.selected = !o.selected && o.visible && !o.locked;
                }
            }
            Action::AddHumanRig => {
                self.push_undo();
                let name = self.scene.unique_name("Armature");
                let mut o = Object::new(name, Kind::Armature);
                o.armature = Some(crate::rig::Armature::human());
                self.scene.deselect_all();
                o.selected = true;
                self.scene.objects.push(o);
                self.scene.active = Some(self.scene.objects.len() - 1);
                self.toast("Added Human rig - Ctrl Tab for Pose Mode");
            }
            Action::AddRobloxRig(r15) => {
                let at = self.cursor_or_origin();
                match self.mcp_r6(&serde_json::json!({"operation": "create", "type": if r15 { "r15" } else { "r6" }, "location": [at.x, at.y, 0.0]}), true) {
                    Ok(v) => {
                        let name = v["rig"].as_str().unwrap_or("").to_string();
                        self.scene.deselect_all();
                        if let Some(i) = self.scene.find(&name) {
                            self.scene.objects[i].selected = true;
                            self.scene.active = Some(i);
                        }
                        let _ = r15;
                        self.toast("Added an R6 character - tap Animate to pose and animate it");
                    }
                    Err(e) => self.toast(e),
                }
            }
            Action::BoneExtrude => self.rig_extrude(),
            Action::BoneAdd => self.rig_add_bone(),
            Action::ParentArmature => self.ui_parent(),
            Action::ClearParent => self.clear_parent(),
            Action::ClearPose => self.rig_clear_pose(3),
            Action::AddPart(part) => {
                self.push_undo();
                let name = self.scene.unique_name(part.label());
                // Drop it above the middle of the view, nudged so parts stack up.
                let n = self.scene.objects.iter().filter(|o| o.physics.is_some()).count() as f32;
                let t = self.view.target;
                let at = vec3(t.x + (n * 1.7).sin() * 0.25, t.y + (n * 2.3).cos() * 0.25, 3.0 + (n % 4.0) * 0.6);
                let o = part.make(name, at);
                self.scene.deselect_all();
                let mut o = o;
                o.selected = true;
                self.scene.objects.push(o);
                self.scene.active = Some(self.scene.objects.len() - 1);
                self.prop_tab = PropTab::Physics;
                self.toast(format!("Added {} - press F5 (or the green Play button) to playtest", part.label()));
            }
            Action::PhysPlay => self.phys_toggle(),
            Action::GamePlay => self.game_toggle(),
            Action::Team => self.modal = Modal::Team,
            Action::NewGame => {
                self.push_undo();
                self.load_game_template();
                self.toast("Obby game template - press Play (F5)");
            }
            Action::AddBuild(what, params) => {
                let mut c: serde_json::Value = serde_json::from_str(params).unwrap_or_else(|_| serde_json::json!({}));
                c["what"] = serde_json::json!(what);
                match self.mcp_build(&c, true) {
                    Ok(r) => {
                        let g = r["group"].as_str().unwrap_or("Build").to_string();
                        self.toast(format!("Added {g} ({} parts)", r["parts"]));
                    }
                    Err(e) => self.toast(e),
                }
            }
            Action::AddGamePart(part) => {
                self.push_undo();
                let name = self.scene.unique_name(part.label());
                let t = self.view.target;
                let n = self.scene.objects.iter().filter(|o| !o.behaviors.is_empty()).count() as f32;
                let at = vec3(t.x + (n * 1.3).sin() * 1.5, t.y + (n * 1.9).cos() * 1.5, 0.6);
                let mut o = part.make(name, at);
                self.scene.deselect_all();
                o.selected = true;
                self.scene.objects.push(o);
                self.scene.active = Some(self.scene.objects.len() - 1);
                self.prop_tab = PropTab::Game;
                self.toast(format!("Added {} - press Play (F5) to try it", part.label()));
            }
            Action::PhysEnable => {
                let sel: Vec<usize> = (0..self.scene.objects.len()).filter(|&i| self.scene.objects[i].selected && self.scene.objects[i].kind.is_mesh()).collect();
                if sel.is_empty() {
                    return self.toast("Select a mesh object first");
                }
                self.push_undo();
                for &i in &sel {
                    if self.scene.objects[i].physics.is_none() {
                        self.scene.objects[i].physics = Some(Default::default());
                    }
                }
                self.prop_tab = PropTab::Physics;
                self.toast(format!("Physics on for {} object(s) - unanchored, F5 to playtest", sel.len()));
            }
            Action::PhysRemove => {
                self.push_undo();
                for o in self.scene.objects.iter_mut().filter(|o| o.selected) {
                    o.physics = None;
                    o.sim = None;
                }
            }
            Action::Add(k) => {
                self.push_undo();
                let name = self.scene.unique_name(k.label());
                let mut o = Object::new(name, k);
                if k == Kind::Light {
                    o.color = Color::from_rgba(255, 244, 214, 255);
                    o.pos = vec3(0.0, 0.0, 3.0);
                }
                if k == Kind::Camera {
                    o.pos = vec3(0.0, -8.0, 2.0);
                    o.rot = vec3(80.0, 0.0, 0.0);
                }
                self.scene.deselect_all();
                o.selected = true;
                self.scene.objects.push(o);
                self.scene.active = Some(self.scene.objects.len() - 1);
                self.toast(format!("Added {}", k.label()));
            }
            Action::Hide => {
                for o in self.scene.objects.iter_mut().filter(|o| o.selected) {
                    o.visible = false;
                    o.selected = false;
                }
            }
            Action::UnhideAll => {
                for o in &mut self.scene.objects {
                    if !o.visible {
                        o.visible = true;
                        o.selected = true;
                    }
                }
            }
            Action::ClearLoc | Action::ClearRot | Action::ClearScale => {
                self.push_undo();
                for o in self.scene.objects.iter_mut().filter(|o| o.selected) {
                    match a {
                        Action::ClearLoc => o.pos = Vec3::ZERO,
                        Action::ClearRot => o.rot = Vec3::ZERO,
                        _ => o.scale = Vec3::ONE,
                    }
                }
                self.autokey_selected();
            }
            Action::Shade(s) => self.shading = s,
            Action::Tool(t) => self.tool = t,
            Action::ToggleSnap => {
                self.snap = !self.snap;
                self.toast(if self.snap { "Snapping on" } else { "Snapping off" });
            }
            Action::ToggleAutokey => {
                self.autokey = !self.autokey;
                self.toast(if self.autokey { "Auto keying on" } else { "Auto keying off" });
            }
        }
    }

    pub fn autokey_selected(&mut self) {
        if self.autokey {
            let f = self.frame;
            for o in self.scene.objects.iter_mut().filter(|o| o.selected) {
                o.insert_key(f);
            }
        }
    }

    fn load_demo(&mut self) {
        let mut sc = Scene::camera_and_light();
        if let Some(cam) = sc.objects.iter_mut().find(|o| o.kind == Kind::Camera) {
            cam.pos = vec3(11.5, -10.8, 7.6);
        }
        let add = |sc: &mut Scene, k: Kind, pos: Vec3, scale: Vec3, col: u32| -> usize {
            let mut o = Object::new(sc.unique_name(k.label()), k);
            o.pos = pos;
            o.scale = scale;
            o.color = hex(col);
            sc.objects.push(o);
            sc.objects.len() - 1
        };
        let floor = add(&mut sc, Kind::Plane, vec3(0.0, 0.0, 0.0), vec3(6.0, 6.0, 1.0), 0x6b6f78);
        sc.objects[floor].roughness = 0.9;
        let cube = add(&mut sc, Kind::Cube, vec3(-2.5, 0.0, 1.0), Vec3::ONE, 0xe8743b);
        let sph = add(&mut sc, Kind::UvSphere, vec3(0.0, 0.0, 1.0), Vec3::ONE, 0x3d8bfd);
        sc.objects[sph].roughness = 0.2;
        let tor = add(&mut sc, Kind::Torus, vec3(2.5, 0.0, 1.2), Vec3::splat(1.1), 0x8bdc00);
        sc.objects[tor].metallic = 0.6;
        let _ = add(&mut sc, Kind::Cone, vec3(0.0, 3.0, 0.75), Vec3::splat(0.75), 0xe6c230);
        // Animation: cube spins, sphere bounces, torus tumbles.
        let o = &mut sc.objects[cube];
        o.insert_key(1);
        o.rot.z = 360.0;
        o.insert_key(120);
        o.rot.z = 0.0;
        let o = &mut sc.objects[sph];
        for (f, z) in [(1, 1.0), (30, 3.0), (60, 1.0), (90, 3.0), (120, 1.0)] {
            o.pos.z = z;
            o.insert_key(f);
        }
        o.pos.z = 1.0;
        let o = &mut sc.objects[tor];
        o.insert_key(1);
        o.rot = vec3(180.0, 90.0, 0.0);
        o.insert_key(120);
        o.rot = Vec3::ZERO;
        sc.deselect_all();
        sc.objects[sph].selected = true;
        sc.active = Some(sph);
        self.scene = sc;
        self.frame = 1;
        self.frame_f = 1.0;
        self.frame_start = 1;
        self.frame_end = 120;
        self.evaluate_all();
    }

    // ------------------------------------------------------------------ view helpers

    pub fn exit_cam_view(&mut self) {
        if self.view.cam_view {
            if let Some(c) = self.scene.objects.iter().find(|o| o.kind == Kind::Camera) {
                let fwd = c.rotation() * vec3(0.0, 0.0, -1.0);
                let dist = c.pos.length().max(2.0);
                self.view.target = c.pos + fwd * dist;
                self.view.dist = dist;
                let d = -fwd;
                self.view.yaw = d.y.atan2(d.x).to_degrees();
                self.view.pitch = d.z.clamp(-1.0, 1.0).asin().to_degrees().clamp(-89.9, 89.9);
            }
            self.view.cam_view = false;
            self.view.ortho = false;
        }
    }

    fn end_axis_view(&mut self) {
        self.exit_cam_view();
        if self.view.auto_ortho {
            self.view.ortho = false;
            self.view.auto_ortho = false;
        }
        self.view.axis_name = None;
    }

    pub fn view_axis(&mut self, a: Vec3) {
        self.view.cam_view = false;
        self.view.yaw = if a.x.abs() + a.y.abs() < 1e-3 { -90.0 } else { a.y.atan2(a.x).to_degrees() };
        self.view.pitch = (a.z.clamp(-1.0, 1.0).asin().to_degrees()).clamp(-89.9, 89.9);
        if !self.view.ortho {
            self.view.ortho = true;
            self.view.auto_ortho = true;
        }
        self.view.axis_name = Some(if a.x > 0.5 {
            "Right"
        } else if a.x < -0.5 {
            "Left"
        } else if a.y > 0.5 {
            "Back"
        } else if a.y < -0.5 {
            "Front"
        } else if a.z > 0.5 {
            "Top"
        } else {
            "Bottom"
        });
    }

    fn frame_objects(&mut self, selected_only: bool) {
        let mut lo = Vec3::splat(f32::MAX);
        let mut hi = Vec3::splat(f32::MIN);
        let mut any = false;
        for o in &self.scene.objects {
            if !o.visible || (selected_only && !o.selected) {
                continue;
            }
            let m = o.matrix();
            if let Some(em) = self.eval(o).filter(|e| !e.pos.is_empty()) {
                for p in &em.pos {
                    let w = m.transform_point3(*p);
                    lo = lo.min(w);
                    hi = hi.max(w);
                }
                any = true;
                continue;
            }
            let r = 0.5;
            for x in [-r, r] {
                for y in [-r, r] {
                    for z in [-r, r] {
                        let p = m.transform_point3(vec3(x, y, z));
                        lo = lo.min(p);
                        hi = hi.max(p);
                    }
                }
            }
            any = true;
        }
        if !any {
            self.toast("Nothing to frame");
            return;
        }
        self.exit_cam_view();
        self.view.target = (lo + hi) * 0.5;
        let radius = ((hi - lo).length() * 0.5).max(0.5);
        self.view.dist = radius / (FOVY * 0.5).tan() * 1.15;
    }

    fn align_camera_to_view(&mut self) {
        let Some(ci) = self.scene.objects.iter().position(|o| o.kind == Kind::Camera) else {
            self.toast("No camera in scene");
            return;
        };
        if self.view.cam_view {
            return;
        }
        self.push_undo();
        let eye = self.view.eye();
        let fwd = (self.view.target - eye).normalize();
        let right = fwd.cross(Vec3::Z).normalize();
        let up = right.cross(fwd);
        let m = Mat3::from_cols(right, up, -fwd);
        let (z, y, x) = Quat::from_mat3(&m).to_euler(EulerRot::ZYX);
        let c = &mut self.scene.objects[ci];
        c.pos = eye;
        c.rot = vec3(x, y, z) * (180.0 / std::f32::consts::PI);
        self.toast("Camera aligned to view");
    }

    pub fn scene_camera(&self) -> Option<&Object> {
        self.scene
            .active_obj()
            .filter(|o| o.kind == Kind::Camera)
            .or_else(|| self.scene.objects.iter().find(|o| o.kind == Kind::Camera))
    }

    /// The camera frame rectangle (letterboxed) inside `vp` for the scene camera.
    pub fn camera_frame(&self, vp: Rect, margin: f32) -> Rect {
        let a = self.res.0 / self.res.1;
        let mut fw = vp.w * margin;
        let mut fh = fw / a;
        if fh > vp.h * margin {
            fh = vp.h * margin;
            fw = fh * a;
        }
        Rect::new(vp.x + (vp.w - fw) / 2.0, vp.y + (vp.h - fh) / 2.0, fw, fh)
    }

    /// View through the scene camera; `frame` is where the camera frame lands inside `vp`.
    pub fn camera_render_view(&self, vp: Rect, frame: Rect) -> Option<RenderView> {
        let c = self.scene_camera()?;
        let q = c.rotation();
        let fwd = q * vec3(0.0, 0.0, -1.0);
        let up = q * Vec3::Y;
        let lens = c.lens.max(1.0);
        let a = self.res.0 / self.res.1;
        let tan_half_w = 18.0 / lens;
        let tan_half_h = if a >= 1.0 { tan_half_w / a } else { tan_half_w };
        let fovy = 2.0 * (tan_half_h * vp.h / frame.h).atan();
        Some(RenderView::new(vp, c.pos, c.pos + fwd, up, fovy, false))
    }

    pub fn main_render_view(&self) -> RenderView {
        let vp = self.lay.viewport;
        if self.view.cam_view {
            let fr = self.camera_frame(vp, 0.88);
            if let Some(rv) = self.camera_render_view(vp, fr) {
                return rv;
            }
        }
        if let Some(rv) = self.game_render_view(vp) {
            return rv;
        }
        let v = &self.view;
        let shake = self.fx.shake_offset();
        let eye = v.eye() + shake;
        let up = if v.pitch.abs() > 89.0 {
            let y = v.yaw.to_radians();
            vec3(-y.cos(), -y.sin(), 0.0) * v.pitch.signum()
        } else {
            Vec3::Z
        };
        if v.ortho {
            let h = v.dist * 2.0 * (FOVY / 2.0).tan();
            RenderView::new(vp, eye, v.target + shake, up, h, true)
        } else {
            RenderView::new(vp, eye, v.target + shake, up, FOVY, false)
        }
    }

    // ------------------------------------------------------------------ animation

    pub fn evaluate_all(&mut self) {
        let f = self.frame as f32;
        for o in &mut self.scene.objects {
            o.evaluate(f);
        }
        self.scene.update_parents();
    }

    pub fn set_frame(&mut self, f: i32) {
        let f = f.clamp(-9999, 99999);
        if f != self.frame {
            self.frame = f;
            self.frame_f = f as f32;
            self.evaluate_all();
        }
    }

    fn tick_animation(&mut self) {
        if !self.playing {
            if self.play_started {
                self.play_started = false;
                self.stop_clips();
            }
            return;
        }
        self.frame_f += get_frame_time().min(0.1) * self.fps;
        if self.frame_f >= (self.frame_end + 1) as f32 {
            self.frame_f = self.frame_start as f32;
        }
        let f = self.frame_f.floor() as i32;
        if f != self.frame {
            let from = if self.play_started { self.frame } else { f - 1 };
            self.trigger_clips(from, f);
            self.frame = f;
            self.evaluate_all();
        } else if !self.play_started {
            self.trigger_clips(f - 1, f);
        }
        self.play_started = true;
    }

    // ------------------------------------------------------------------ keyboard

    fn keyboard(&mut self) {
        if self.modal != Modal::None {
            // The name prompt handles its own keys.
            if !matches!(self.modal, Modal::TextInput | Modal::Script | Modal::UiCreator) && (is_key_pressed(KeyCode::Escape) || (is_key_pressed(KeyCode::Enter) && self.modal != Modal::Tools)) {
                self.close_modal();
            }
            return;
        }
        // Flying with right mouse + WASD: those keys aren't shortcuts now.
        if self.rmb_fly.is_some() && is_mouse_button_down(MouseButton::Right) {
            return;
        }
        if let Some((p, flew)) = self.rmb_fly {
            if !is_mouse_button_down(MouseButton::Right) {
                self.rmb_fly = None;
                if !flew {
                    self.menu = Some((MenuId::Object, p));
                }
            }
        }
        if self.menu.is_none() && self.phys.is_none() && self.animator_keys() {
            return;
        }
        if is_key_pressed(KeyCode::Escape) {
            if self.menu.is_some() {
                self.menu = None;
            } else if self.phys.is_some() {
                self.phys_stop();
            }
        }
        if is_key_pressed(KeyCode::F5) {
            self.act(Action::GamePlay);
        }
        if is_key_pressed(KeyCode::F8) {
            self.act(Action::PhysPlay);
        }
        if is_key_pressed(KeyCode::F3) {
            self.act(Action::Tools);
            return;
        }
        let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl) || is_key_down(KeyCode::LeftSuper);
        let shift = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
        let alt = is_key_down(KeyCode::LeftAlt) || is_key_down(KeyCode::RightAlt);
        let k = |c| is_key_pressed(c);
        let mut acts = Vec::new();
        let edit = self.in_edit();
        // Animation editors (pointer over them)
        let over_anim = self.anim_view != AnimView::Timeline && hit(self.lay.timeline, self.ptr.pos);
        if over_anim && !ctrl {
            if k(KeyCode::X) || k(KeyCode::Delete) {
                return self.act(Action::DeleteKeys);
            }
            if k(KeyCode::A) && !alt {
                return self.act(Action::SelectAllKeys);
            }
            if k(KeyCode::A) && alt {
                self.sel_keys.clear();
                return;
            }
            if k(KeyCode::T) {
                self.menu = Some((MenuId::Keys, self.ptr.pos));
                return;
            }
        }
        // Brush modes: Blender's sculpt/paint hotkeys
        if self.in_brush_mode() && !ctrl && !alt {
            let r = if self.sculpt_obj.is_some() { &mut self.brushes.sculpt_radius } else { &mut self.brushes.paint_radius };
            if k(KeyCode::LeftBracket) {
                *r = (*r / 1.15).max(3.0);
                return;
            }
            if k(KeyCode::RightBracket) {
                *r = (*r * 1.15).min(400.0);
                return;
            }
            if self.sculpt_obj.is_some() {
                let map = [
                    (KeyCode::X, SculptBrush::Draw),
                    (KeyCode::D, SculptBrush::Draw),
                    (KeyCode::I, SculptBrush::Inflate),
                    (KeyCode::S, SculptBrush::Smooth),
                    (KeyCode::G, SculptBrush::Grab),
                    (KeyCode::F, SculptBrush::Flatten),
                    (KeyCode::P, SculptBrush::Pinch),
                ];
                for (key, b) in map {
                    if k(key) && !shift {
                        self.brushes.sculpt = b;
                        return;
                    }
                }
                if shift && k(KeyCode::D) {
                    return self.act(Action::SculptDetail);
                }
            } else {
                let map = [(KeyCode::D, PaintBrush::Draw), (KeyCode::S, PaintBrush::Soften), (KeyCode::E, PaintBrush::Erase), (KeyCode::F, PaintBrush::Fill)];
                for (key, b) in map {
                    if k(key) {
                        self.brushes.paint = b;
                        return;
                    }
                }
            }
        }
        let arm_active = self.scene.active_obj().map_or(false, |o| o.armature.is_some());
        if k(KeyCode::Tab) && ctrl && arm_active {
            // Blender: Ctrl Tab toggles Pose Mode on armatures.
            acts.push(Action::SetMode(if self.in_pose() { Mode::Object } else { Mode::Pose }));
        } else if k(KeyCode::Tab) && ctrl {
            self.menu = Some((MenuId::Mode, self.ptr.pos));
        } else if self.in_rig_edit() && !ctrl && !alt && !shift && k(KeyCode::E) {
            acts.push(Action::BoneExtrude);
        } else if self.in_rig_edit() && shift && k(KeyCode::A) {
            acts.push(Action::BoneAdd);
        } else if ctrl && k(KeyCode::P) {
            acts.push(Action::ParentArmature);
        } else if alt && k(KeyCode::P) {
            acts.push(Action::ClearParent);
        } else if k(KeyCode::Tab) {
            acts.push(Action::ToggleEdit);
        } else if ctrl && shift && k(KeyCode::S) {
            acts.push(Action::SaveAs);
        } else if ctrl && k(KeyCode::S) {
            acts.push(Action::Save);
        } else if ctrl && k(KeyCode::O) {
            acts.push(Action::Open);
        } else if ctrl && k(KeyCode::E) {
            acts.push(Action::ExportObj);
        } else if edit && ctrl && k(KeyCode::B) {
            acts.push(Action::Edit(EditOp::Bevel));
        } else if edit && ctrl && k(KeyCode::R) {
            acts.push(Action::Edit(EditOp::LoopCut));
        } else if edit && ctrl && k(KeyCode::L) {
            acts.push(Action::Edit(EditOp::SelectLinked));
        } else if edit && ctrl && (k(KeyCode::Equal) || k(KeyCode::KpAdd)) {
            acts.push(Action::Edit(EditOp::SelectMore));
        } else if edit && ctrl && (k(KeyCode::Minus) || k(KeyCode::KpSubtract)) {
            acts.push(Action::Edit(EditOp::SelectLess));
        } else if edit && ctrl && k(KeyCode::T) {
            acts.push(Action::Edit(EditOp::Triangulate));
        } else if edit && alt && k(KeyCode::J) {
            acts.push(Action::Edit(EditOp::TrisToQuads));
        } else if edit && shift && k(KeyCode::N) {
            acts.push(Action::Edit(EditOp::RecalcNormals));
        } else if edit && !ctrl && !alt && k(KeyCode::I) {
            acts.push(Action::Edit(if shift { EditOp::InsetIndividual } else { EditOp::Inset }));
        } else if edit && !ctrl && !alt && !shift && k(KeyCode::P) {
            acts.push(Action::Edit(EditOp::Separate));
        } else if edit && !ctrl && !alt && !shift && k(KeyCode::V) {
            acts.push(Action::Edit(EditOp::Bridge));
        } else if !edit && ctrl && k(KeyCode::J) {
            acts.push(Action::JoinObjects);
        } else if ctrl && k(KeyCode::A) {
            self.menu = Some((MenuId::Apply, self.ptr.pos));
        } else if shift && !ctrl && k(KeyCode::S) {
            self.menu = Some((MenuId::Snap, self.ptr.pos));
        } else if edit && !ctrl && !alt && !shift && (k(KeyCode::Key1) || k(KeyCode::Key2) || k(KeyCode::Key3) || k(KeyCode::E) || k(KeyCode::M) || k(KeyCode::F)) {
            for (key, a) in [
                (KeyCode::Key1, Action::SelMode(SelMode::Vert)),
                (KeyCode::Key2, Action::SelMode(SelMode::Edge)),
                (KeyCode::Key3, Action::SelMode(SelMode::Face)),
                (KeyCode::E, Action::Edit(EditOp::Extrude)),
                (KeyCode::M, Action::Edit(EditOp::Merge)),
                (KeyCode::F, Action::Edit(EditOp::Fill)),
            ] {
                if k(key) {
                    acts.push(a);
                }
            }
        } else if edit && alt && k(KeyCode::N) {
            acts.push(Action::Edit(EditOp::Flip));
        } else if k(KeyCode::F2) {
            acts.push(Action::Rename);
        } else if ctrl && shift && k(KeyCode::Z) {
            acts.push(Action::Redo);
        } else if ctrl && k(KeyCode::Z) {
            acts.push(Action::Undo);
        } else if ctrl && k(KeyCode::Y) {
            acts.push(Action::Redo);
        } else if ctrl && k(KeyCode::N) {
            acts.push(Action::New);
        } else if ctrl && k(KeyCode::I) {
            acts.push(Action::SelInvert);
        } else if ctrl && alt && k(KeyCode::Kp0) {
            acts.push(Action::AlignCamera);
        } else if shift && k(KeyCode::D) {
            acts.push(Action::Duplicate);
        } else if shift && k(KeyCode::A) {
            self.menu = Some((MenuId::Add, self.ptr.pos));
        } else if alt && k(KeyCode::A) {
            acts.push(Action::SelNone);
        } else if alt && k(KeyCode::H) {
            acts.push(Action::UnhideAll);
        } else if alt && k(KeyCode::G) {
            acts.push(Action::ClearLoc);
        } else if alt && k(KeyCode::R) {
            acts.push(Action::ClearRot);
        } else if alt && k(KeyCode::S) {
            acts.push(Action::ClearScale);
        } else if shift && k(KeyCode::Left) {
            self.set_frame(self.frame_start);
        } else if shift && k(KeyCode::Right) {
            self.set_frame(self.frame_end);
        } else if !ctrl && !alt {
            let map = [
                (KeyCode::A, Action::SelAll),
                (KeyCode::X, Action::Delete),
                (KeyCode::Delete, Action::Delete),
                (KeyCode::W, Action::Tool(Tool::Select)),
                (KeyCode::G, Action::Tool(Tool::Move)),
                (KeyCode::R, Action::Tool(Tool::Rotate)),
                (KeyCode::S, Action::Tool(Tool::Scale)),
                (KeyCode::I, Action::InsertKey),
                (KeyCode::H, Action::Hide),
                (KeyCode::N, Action::ToggleSide),
                (KeyCode::Space, Action::Play),
                (KeyCode::F12, Action::Render),
                (KeyCode::Home, Action::FrameAll),
                (KeyCode::KpDecimal, Action::FrameSel),
                (KeyCode::Period, Action::FrameSel),
                (KeyCode::F, Action::FrameSel),
                (KeyCode::Kp0, Action::ViewCamera),
                (KeyCode::Kp5, Action::TogglePersp),
                (KeyCode::Z, Action::Shade(Shading::Wire)),
            ];
            for (key, a) in map {
                if k(key) {
                    acts.push(a);
                }
            }
            let sgn = if ctrl { -1.0 } else { 1.0 };
            if k(KeyCode::Kp1) {
                acts.push(Action::ViewAxis(vec3(0.0, -sgn, 0.0)));
            }
            if k(KeyCode::Kp3) {
                acts.push(Action::ViewAxis(vec3(sgn, 0.0, 0.0)));
            }
            if k(KeyCode::Kp7) {
                acts.push(Action::ViewAxis(vec3(0.0, 0.0, sgn)));
            }
            if k(KeyCode::Left) {
                self.set_frame(self.frame - 1);
            }
            if k(KeyCode::Right) {
                self.set_frame(self.frame + 1);
            }
        }
        for a in acts {
            self.act(a);
        }
    }

    // ------------------------------------------------------------------ touch gestures

    fn gestures(&mut self) {
        let ts = live_touches();
        let active: Vec<Vec2> = ts
            .iter()
            .filter(|t| !matches!(t.phase, TouchPhase::Ended | TouchPhase::Cancelled))
            .map(|t| t.position)
            .collect();
        if active.len() >= 2 {
            let c = (active[0] + active[1]) * 0.5;
            let spread = (active[0] - active[1]).length().max(1.0);
            if !self.ptr.gesture {
                // Start a two-finger gesture if it began over the viewport.
                self.ptr.gesture = true;
                self.ptr.cancel = true;
                if let Drag::Transform(td) = &self.drag {
                    // Revert an in-progress transform.
                    for (i, p, r, s) in td.starts.clone() {
                        if let Some(o) = self.scene.objects.get_mut(i) {
                            o.pos = p;
                            o.rot = r;
                            o.scale = s;
                        }
                    }
                    self.undo.pop();
                }
                self.drag = Drag::None;
                self.ptr.g_center = c;
                self.ptr.g_spread = spread;
                let in_vp = hit(self.lay.viewport, c) && self.modal == Modal::None;
                self.gesture_active_in_vp(in_vp);
            } else if self.ptr.gesture_vp {
                let dc = c - self.ptr.g_center;
                let ratio = self.ptr.g_spread / spread;
                self.exit_cam_view();
                self.pan_view(dc);
                self.view.dist = (self.view.dist * ratio).clamp(0.05, 5000.0);
                self.ptr.g_center = c;
                self.ptr.g_spread = spread;
            }
        } else if self.ptr.gesture && active.is_empty() && !self.ptr.down {
            self.ptr.gesture = false;
        }
        if self.ptr.gesture {
            self.ptr.cancel = true;
        }
    }

    fn gesture_active_in_vp(&mut self, v: bool) {
        self.ptr.gesture_vp = v;
    }

    pub fn pan_view(&mut self, d: Vec2) {
        let rv = self.main_render_view();
        let w = rv.wpp(self.view.target);
        self.view.target += (-rv.right * d.x + rv.up * d.y) * w;
    }

    pub fn orbit_view(&mut self, d: Vec2) {
        self.end_axis_view();
        self.view.yaw -= d.x * 0.4;
        self.view.pitch = (self.view.pitch + d.y * 0.4).clamp(-89.9, 89.9);
    }

    pub fn zoom_view(&mut self, steps: f32) {
        self.exit_cam_view();
        self.view.dist = (self.view.dist * (1.0 - 0.12 * steps)).clamp(0.05, 5000.0);
    }

    // ------------------------------------------------------------------ viewport input

    pub fn over_overlay(&self, p: Vec2) -> bool {
        self.overlay_rects.iter().any(|r| hit(*r, p))
    }

    fn viewport_press(&mut self) {
        let p = self.ptr.pos;
        if self.ptr.gesture || self.modal != Modal::None {
            return;
        }
        // Wheel zoom over the viewport.
        if self.ptr.wheel != 0.0 && hit(self.lay.viewport, p) && self.input_layer(p) == 0 && !self.over_overlay(p) {
            self.zoom_view(self.ptr.wheel);
        }
        if !self.ptr.pressed {
            return;
        }
        if self.menu.is_some() && self.input_layer(p) == -1 {
            // Clicking outside an open menu closes it (and does nothing else).
            self.menu = None;
            self.ptr.cancel = true;
            return;
        }
        if !hit(self.lay.viewport, p) || self.input_layer(p) != 0 || self.over_overlay(p) {
            return;
        }
        let shift = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
        match self.ptr.button {
            Some(MouseButton::Middle) => {
                self.drag = if shift { Drag::Pan } else { Drag::Orbit };
            }
            Some(MouseButton::Right) => {
                self.rmb_fly = Some((p, false));
                self.ptr.cancel = true;
            }
            _ => {
                let rv = self.main_render_view();
                if self.in_brush_mode() {
                    if !self.begin_stroke(&rv, p) {
                        self.drag = Drag::Pending { origin: PanelId::Viewport, hit_selected: false };
                    }
                    return;
                }
                if self.phys.is_some() {
                    // Playtest: grab unanchored parts and throw them around.
                    if let Some(i) = self.pick(&rv, p) {
                        let (ro, rd) = rv.ray(p);
                        if self.phys_grab(ro, rd, i) {
                            self.drag = Drag::Grab;
                            return;
                        }
                    }
                }
                if self.animator.is_some() {
                    self.drag = if self.anim_press(&rv, p) { Drag::Pose } else { Drag::Pending { origin: PanelId::Viewport, hit_selected: false } };
                    return;
                }
                if let Some(axis) = self.gizmo_hit(&rv, p) {
                    self.start_transform(&rv, axis, self.tool, p);
                    return;
                }
                let hit_sel = !self.in_edit() && self.pick(&rv, p).map(|i| self.scene.objects[i].selected).unwrap_or(false);
                self.drag = Drag::Pending { origin: PanelId::Viewport, hit_selected: hit_sel };
            }
        }
    }

    fn update_drag(&mut self) {
        if self.ptr.gesture {
            return;
        }
        let d = self.ptr.delta;
        let shift = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
        let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
        match &mut self.drag {
            Drag::Pending { origin: PanelId::Viewport, hit_selected } if self.ptr.moved => {
                if *hit_selected && self.tool == Tool::Move {
                    let rv = self.main_render_view();
                    let p = self.ptr.press_pos;
                    self.start_transform(&rv, None, Tool::Move, p);
                } else if shift || ctrl {
                    self.drag = Drag::Pan;
                    self.pan_view(self.ptr.pos - self.ptr.press_pos);
                } else {
                    self.drag = Drag::Orbit;
                    self.orbit_view(self.ptr.pos - self.ptr.press_pos);
                }
            }
            Drag::Orbit | Drag::NavOrbit => self.orbit_view(d),
            Drag::Pan | Drag::NavPan => {
                self.pan_view(d);
            }
            Drag::NavZoom => {
                self.exit_cam_view();
                self.view.dist = (self.view.dist * (d.y * 0.01).exp()).clamp(0.05, 5000.0);
            }
            Drag::Transform(_) => self.apply_transform(),
            Drag::Stroke => self.update_stroke(),
            Drag::Keys(_) => self.update_key_drag(),
            Drag::Pose => self.anim_drag_update(),
            Drag::Grab => {
                let rv = self.main_render_view();
                let (ro, rd) = rv.ray(self.ptr.pos);
                self.phys_drag(ro, rd);
            }
            _ => {}
        }
    }

    fn finish_drag(&mut self) {
        let released = self.ptr.released;
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::Pending { origin: PanelId::Viewport, .. } if released && !self.ptr.moved && !self.ptr.cancel => {
                let rv = self.main_render_view();
                let shift = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
                if self.animator.is_some() {
                    self.anim_tap(&rv, self.ptr.press_pos);
                    return;
                }
                if self.in_edit() {
                    self.edit_pick(&rv, self.ptr.press_pos, shift);
                    return;
                }
                if self.in_rig() {
                    self.rig_pick(&rv, self.ptr.press_pos, shift);
                    return;
                }
                if self.in_brush_mode() {
                    return;
                }
                match self.pick(&rv, self.ptr.press_pos) {
                    Some(i) => {
                        if shift {
                            if self.scene.active == Some(i) && self.scene.objects[i].selected {
                                self.scene.objects[i].selected = false;
                            } else {
                                self.scene.objects[i].selected = true;
                                self.scene.active = Some(i);
                            }
                        } else {
                            self.scene.deselect_all();
                            self.scene.objects[i].selected = true;
                            self.scene.active = Some(i);
                        }
                    }
                    None => {
                        if !shift {
                            self.scene.deselect_all();
                        }
                    }
                }
            }
            Drag::Grab => self.phys_release(),
            Drag::Pose => self.anim_drag_end(),
            Drag::Transform(_) => {
                if !self.ptr.moved {
                    // A tap on the gizmo: put back the snapshot (undoes any jitter) and drop the step.
                    if let Some(snap) = self.undo.pop() {
                        self.scene = snap;
                        self.validate_modes();
                    }
                } else {
                    self.autokey_selected();
                }
            }
            Drag::Stroke => self.end_stroke(),
            _ => {}
        }
    }

    // ------------------------------------------------------------------ picking

    pub fn pick(&self, rv: &RenderView, p: Vec2) -> Option<usize> {
        let (ro, rd) = rv.ray(p);
        let s = self.s();
        let mut best: Option<(f32, usize)> = None;
        for (i, o) in self.scene.objects.iter().enumerate() {
            if !o.visible || o.locked {
                continue;
            }
            let m = o.matrix();
            if o.armature.is_some() {
                let tol = if self.ptr.touch { 16.0 } else { 8.0 } * s;
                if let Some(b) = self.bone_hit(rv, o, p, false, tol) {
                    let (h, _) = self.bone_joints_world(o, false)[b];
                    // Bones are usually inside meshes: prefer them slightly.
                    let t = (h - ro).dot(rd).max(0.0) * 0.5;
                    if best.map_or(true, |(bt, _)| t < bt) {
                        best = Some((t, i));
                    }
                }
                continue;
            }
            let em = self.eval(o);
            let mut t_hit: Option<f32> = None;
            let wire: Vec<(Vec3, Vec3)> = match &em {
                Some(em) if !em.tris.is_empty() => {
                    let wp: Vec<Vec3> = em.pos.iter().map(|p| m.transform_point3(*p)).collect();
                    for t in &em.tris {
                        if let Some(d) = ray_tri(ro, rd, wp[t[0] as usize], wp[t[1] as usize], wp[t[2] as usize]) {
                            if t_hit.map_or(true, |x| d < x) {
                                t_hit = Some(d);
                            }
                        }
                    }
                    Vec::new()
                }
                Some(em) => em.edges.iter().map(|e| (em.pos[e[0] as usize], em.pos[e[1] as usize])).collect(),
                None => wire_shape(o.kind),
            };
            if t_hit.is_none() && (!wire.is_empty() || !o.kind.is_mesh()) {
                // Wire-only objects: pick by screen distance to their edges.
                let tol = if self.ptr.touch { 16.0 } else { 8.0 } * s;
                let mut near = false;
                if let Some(sp) = rv.project(o.pos) {
                    near = (sp - p).length() < tol * 1.5;
                }
                if !near {
                    for (a, b) in &wire {
                        if let (Some(sa), Some(sb)) = (rv.project(m.transform_point3(*a)), rv.project(m.transform_point3(*b))) {
                            if seg_dist(p, sa, sb) < tol {
                                near = true;
                                break;
                            }
                        }
                    }
                }
                if near {
                    t_hit = Some((o.pos - ro).dot(rd).max(0.0) - 0.01);
                }
            }
            if let Some(t) = t_hit {
                if best.map_or(true, |(bt, _)| t < bt) {
                    best = Some((t, i));
                }
            }
        }
        best.map(|(_, i)| i)
    }

    // ------------------------------------------------------------------ gizmo

    pub fn gizmo_target(&self) -> Option<Vec3> {
        if self.tool == Tool::Select || self.in_brush_mode() || self.phys.is_some() {
            return None;
        }
        if self.in_edit() {
            return self.edit_sel_center();
        }
        if self.in_rig() {
            return self.rig_gizmo();
        }
        let o = self.scene.active_obj()?;
        if !o.selected || !o.visible {
            return None;
        }
        Some(o.pos)
    }

    pub fn gizmo_len(&self, rv: &RenderView, o: Vec3) -> f32 {
        let px = if self.lay.narrow { 70.0 } else { 80.0 } * self.s();
        rv.wpp(o) * px
    }

    pub fn ring_points(&self, rv: &RenderView, o: Vec3, axis: usize, r: f32) -> Vec<Vec2> {
        let (u, v) = match axis {
            0 => (Vec3::Y, Vec3::Z),
            1 => (Vec3::Z, Vec3::X),
            _ => (Vec3::X, Vec3::Y),
        };
        (0..=48)
            .filter_map(|i| {
                let a = i as f32 / 48.0 * std::f32::consts::TAU;
                rv.project(o + (u * a.cos() + v * a.sin()) * r)
            })
            .collect()
    }

    /// Returns Some(None) for the centre handle, Some(Some(axis)) for an axis.
    pub fn gizmo_hit(&self, rv: &RenderView, p: Vec2) -> Option<Option<usize>> {
        let o = self.gizmo_target()?;
        let c = rv.project(o)?;
        let l = self.gizmo_len(rv, o);
        let s = self.s();
        let tol = if self.ptr.touch { 18.0 } else { 9.0 } * s;
        let mut best: Option<(f32, Option<usize>)> = None;
        if (p - c).length() < tol * 1.1 {
            best = Some(((p - c).length(), None));
        }
        let axes = [Vec3::X, Vec3::Y, Vec3::Z];
        for i in 0..3 {
            let d = match self.tool {
                Tool::Rotate => {
                    let pts = self.ring_points(rv, o, i, l * 0.9);
                    pts.windows(2).map(|w| seg_dist(p, w[0], w[1])).fold(f32::MAX, f32::min)
                }
                _ => match rv.project(o + axes[i] * l) {
                    Some(tip) => {
                        let start = c + (tip - c) * 0.2;
                        seg_dist(p, start, tip)
                    }
                    None => f32::MAX,
                },
            };
            if d < tol && best.map_or(true, |(bd, _)| d < bd) {
                best = Some((d, Some(i)));
            }
        }
        if self.tool == Tool::Rotate && best.is_none() {
            // Outer white ring rotates around the view axis.
            let rr = 1.15 * l / rv.wpp(o);
            let d = ((p - c).length() - rr).abs();
            if d < tol {
                best = Some((d, None));
            }
        }
        best.map(|(_, a)| a)
    }

    pub fn start_transform(&mut self, rv: &RenderView, axis: Option<usize>, tool: Tool, mouse: Vec2) {
        let Some(origin) = self.gizmo_target().or_else(|| self.scene.active_obj().map(|o| o.pos)) else { return };
        self.push_undo();
        let (mut edit_starts, mut edit_inv) = (Vec::new(), Mat4::IDENTITY);
        if let Some((o, m, e)) = self.edit_mesh() {
            let mat = o.matrix();
            edit_inv = mat.inverse();
            edit_starts = (0..m.verts.len()).filter(|&i| e.sel[i]).map(|i| (i, mat.transform_point3(m.verts[i]))).collect();
        }
        let mut rig_drag = None;
        if self.in_rig_edit() {
            (edit_starts, edit_inv) = self.rig_edit_starts();
            if edit_starts.is_empty() {
                self.undo.pop();
                return;
            }
        } else if self.in_pose() {
            let rd = self.rig_pose_starts();
            if rd.pose.is_empty() {
                self.undo.pop();
                return;
            }
            rig_drag = Some(rd);
        }
        let starts: Vec<(usize, Vec3, Vec3, Vec3)> = if self.in_edit() || self.in_rig() { Vec::new() } else { self
            .scene
            .objects
            .iter()
            .enumerate()
            .filter(|(_, o)| o.selected)
            .map(|(i, o)| (i, o.pos, o.rot, o.scale))
            .collect() };
        let l = self.gizmo_len(rv, origin);
        let c = rv.project(origin).unwrap_or(mouse);
        let (mut axis_s, mut axis_len_s) = (vec2(1.0, 0.0), 1.0);
        if let Some(a) = axis {
            let av = [Vec3::X, Vec3::Y, Vec3::Z][a];
            if let Some(tip) = rv.project(origin + av * l) {
                let d = tip - c;
                if d.length() > 1.0 {
                    axis_s = d.normalize();
                    axis_len_s = d.length();
                }
            }
        }
        let toward_viewer = match axis {
            Some(a) => [Vec3::X, Vec3::Y, Vec3::Z][a].dot(rv.eye - origin) > 0.0,
            None => true,
        };
        self.drag = Drag::Transform(Box::new(TDrag {
            tool,
            axis,
            start_mouse: mouse,
            last_mouse: mouse,
            center_s: c,
            starts,
            len_world: l,
            axis_s,
            axis_len_s,
            right: rv.right,
            up: rv.up,
            wpp: rv.wpp(origin),
            acc_angle: 0.0,
            toward_viewer,
            view_axis: -rv.view_dir_at(origin),
            edit_starts,
            edit_inv,
            pivot: origin,
            rig: rig_drag,
        }));
    }

    fn apply_transform(&mut self) {
        let mouse = self.ptr.pos;
        let snap = self.snap ^ (is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl));
        let Drag::Transform(td) = &mut self.drag else { return };
        let total = mouse - td.start_mouse;
        let snapf = |v: f32, inc: f32| if snap { (v / inc).round() * inc } else { v };
        if let Some(rd) = td.rig.clone() {
            // Pose Mode: bone transforms in world space, converted to each bone's pose space.
            use crate::rig::Delta;
            let axes = [Vec3::X, Vec3::Y, Vec3::Z];
            let d = match td.tool {
                Tool::Move | Tool::Select => Delta::Move(match td.axis {
                    Some(a) => axes[a] * snapf(total.dot(td.axis_s) / td.axis_len_s * td.len_world, 0.25),
                    None => (td.right * total.x - td.up * total.y) * td.wpp,
                }),
                Tool::Rotate => {
                    let a0 = (td.last_mouse - td.center_s).to_angle();
                    let a1 = (mouse - td.center_s).to_angle();
                    let mut da = a1 - a0;
                    while da > std::f32::consts::PI {
                        da -= std::f32::consts::TAU;
                    }
                    while da < -std::f32::consts::PI {
                        da += std::f32::consts::TAU;
                    }
                    td.acc_angle += da;
                    td.last_mouse = mouse;
                    let sign = if td.toward_viewer { -1.0 } else { 1.0 };
                    let ang = snapf((td.acc_angle * sign).to_degrees(), 15.0).to_radians();
                    let axis = td.axis.map(|a| axes[a]).unwrap_or(td.view_axis);
                    Delta::Rotate(Quat::from_axis_angle(axis, ang))
                }
                Tool::Scale => {
                    let f = match td.axis {
                        Some(_) => 1.0 + total.dot(td.axis_s) / td.axis_len_s,
                        None => (mouse - td.center_s).length() / (td.start_mouse - td.center_s).length().max(4.0),
                    };
                    Delta::Scale(td.axis, snapf(f, 0.1))
                }
            };
            self.rig_pose_apply(&rd, &d);
            return;
        }
        if !td.edit_starts.is_empty() {
            // Edit mode: transform the selected vertices in world space around the pivot.
            let axes = [Vec3::X, Vec3::Y, Vec3::Z];
            let piv = td.pivot;
            let xf: Box<dyn Fn(Vec3) -> Vec3> = match td.tool {
                Tool::Move | Tool::Select => {
                    let d = match td.axis {
                        Some(a) => axes[a] * snapf(total.dot(td.axis_s) / td.axis_len_s * td.len_world, 0.25),
                        None => (td.right * total.x - td.up * total.y) * td.wpp,
                    };
                    Box::new(move |w| w + d)
                }
                Tool::Rotate => {
                    let a0 = (td.last_mouse - td.center_s).to_angle();
                    let a1 = (mouse - td.center_s).to_angle();
                    let mut da = a1 - a0;
                    while da > std::f32::consts::PI {
                        da -= std::f32::consts::TAU;
                    }
                    while da < -std::f32::consts::PI {
                        da += std::f32::consts::TAU;
                    }
                    td.acc_angle += da;
                    td.last_mouse = mouse;
                    let sign = if td.toward_viewer { -1.0 } else { 1.0 };
                    let ang = snapf((td.acc_angle * sign).to_degrees(), 15.0).to_radians();
                    let axis = td.axis.map(|a| axes[a]).unwrap_or(td.view_axis);
                    let q = Quat::from_axis_angle(axis, ang);
                    Box::new(move |w| piv + q * (w - piv))
                }
                Tool::Scale => {
                    let f = match td.axis {
                        Some(_) => 1.0 + total.dot(td.axis_s) / td.axis_len_s,
                        None => (mouse - td.center_s).length() / (td.start_mouse - td.center_s).length().max(4.0),
                    };
                    let f = snapf(f, 0.1);
                    let ax = td.axis;
                    Box::new(move |w| match ax {
                        Some(a) => {
                            let mut r = w;
                            r[a] = piv[a] + (w[a] - piv[a]) * f;
                            r
                        }
                        None => piv + (w - piv) * f,
                    })
                }
            };
            if let Some(e) = &self.edit {
                let o = &mut self.scene.objects[e.obj];
                if let Some(m) = o.mesh.as_mut() {
                    for &(i, w0) in &td.edit_starts {
                        if let Some(v) = m.verts.get_mut(i) {
                            *v = td.edit_inv.transform_point3(xf(w0));
                        }
                    }
                }
                o.touch();
            } else if self.rig.is_some() {
                let pts: Vec<(usize, Vec3)> = td.edit_starts.iter().map(|&(i, w0)| (i, td.edit_inv.transform_point3(xf(w0)))).collect();
                self.rig_edit_apply(&pts);
            }
            return;
        }
        match td.tool {
            Tool::Move | Tool::Select => {
                for &(i, p0, _, _) in &td.starts {
                    let o = &mut self.scene.objects[i];
                    match td.axis {
                        Some(a) => {
                            let t = total.dot(td.axis_s) / td.axis_len_s * td.len_world;
                            let mut p = p0;
                            p[a] = snapf(p0[a] + t, 0.25);
                            o.pos = p;
                        }
                        None => {
                            let w = (td.right * total.x - td.up * total.y) * td.wpp;
                            let p = p0 + w;
                            o.pos = vec3(snapf(p.x, 0.25), snapf(p.y, 0.25), snapf(p.z, 0.25));
                        }
                    }
                }
            }
            Tool::Rotate => {
                let a0 = (td.last_mouse - td.center_s).to_angle();
                let a1 = (mouse - td.center_s).to_angle();
                let mut da = a1 - a0;
                while da > std::f32::consts::PI {
                    da -= std::f32::consts::TAU;
                }
                while da < -std::f32::consts::PI {
                    da += std::f32::consts::TAU;
                }
                td.acc_angle += da;
                td.last_mouse = mouse;
                let sign = if td.toward_viewer { -1.0 } else { 1.0 };
                let ang = snapf((td.acc_angle * sign).to_degrees(), 15.0).to_radians();
                let axis = match td.axis {
                    Some(a) => [Vec3::X, Vec3::Y, Vec3::Z][a],
                    None => td.view_axis,
                };
                for &(i, _, r0, _) in &td.starts {
                    let o = &mut self.scene.objects[i];
                    let q0 = {
                        let r = r0 * (std::f32::consts::PI / 180.0);
                        Quat::from_euler(EulerRot::ZYX, r.z, r.y, r.x)
                    };
                    let q = Quat::from_axis_angle(axis, ang) * q0;
                    let (z, y, x) = q.to_euler(EulerRot::ZYX);
                    let mut nr = vec3(x, y, z).to_array().map(|v| v.to_degrees());
                    // Keep angles continuous with the start rotation (avoid jumps of 360°).
                    for k in 0..3 {
                        while nr[k] - r0[k] > 180.0 {
                            nr[k] -= 360.0;
                        }
                        while nr[k] - r0[k] < -180.0 {
                            nr[k] += 360.0;
                        }
                    }
                    if let Some(a) = td.axis {
                        // Single-axis rotations on Z map exactly onto the Z euler channel.
                        if a == 2 {
                            nr = [r0.x, r0.y, r0.z + ang.to_degrees()];
                        }
                    }
                    o.rot = Vec3::from_array(nr);
                }
            }
            Tool::Scale => {
                let f = match td.axis {
                    Some(_) => 1.0 + total.dot(td.axis_s) / td.axis_len_s,
                    None => {
                        let d0 = (td.start_mouse - td.center_s).length().max(4.0);
                        (mouse - td.center_s).length() / d0
                    }
                };
                for &(i, _, _, s0) in &td.starts {
                    let o = &mut self.scene.objects[i];
                    let mut s = s0;
                    match td.axis {
                        Some(a) => s[a] = snapf(s0[a] * f, 0.1),
                        None => s = (s0 * f).to_array().map(|v| snapf(v, 0.1)).into(),
                    }
                    o.scale = s;
                }
            }
        }
    }

    // ------------------------------------------------------------------ 3D drawing

    pub fn shade_color(&self, base: Color, n: Vec3, p: Vec3, rv: &RenderView, mode: Shading, metallic: f32, roughness: f32) -> Color {
        let v = -rv.view_dir_at(p);
        let n = if n.dot(v) < 0.0 { -n } else { n };
        match mode {
            Shading::Solid | Shading::Wire => {
                let l1 = (v + rv.up * 0.8 - rv.right * 0.5).normalize();
                let l2 = (rv.right + rv.up * 0.2).normalize();
                let i = 0.30 + 0.62 * n.dot(l1).max(0.0) + 0.15 * n.dot(l2).max(0.0);
                Color::new((base.r * i).min(1.0), (base.g * i).min(1.0), (base.b * i).min(1.0), 1.0)
            }
            Shading::Material => {
                let amb = 0.2 + 0.25 * self.world_strength;
                let mut diff = vec3(0.0, 0.0, 0.0);
                let mut spec = vec3(0.0, 0.0, 0.0);
                let shin = 4.0 + (1.0 - roughness).powi(2) * 120.0;
                let mut lights = 0;
                for o in self.scene.objects.iter().filter(|o| o.kind == Kind::Light && o.visible) {
                    lights += 1;
                    let ld = o.pos - p;
                    let dist2 = ld.length_squared().max(0.5);
                    let l = ld.normalize();
                    let power = o.energy / 1000.0 * (30.0 / dist2).min(2.5);
                    let lc = vec3(o.color.r, o.color.g, o.color.b) * power;
                    diff += lc * n.dot(l).max(0.0);
                    let h = (l + v).normalize();
                    spec += lc * n.dot(h).max(0.0).powf(shin) * (1.0 - roughness * 0.8);
                }
                if lights == 0 {
                    let l = (v + rv.up).normalize();
                    diff += Vec3::splat(n.dot(l).max(0.0));
                }
                // Sky fill from above, tinted by the world colour.
                let w = vec3(self.world_color.r, self.world_color.g, self.world_color.b);
                let sky = (w * 0.6 + Vec3::splat(0.25)) * (0.5 + 0.5 * n.z) * amb * 1.6;
                let b = vec3(base.r, base.g, base.b);
                let kd = 1.0 - metallic * 0.85;
                let spec_col = Vec3::splat(1.0).lerp(b, metallic);
                let c = b * (diff * kd + sky + Vec3::splat(amb * 0.55)) + spec * spec_col;
                // Simple filmic-ish tone curve.
                let t = |x: f32| (x / (1.0 + x * 0.35)).min(1.0);
                Color::new(t(c.x), t(c.y), t(c.z), 1.0)
            }
        }
    }

    fn shade_obj(&self, o: &Object, base: Color, n: Vec3, p: Vec3, rv: &RenderView, mode: Shading) -> Color {
        let mut c = self.shade_color(base, n, p, rv, mode, o.metallic, o.roughness);
        if !self.fx.lights.is_empty() && mode != Shading::Wire {
            let l = self.fx.light_at(p, n);
            c = Color::new((c.r + base.r * l.x).min(1.0), (c.g + base.g * l.y).min(1.0), (c.b + base.b * l.z).min(1.0), c.a);
        }
        if o.emission > 0.0 && mode == Shading::Material {
            let e = (o.emission * 0.6).min(1.0);
            Color::new((c.r + base.r * e).min(1.0), (c.g + base.g * e).min(1.0), (c.b + base.b * e).min(1.0), 1.0)
        } else {
            c
        }
    }

    /// The object's mesh after modifiers (cached until the mesh/modifiers change).
    pub fn eval(&self, o: &Object) -> Option<Rc<EvalMesh>> {
        let m = o.mesh.as_ref()?;
        // Meshes bound to an armature also depend on its pose and both transforms.
        let skin = self.skin_source(o);
        let key = match skin {
            Some((_, ao)) => {
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                o.rev.hash(&mut h);
                ao.rev.hash(&mut h);
                for v in o.matrix().to_cols_array().iter().chain(ao.matrix().to_cols_array().iter()) {
                    v.to_bits().hash(&mut h);
                }
                h.finish()
            }
            None => o.rev,
        };
        let mut map = self.eval_cache.borrow_mut();
        if let Some((rev, e)) = map.get(&o.uid) {
            if *rev == key {
                return Some(e.clone());
            }
        }
        let deformed;
        let base = match skin {
            Some((sk, ao)) => {
                let mut d = m.clone();
                d.verts = crate::rig::skin_verts(&m.verts, sk, ao.armature.as_ref().unwrap(), ao.matrix(), o.matrix());
                deformed = d;
                &deformed
            }
            None => m,
        };
        let em = Rc::new(EvalMesh::build(&apply_modifiers(base, &o.modifiers)));
        if map.len() > self.scene.objects.len() * 2 + 32 {
            let live: HashSet<u64> = self.scene.objects.iter().map(|o| o.uid).collect();
            map.retain(|k, _| live.contains(k));
        }
        map.insert(o.uid, (key, em.clone()));
        Some(em)
    }

    pub fn draw_scene(&self, rv: &RenderView, mode: Shading, overlays: bool) {
        let t0 = std::time::Instant::now();
        self.draw_scene_inner(rv, mode, overlays);
        perf_log("scene", t0.elapsed().as_secs_f64());
    }

    fn draw_scene_inner(&self, rv: &RenderView, mode: Shading, overlays: bool) {
        set_camera(&rv.cam);
        let mut batch = Batch::new();
        let plate = overlays && self.has_baseplate();
        if overlays && !plate {
            // Like Blender, the floor grid sits underneath everything (no depth writes).
            let gl = unsafe { get_internal_gl() };
            gl.quad_gl.depth_test(false);
            self.draw_grid(false);
            let gl = unsafe { get_internal_gl() };
            gl.quad_gl.depth_test(true);
        }
        let editing = self.edit.as_ref().map(|e| e.obj);
        let gpu_on = self.gpu_begin(rv, mode);
        self.gpu_gc();
        let t_objs = std::time::Instant::now();
        let mut front_rigs = Vec::new();
        for (idx, o) in self.scene.objects.iter().enumerate() {
            if !o.visible {
                continue;
            }
            if let Some(a) = &o.armature {
                if !overlays {
                    continue;
                }
                if a.in_front {
                    front_rigs.push(idx);
                } else {
                    self.draw_bones(&mut batch, rv, idx, o);
                    batch.flush();
                }
                continue;
            }
            let m = o.matrix();
            let is_active = self.scene.active == Some(idx);
            let sel_col = if is_active { Theme::active() } else { Theme::sel() };
            let in_edit = overlays && editing == Some(idx);
            if let Some(em) = self.eval(o) {
                let need_wp = !gpu_on || mode == Shading::Wire || em.tris.is_empty() || (overlays && o.selected);
                let wp: Vec<Vec3> = if need_wp { em.pos.iter().map(|p| m.transform_point3(*p)).collect() } else { Vec::new() };
                let gpu_done = mode != Shading::Wire && !em.tris.is_empty() && gpu_on && {
                    let texd = self.object_texture(o, &em);
                    batch.flush();
                    self.gpu_draw(o, &em, m, mode, texd.as_ref(), self.skin_source(o).is_none())
                };
                if gpu_done {
                    if overlays && o.selected && !in_edit && !self.in_brush_mode() {
                        self.draw_outline(&mut batch, rv, &em, &wp, sel_col);
                    }
                } else if mode != Shading::Wire && !em.tris.is_empty() {
                    let nm = Mat3::from_mat4(m.inverse().transpose());
                    let wn: Vec<Vec3> = if o.smooth { em.vnormals.iter().map(|n| (nm * *n).normalize_or_zero()).collect() } else { Vec::new() };
                    let texd = self.object_texture(o, &em);
                    if let Some((tex, _)) = &texd {
                        batch.flush();
                        batch.texture = Some(tex.clone());
                    }
                    let base = if texd.is_some() { WHITE } else { o.color };
                    for (ti, t) in em.tris.iter().enumerate() {
                        let p = [wp[t[0] as usize], wp[t[1] as usize], wp[t[2] as usize]];
                        let fnrm = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
                        if o.smooth || mode == Shading::Material || texd.is_some() {
                            let cs = [0, 1, 2].map(|k| {
                                let n = if o.smooth { wn[t[k] as usize] } else { fnrm };
                                self.shade_obj(o, base, n, p[k], rv, mode)
                            });
                            match &texd {
                                Some((_, uv)) => {
                                    let c = em.tri_corners[ti];
                                    batch.tri_uv(p, [c[0], c[1], c[2]].map(|i| Vec2::from_array(uv[i as usize])), cs);
                                }
                                None => batch.tri3(p, cs),
                            }
                        } else {
                            let c = (p[0] + p[1] + p[2]) / 3.0;
                            batch.tri(p[0], p[1], p[2], self.shade_obj(o, base, fnrm, c, rv, mode));
                        }
                    }
                    batch.flush();
                    batch.texture = None;
                    if overlays && o.selected && !in_edit && !self.in_brush_mode() {
                        self.draw_outline(&mut batch, rv, &em, &wp, sel_col);
                    }
                }
                if mode == Shading::Wire || em.tris.is_empty() {
                    let col = if o.selected && overlays && !in_edit { sel_col } else if mode == Shading::Wire { hex(0x101010) } else { hex(0x202020) };
                    let edges: Vec<(Vec3, Vec3)> = em.edges.iter().map(|e| (wp[e[0] as usize], wp[e[1] as usize])).collect();
                    if o.selected && !in_edit {
                        self.ribbons(&mut batch, rv, &edges, 1.6, col);
                        batch.flush();
                    } else {
                        for (a, b) in edges {
                            draw_line_3d(a, b, col);
                        }
                    }
                }
                if in_edit {
                    self.draw_edit_3d(rv, &mut batch, o);
                }
            } else if overlays {
                // Character rig joints ("R6 Rig/Head") only show when selected: the body parts are what you see.
                if o.kind == Kind::Empty && !o.selected && o.parent.is_some() && o.name.contains('/') {
                    continue;
                }
                let col = if o.selected { sel_col } else { Color::new(0.0, 0.0, 0.0, 0.9) };
                // (armatures are drawn separately)
                let edges: Vec<(Vec3, Vec3)> = wire_shape(o.kind).iter().map(|(a, b)| (m.transform_point3(*a), m.transform_point3(*b))).collect();
                self.ribbons(&mut batch, rv, &edges, if o.selected { 1.6 } else { 1.2 }, col);
                batch.flush();
                if o.kind == Kind::Light {
                    // Line down to the floor like Blender.
                    draw_line_3d(o.pos, vec3(o.pos.x, o.pos.y, 0.0), Color::new(0.0, 0.0, 0.0, 0.5));
                }
            }
        }
        batch.flush();
        perf_log("objs", t_objs.elapsed().as_secs_f64());
        if plate {
            // Baseplate: the grid is painted on its top, hidden behind parts on it.
            self.draw_grid(true);
        }
        if self.game.is_some() {
            self.draw_players(&mut batch, rv);
        }
        self.fx.draw3d(rv);
        if !front_rigs.is_empty() {
            // "In Front": bones show through meshes (each draws its own front faces only).
            let gl = unsafe { get_internal_gl() };
            gl.quad_gl.depth_test(false);
            for idx in front_rigs {
                self.draw_bones(&mut batch, rv, idx, &self.scene.objects[idx]);
                batch.flush();
            }
            let gl = unsafe { get_internal_gl() };
            gl.quad_gl.depth_test(true);
        }
        set_default_camera();
    }

    /// Blender-style selection outline: silhouette edges of the mesh.
    fn draw_outline(&self, batch: &mut Batch, rv: &RenderView, em: &EvalMesh, wp: &[Vec3], sel_col: Color) {
        // Silhouette outline like Blender's selection outline.
        let facing: Vec<bool> = em
            .tris
            .iter()
            .map(|t| {
                let (a, b, c) = (wp[t[0] as usize], wp[t[1] as usize], wp[t[2] as usize]);
                (b - a).cross(c - a).dot(-rv.view_dir_at(a)) > 0.0
            })
            .collect();
        let mut edges = Vec::new();
        for (a, b, t1, t2) in &em.adj {
            let sil = match t2 {
                None => true,
                Some(t2) => facing[*t1 as usize] != facing[*t2 as usize],
            };
            if sil {
                edges.push((wp[*a as usize], wp[*b as usize]));
            }
        }
        // Loose edges always show.
        if em.tris.is_empty() {
            edges.extend(em.edges.iter().map(|e| (wp[e[0] as usize], wp[e[1] as usize])));
        }
        self.ribbons(batch, rv, &edges, 2.0, sel_col);
        batch.flush();
    }

    /// Thick, camera-facing lines (macroquad 3D lines are 1px).
    pub fn ribbons(&self, batch: &mut Batch, rv: &RenderView, edges: &[(Vec3, Vec3)], width_px: f32, col: Color) {
        let w = width_px * 0.5 * self.s().clamp(1.0, 2.0);
        for (a, b) in edges {
            let mid = (*a + *b) * 0.5;
            let vd = rv.view_dir_at(mid);
            let side = (*b - *a).cross(vd).normalize_or_zero();
            let wa = rv.wpp(*a) * w;
            let wb = rv.wpp(*b) * w;
            let pa = -rv.view_dir_at(*a) * rv.wpp(*a) * 3.0;
            let pb = -rv.view_dir_at(*b) * rv.wpp(*b) * 3.0;
            batch.quad(*a + pa - side * wa, *b + pb - side * wb, *b + pb + side * wb, *a + pa + side * wa, col);
        }
    }

    /// True when the scene has a visible, locked baseplate at the floor (the startup scene).
    pub fn has_baseplate(&self) -> bool {
        self.scene.objects.iter().any(|o| o.locked && o.visible && o.name.starts_with("Baseplate") && (o.pos.z + o.scale.z).abs() < 0.05)
    }

    fn draw_grid(&self, on_plate: bool) {
        let dist = if self.view.cam_view { 20.0 } else { self.view.dist };
        let ext = (dist * 2.5).clamp(12.0, 400.0);
        let mut step = if ext > 120.0 { 10.0 } else { 1.0 };
        if on_plate {
            // Roblox-style 2 m tiles, only over the plate.
            // Fewer, fainter lines far away so the plate doesn't shimmer.
            step = if dist > 60.0 { 8.0 } else if dist > 30.0 { 4.0 } else { 2.0 };
        }
        let n = (ext / step).ceil() as i32;
        let c = if self.view.cam_view { Vec3::ZERO } else { self.view.target };
        let cx = (c.x / step).round() * step;
        let cy = (c.y / step).round() * step;
        let top_view = self.view.ortho && self.view.pitch.abs() > 89.0;
        let side_view = self.view.ortho && self.view.pitch.abs() < 0.5 && self.view.axis_name.is_some();
        let g = if on_plate { Color::new(0.47, 0.46, 0.48, 1.0) } else { Theme::grid() };
        let z = if on_plate { 0.004 } else { 0.0 };
        for i in -n..=n {
            let x = cx + i as f32 * step;
            let y = cy + i as f32 * step;
            if on_plate {
                let h = crate::scene::BASEPLATE_HALF;
                let (y0, y1) = ((cy - ext).max(-h), (cy + ext).min(h));
                let (x0, x1) = ((cx - ext).max(-h), (cx + ext).min(h));
                // Lines fade out with distance from the view's centre (no shimmer far away).
                let seg = |a: Vec3, b: Vec3| {
                    let n = 10;
                    for k in 0..n {
                        let p0 = a.lerp(b, k as f32 / n as f32);
                        let p1 = a.lerp(b, (k + 1) as f32 / n as f32);
                        let d = ((p0 + p1) * 0.5 - vec3(c.x, c.y, 0.0)).length() / ext;
                        let f = (1.0 - d * d).clamp(0.0, 1.0);
                        if f > 0.02 {
                            draw_line_3d(p0, p1, Color::new(g.r, g.g, g.b, f));
                        }
                    }
                };
                if x.abs() <= h && y0 < y1 {
                    seg(vec3(x, y0, z), vec3(x, y1, z));
                }
                if y.abs() <= h && x0 < x1 {
                    seg(vec3(x0, y, z), vec3(x1, y, z));
                }
                continue;
            }
            let major = !top_view && ((x / step).round() as i32) % 10 == 0;
            let col_x = if x.abs() < 1e-4 { with_alpha(Theme::y(), 0.9) } else if major { lighten(g, 0.05) } else { g };
            draw_line_3d(vec3(x, cy - ext, 0.0), vec3(x, cy + ext, 0.0), col_x);
            let col_y = if y.abs() < 1e-4 { with_alpha(Theme::x(), 0.9) } else { g };
            draw_line_3d(vec3(cx - ext, y, 0.0), vec3(cx + ext, y, 0.0), col_y);
        }
        // Z axis is hidden by default in Blender; show it only in side views.
        if side_view {
            draw_line_3d(vec3(0.0, 0.0, -ext), vec3(0.0, 0.0, ext), with_alpha(Theme::z(), 0.9));
        }
    }
}

pub fn ray_tri(o: Vec3, d: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<f32> {
    let e1 = b - a;
    let e2 = c - a;
    let p = d.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-9 {
        return None;
    }
    let inv = 1.0 / det;
    let t0 = o - a;
    let u = t0.dot(p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = t0.cross(e1);
    let v = d.dot(q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(q) * inv;
    if t > 1e-4 {
        Some(t)
    } else {
        None
    }
}

pub fn seg_dist(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let t = if ab.length_squared() < 1e-6 { 0.0 } else { ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0) };
    (a + ab * t - p).length()
}
