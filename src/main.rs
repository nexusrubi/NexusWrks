//! Zalinius — a Blender-style 3D creation app for phones, tablets and desktops.

mod anim;
mod app;
mod clip;
mod crash;
mod edit;
mod files;
mod fx;
mod account;
mod device;
mod game;
mod game_ui;
mod mcp_game;
mod net;
mod wslink;
mod script;
mod team_ui;
mod gfx;
mod mcp;
mod hosted;
mod rublender;
mod mcp_physics;
mod mesh;
mod modeling;
mod csg;
mod obj_tools;
mod background;
mod uicreator;
mod uicreator_ui;
mod share;
mod shapes;
mod aioutput;
mod animator;
mod buildtips;
mod videoref;
mod aitools;
mod blueprints;
mod mcp_build;
mod gpu;
mod image_import;
mod meshgen;
mod model_import;
mod toolbox;
mod phone_ui;
mod r6;
mod rbx_export;
mod panels;
mod pathtrace;
mod physics;
mod physics_ui;
mod scene;
mod sculpt;
mod sfx;
mod rig;

use macroquad::prelude::*;
use miniquad::conf::Icon;

/// On Android and iOS the whole app runs on a thread miniquad spawns, which Rust gives a
/// 2 MB stack (desktop main threads get 8 MB): deep work on big scenes overflowed it and
/// the app vanished without an error. This runs when the program is loaded, before that
/// thread exists, so every thread gets 16 MB (reserved address space; only what is used
/// costs memory).
#[cfg(any(target_os = "android", target_os = "ios"))]
#[used]
#[cfg_attr(target_os = "android", link_section = ".init_array")]
#[cfg_attr(target_os = "ios", link_section = "__DATA,__mod_init_func")]
static BIG_STACKS: extern "C" fn() = {
    extern "C" fn set() {
        if std::env::var_os("RUST_MIN_STACK").is_none() {
            #[allow(unused_unsafe)]
            unsafe {
                std::env::set_var("RUST_MIN_STACK", "16777216");
            }
        }
    }
    set
};

fn window_conf() -> Conf {
    let mut icon = Icon::miniquad_logo();
    icon.small.copy_from_slice(include_bytes!("../assets/icon16.rgba"));
    icon.medium.copy_from_slice(include_bytes!("../assets/icon32.rgba"));
    icon.big.copy_from_slice(include_bytes!("../assets/icon64.rgba"));
    // NEXUS_WINDOW=WxH previews a phone-sized window on desktop.
    let (ww, wh) = std::env::var("NEXUS_WINDOW")
        .ok()
        .and_then(|v| v.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))))
        .unwrap_or((1280, 760));
    Conf {
        window_title: "Zalinius".to_owned(),
        window_width: ww,
        window_height: wh,
        high_dpi: true,
        // Phones draw at full Retina resolution: 4x anti-aliasing there costs most of the
        // GPU time and held them to about 30 FPS (and can fail on some Android GPUs).
        sample_count: if cfg!(any(target_os = "android", target_os = "ios")) { 1 } else { 4 },
        window_resizable: true,
        icon: Some(icon),
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    crash::install();
    // The app lives for the whole run; background.rs also reaches it while the
    // phone app is in the background (on this same thread, between frames).
    let app: &'static mut app::App = Box::leak(Box::new(app::App::new()));
    app.hosted.shared.lock().unwrap().load_tasks();
    app.sounds = Some(sfx::SoundBank::load().await);
    background::register(app);
    // Testing aid: while the file named by NEXUS_SIMULATE_BG exists, the app stops
    // drawing as a phone app in the background does (background.rs takes over).
    let simulate_bg = std::env::var("NEXUS_SIMULATE_BG").ok();
    loop {
        if simulate_bg.as_ref().map_or(false, |f| std::path::Path::new(f).exists()) {
            next_frame().await;
            continue;
        }
        let app = background::app();
        background::frame_begin();
        app.frame();
        background::frame_end();
        if app.quit {
            break;
        }
        next_frame().await;
    }
}
