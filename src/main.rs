//! NexusWorks — a Blender-style 3D creation app for phones, tablets and desktops.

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
mod share;
mod shapes;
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
        window_title: "NexusWorks".to_owned(),
        window_width: ww,
        window_height: wh,
        high_dpi: true,
        sample_count: 4,
        window_resizable: true,
        icon: Some(icon),
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    crash::install();
    let mut app = app::App::new();
    app.sounds = Some(sfx::SoundBank::load().await);
    loop {
        app.frame();
        if app.quit {
            break;
        }
        next_frame().await;
    }
}
