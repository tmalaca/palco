// no black console window behind the app on Windows
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::path::PathBuf;

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args_os().map(|a| a.to_string_lossy().into_owned()).collect();
    let mut files: Vec<PathBuf> = Vec::new();
    let mut screenshot: Option<PathBuf> = None;
    let mut open: Option<String> = None;
    let mut size: Option<[f32; 2]> = None;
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
                        size = Some([w, h]);
                    }
                }
                i += 1;
            }
            // the app icon as a PNG (for the packages): `--icon out.png [size]`;
            // `--icon out.png size front` writes the front layer of the Android icon
            "--icon" if i + 1 < args.len() => {
                let n: u32 = args.get(i + 2).and_then(|s| s.parse().ok()).unwrap_or(256);
                let front = args.get(i + 3).is_some_and(|a| a == "front");
                let rgba = if front { palco::theme::icon_art(n, 404.0) } else { palco::theme::app_icon(n) };
                let img = image::RgbaImage::from_raw(n, n, rgba).expect("icon");
                if let Err(e) = img.save(&args[i + 1]) {
                    eprintln!("{e}");
                }
                return Ok(());
            }
            // the browser window for sites that only answer a browser
            #[cfg(windows)]
            "--web-page" if i + 2 < args.len() => palco::webwindow::run(&args[i + 1], &args[i + 2]),
            // Studio without the window: `--analyse song.mp3 [models folder] [language]`
            // prints the chord chart (for checks and scripts)
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            "--analyse" if i + 1 < args.len() => {
                let models = args.get(i + 2).map(PathBuf::from).unwrap_or_else(|| palco::studio_engine::models_dir(&dirs::data_dir().unwrap_or_default().join("Palco")));
                let opts = palco::studio_engine::Options { models, language: args.get(i + 3).cloned(), band_out: None, lyrics_known: std::env::var_os("PALCO_LYRICS_KNOWN").is_some() };
                let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                let rx = palco::studio_engine::start(PathBuf::from(&args[i + 1]), opts, cancel);
                let t = std::time::Instant::now();
                while let Ok(m) = rx.recv() {
                    match m {
                        palco::studio_engine::Msg::Step(s, f) => eprint!("\r{:>3.0}% {s}            ", f * 100.0),
                        palco::studio_engine::Msg::Card(c) => eprintln!("\ron: {}", c.as_deref().unwrap_or("processor")),
                        palco::studio_engine::Msg::Done(r) => match *r {
                            Ok(a) => {
                                eprintln!("\n{:.0} s; tempo {} meter {} key {} chorus found {}", t.elapsed().as_secs_f32(), a.tempo, a.meter, palco::studio::key_name(a.key), a.chorus_found);
                                for s in &a.sections {
                                    eprintln!("{:>6.1}–{:>6.1} {}", s.start, s.end, s.part.name());
                                }
                                println!("{}", palco::studio::chart(&a, "?", "", |p| p.name().to_string()));
                            }
                            Err(e) => eprintln!("\nerro: {e}"),
                        },
                    }
                }
                palco::studio_engine::leave();
                return Ok(());
            }
            // files to open: double-clicked, "open with", or written after the name
            f if !f.starts_with("--") => {
                let p = std::path::absolute(f).unwrap_or_else(|_| PathBuf::from(f));
                if p.is_file() {
                    files.push(p);
                }
            }
            _ => {}
        }
        i += 1;
    }

    // PALCO_DATA=folder: another library, for checks that must not touch the person's own
    let data_dir = std::env::var_os("PALCO_DATA").map(PathBuf::from).or_else(|| dirs::data_dir().map(|d| d.join("Palco")));
    // one Palco at a time: a second one hands its files to the one open, and closes
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let _only = match (&screenshot, &data_dir) {
        (None, Some(d)) => match palco::single::claim(d, &files) {
            Some(o) => Some(o),
            None => return Ok(()),
        },
        _ => None,
    };
    let fixed = screenshot.is_some() || size.is_some();
    // checks draw a phone-sized window; on a computer the app opens wide
    let size = size.unwrap_or(if screenshot.is_some() { [430.0, 900.0] } else { [1280.0, 820.0] });
    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_title("Palco")
        .with_app_id("palco")
        .with_icon(std::sync::Arc::new(eframe::egui::IconData { rgba: palco::theme::app_icon(128), width: 128, height: 128 }))
        .with_inner_size(size)
        .with_min_inner_size([320.0, 480.0]);
    if screenshot.is_some() {
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(eframe::egui::WindowLevel::AlwaysOnBottom);
        }
    }

    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions {
        viewport,
        // next time the window opens with the size and place it had
        persist_window: !fixed,
        persistence_path: (!fixed).then(|| data_dir.as_ref().map(|d| d.join("janela.ron"))).flatten(),
        ..Default::default()
    };
    #[cfg(target_os = "macos")]
    if screenshot.is_some() {
        options.event_loop_builder = Some(Box::new(|b| {
            use winit::platform::macos::EventLoopBuilderExtMacOS;
            b.with_activate_ignoring_other_apps(false);
        }));
    }

    let r = palco::run(options, palco::Launch { data_dir, screenshot, open, files });
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    if r.is_ok() {
        palco::studio_engine::leave();
    }
    r
}
