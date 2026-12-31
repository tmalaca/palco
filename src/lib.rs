//! Palco — a songbook for musicians (chord charts, sets, transpose, capo,
//! metronome, autoscroll). The same code runs on desktop and Android
//! (see README.md for phone builds).

mod above;
pub mod anim;
pub mod app;
pub mod audio;
pub mod chordpro;
pub mod chords;
pub mod cloud;
pub mod ime;
pub mod library;
pub mod light;
pub mod login;
mod motion;
pub mod names;
pub mod lyrics;
pub mod lyricsites;
pub mod overlyrics;
pub mod pages;
pub mod drums;
mod examples;
pub mod flow;
pub mod formats;
pub mod groups;
mod header;
pub mod i18n;
pub mod importer;
mod intake;
pub mod pdfout;
pub mod pdftext;
pub mod lan;
pub mod looptrack;
pub mod studio;
#[cfg(feature = "studio")]
pub mod studio_engine;
pub mod pedal;
pub mod player;
pub mod sheet;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod single;
pub mod song;
pub mod tab;
pub mod storage;
pub mod sync;
pub mod theme;
pub mod tone;
pub mod webimport;
#[cfg(windows)]
pub mod webwindow;
pub mod widgets;

use std::path::PathBuf;

pub struct Launch {
    pub data_dir: Option<PathBuf>,
    /// Where backups and exports go; none = "Palco" in the person's documents.
    pub export_dir: Option<PathBuf>,
    /// Where the cloud login is kept, apart from the library; none = with it.
    pub login_file: Option<PathBuf>,
    pub screenshot: Option<PathBuf>,
    /// Open a screen at start (songs, sets, style, playback, ...) — for checks.
    pub open: Option<String>,
    /// Files to open at start (double-clicked, or "open with").
    pub files: Vec<PathBuf>,
    /// Why nobody can tell whether another Palco is writing the library: open it, save nothing.
    pub unlocked: Option<String>,
}

#[cfg(target_os = "android")]
static ANDROID_APP: std::sync::OnceLock<winit::platform::android::activity::AndroidApp> = std::sync::OnceLock::new();

#[cfg(target_os = "android")]
pub(crate) fn android_app() -> Option<&'static winit::platform::android::activity::AndroidApp> {
    ANDROID_APP.get()
}

/// Space (in pixels: left, top, right, bottom) taken by the system bars — status bar,
/// navigation bar or a tablet's taskbar — so the app's own bars are not hidden under them.
/// Always zero on desktop.
pub fn system_insets_px() -> [f32; 4] {
    #[cfg(target_os = "android")]
    if let Some(app) = ANDROID_APP.get() {
        if let Some(w) = app.native_window() {
            let (ww, wh) = (w.width(), w.height());
            let r = app.content_rect();
            if r.right > r.left && r.bottom > r.top {
                return [
                    r.left.max(0) as f32,
                    r.top.max(0) as f32,
                    (ww - r.right).max(0) as f32,
                    (wh - r.bottom).max(0) as f32,
                ];
            }
        }
    }
    [0.0; 4]
}

pub fn run(options: eframe::NativeOptions, launch: Launch) -> eframe::Result<()> {
    eframe::run_native(
        "Palco",
        options,
        Box::new(move |cc| Ok(Box::new(app::PalcoApp::new(cc, launch)))),
    )
}

/// Write one line to the Android system log (visible with `adb logcat -s Palco`).
#[cfg(target_os = "android")]
fn android_log(msg: &str) {
    use std::ffi::CString;
    extern "C" {
        fn __android_log_write(prio: i32, tag: *const std::os::raw::c_char, text: *const std::os::raw::c_char) -> i32;
    }
    let tag = CString::new("Palco").unwrap();
    let text = CString::new(msg.replace('\0', " ")).unwrap_or_default();
    // 6 = ANDROID_LOG_ERROR
    unsafe {
        __android_log_write(6, tag.as_ptr(), text.as_ptr());
    }
}

/// End the process, without the farewells of threads still drawing.
#[cfg(target_os = "android")]
fn leave(why: &str) -> ! {
    extern "C" {
        fn _exit(code: i32) -> !;
    }
    android_log(&format!("Palco leaves: {why}"));
    unsafe { _exit(0) }
}

#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(android: winit::platform::android::activity::AndroidApp) {
    // beside "files", in the folder Android never puts in its automatic backup (getNoBackupFilesDir)
    let login_file = android.internal_data_path().and_then(|d| Some(d.parent()?.join("no_backup/login.json")));
    let data_dir = android.internal_data_path().or_else(|| android.external_data_path());
    // Any crash is written to the system log and to last-error.txt in the app's folder.
    let crash_file = data_dir.as_ref().map(|d| d.join("last-error.txt"));
    std::panic::set_hook(Box::new(move |info| {
        let msg = format!("Palco crashed: {info}");
        android_log(&msg);
        if let Some(f) = &crash_file {
            let _ = std::fs::write(f, &msg);
        }
    }));
    android_log("Palco starting");
    let _ = ANDROID_APP.set(android.clone());
    ime::leave_when_destroyed(android.clone());
    // eframe 0.31 needs the Android app handle in `android_app`; without it it refuses to
    // start ("NativeOptions is missing required android_app") and the app closes at once.
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        android_app: Some(android),
        ..Default::default()
    };
    if let Err(e) = run(options, Launch { data_dir, export_dir: None, login_file, screenshot: None, open: None, files: Vec::new(), unlocked: None }) {
        android_log(&format!("Palco could not start: {e}"));
    }
    // the event loop cannot be made twice in one process: the next start needs a new one
    leave("the window was closed");
}
pub mod concert;
pub mod invite;
