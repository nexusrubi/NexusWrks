//! NexusWorks — a Blender-style 3D creation app for phones, tablets and desktops.

mod anim;
mod app;
mod edit;
mod files;
mod gfx;
mod mcp;
mod mesh;
mod panels;
mod pathtrace;
mod scene;
mod sculpt;
mod rig;

use macroquad::prelude::*;
use miniquad::conf::Icon;

fn window_conf() -> Conf {
    let mut icon = Icon::miniquad_logo();
    icon.small.copy_from_slice(include_bytes!("../assets/icon16.rgba"));
    icon.medium.copy_from_slice(include_bytes!("../assets/icon32.rgba"));
    icon.big.copy_from_slice(include_bytes!("../assets/icon64.rgba"));
    Conf {
        window_title: "NexusWorks".to_owned(),
        window_width: 1280,
        window_height: 760,
        high_dpi: true,
        sample_count: 4,
        window_resizable: true,
        icon: Some(icon),
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let mut app = app::App::new();
    loop {
        app.frame();
        if app.quit {
            break;
        }
        next_frame().await;
    }
}
