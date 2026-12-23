#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
use std::path::PathBuf;

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let mut screenshot: Option<PathBuf> = None;
    let mut open: Option<String> = None;
    let mut size = [430.0_f32, 900.0];
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--screenshot" if i + 1 < args.len() => {
                screenshot = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            "--open" if i + 1 < args.len() => {
                open = Some(args[i + 1].clone());
                i += 1;
            }
            "--size" if i + 1 < args.len() => {
                if let Some((w, h)) = args[i + 1].split_once('x') {
                    if let (Ok(w), Ok(h)) = (w.parse(), h.parse()) {
                        size = [w, h];
                    }
                }
                i += 1;
            }
            _ => {}
        }
        i += 1;
    }

    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_title("Palco")
        .with_inner_size(size)
        .with_min_inner_size([320.0, 480.0]);
    if let Ok(logo) = image::load_from_memory(include_bytes!("../site/icon.png")) {
        let icon=logo.thumbnail(128,128).to_rgba8();
        viewport=viewport.with_icon(eframe::egui::IconData{width:icon.width(),height:icon.height(),rgba:icon.into_raw()});
    }
    if screenshot.is_some() {
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(eframe::egui::WindowLevel::AlwaysOnBottom);
        }
    }

    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions { viewport, ..Default::default() };
    #[cfg(target_os = "macos")]
    if screenshot.is_some() {
        options.event_loop_builder = Some(Box::new(|b| {
            use winit::platform::macos::EventLoopBuilderExtMacOS;
            b.with_activate_ignoring_other_apps(false);
        }));
    }

    let data_dir = dirs::data_dir().map(|d| d.join("com.tmalaca.palco"));
    palco::run(options, palco::Launch { data_dir, export_dir: None, login_file: None, screenshot, open })
}
