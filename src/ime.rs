//! Typing on Android with the system keyboard.
//!
//! A native activity only gets plain key codes from the on-screen keyboard,
//! so letters such as "ç", "ã" or "é" never arrive. `android/Ime.java`
//! (compiled to `android/palco-ime.dex` by `android/build-dex.sh`) puts an
//! invisible one-pixel text box on the screen that takes the keyboard; each
//! change in it comes back here as typed text or a delete/enter key and is
//! handed to the text field being edited. On a computer this does nothing.

use eframe::egui;

#[cfg(target_os = "android")]
mod imp {
    use eframe::egui::{self, Event, Key, Modifiers};
    use super::NoPage;
    use jni::objects::{GlobalRef, JClass, JObject, JString, JValue};
    use jni::sys::{jint, jlong};
    use std::collections::HashMap;
    use std::sync::mpsc::{channel, Sender};
    use jni::{JNIEnv, JavaVM, NativeMethod};
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Mutex, OnceLock};

    static DEX: &[u8] = include_bytes!("../android/palco-ime.dex");

    struct Bridge {
        vm: JavaVM,
        class: GlobalRef,
        web: GlobalRef,
        files: GlobalRef,
        midi: GlobalRef,
        life: GlobalRef,
        activity: GlobalRef,
    }

    static FILE_EVENTS: Mutex<Vec<super::FileEvent>> = Mutex::new(Vec::new());
    static MIDI_IN: Mutex<Vec<Vec<u8>>> = Mutex::new(Vec::new());

    fn file_event(e: super::FileEvent) {
        if let Ok(mut q) = FILE_EVENTS.lock() {
            q.push(e);
        }
        if let Some(c) = CTX.get() {
            c.request_repaint();
        }
    }

    extern "system" fn on_picked(mut env: JNIEnv, _class: JClass, token: jlong, paths: JString) {
        let s: String = env.get_string(&paths).map(|s| s.into()).unwrap_or_default();
        let list = s.lines().filter(|l| !l.is_empty()).map(std::path::PathBuf::from).collect();
        file_event(super::FileEvent::Picked(token, list));
    }

    extern "system" fn on_saved(_env: JNIEnv, _class: JClass, token: jlong, ok: jni::sys::jboolean) {
        file_event(super::FileEvent::Saved(token, ok != 0));
    }

    extern "system" fn on_midi(env: JNIEnv, _class: JClass, data: jni::objects::JByteArray) {
        if let Ok(v) = env.convert_byte_array(&data) {
            if let Ok(mut q) = MIDI_IN.lock() {
                q.push(v);
            }
            if let Some(c) = CTX.get() {
                c.request_repaint();
            }
        }
    }

    /// Pages being loaded in the invisible browser, by request number.
    static PAGES: Mutex<Option<HashMap<i64, Sender<String>>>> = Mutex::new(None);
    static NEXT_TOKEN: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(1);

    extern "system" fn on_page(mut env: JNIEnv, _class: JClass, token: jlong, json: JString) {
        let Ok(s) = env.get_string(&json) else { return };
        let s: String = s.into();
        // evaluateJavascript hands back a JSON string literal
        let html = serde_json::from_str::<String>(&s).unwrap_or(s);
        if let Ok(pages) = PAGES.lock() {
            if let Some(tx) = pages.as_ref().and_then(|m| m.get(&token)) {
                let _ = tx.send(html);
            }
        }
    }

    static BRIDGE: OnceLock<Option<Bridge>> = OnceLock::new();
    static PENDING: Mutex<Vec<Event>> = Mutex::new(Vec::new());
    static CTX: OnceLock<egui::Context> = OnceLock::new();

    fn push(ev: Event) {
        if let Ok(mut q) = PENDING.lock() {
            q.push(ev);
        }
        if let Some(c) = CTX.get() {
            c.request_repaint();
        }
    }

    fn key(k: Key) -> Event {
        Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }
    }

    extern "system" fn on_text(mut env: JNIEnv, _class: JClass, text: JString) {
        let Ok(s) = env.get_string(&text) else { return };
        let s: String = s.into();
        for (i, part) in s.split('\n').enumerate() {
            if i > 0 {
                push(key(Key::Enter));
            }
            if !part.is_empty() {
                push(Event::Text(part.to_string()));
            }
        }
    }

    extern "system" fn on_key(_env: JNIEnv, _class: JClass, code: jint) {
        match code {
            67 => push(key(Key::Backspace)),
            66 => push(key(Key::Enter)),
            4 => {
                BACK.fetch_add(1, Ordering::Relaxed);
                if let Some(c) = CTX.get() {
                    c.request_repaint();
                }
            }
            // the system bars moved: draw again around them
            0 => {
                if let Some(c) = CTX.get() {
                    c.request_repaint();
                }
            }
            _ => {}
        }
    }

    /// Presses of the Back button not handled yet.
    static BACK: AtomicU32 = AtomicU32::new(0);

    pub fn take_back() -> bool {
        BACK.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1)).is_ok()
    }

    pub fn go_home() {
        let Some(Some(b)) = BRIDGE.get() else { return };
        life(b, "home");
    }

    fn life(b: &Bridge, method: &str) {
        let Ok(mut env) = b.vm.attach_current_thread_permanently() else { return };
        let class: &JClass = b.life.as_obj().into();
        if env.call_static_method(class, method, "(Landroid/app/Activity;)V", &[JValue::Object(b.activity.as_obj())]).is_err() {
            let _ = env.exception_clear();
            crate::android_log(&format!("Palco: {method} failed"));
        }
    }

    /// Leave when Android destroys the activity (closed, or made again after a change of
    /// theme). winit does not pass that on, and Android would wait for it for ever, with the
    /// app frozen on the start screen. The next start is a new process.
    pub fn leave_when_destroyed(app: winit::platform::android::activity::AndroidApp) {
        std::thread::spawn(move || {
            let Ok(vm) = (unsafe { JavaVM::from_raw(app.vm_as_ptr() as *mut jni::sys::JavaVM) }) else { return };
            let Ok(mut env) = vm.attach_current_thread_permanently() else { return };
            let activity = unsafe { JObject::from_raw(app.activity_as_ptr() as jni::sys::jobject) };
            loop {
                std::thread::sleep(std::time::Duration::from_millis(500));
                match env.call_method(&activity, "isDestroyed", "()Z", &[]).and_then(|v| v.z()) {
                    Ok(false) => {}
                    Ok(true) => crate::leave("the activity was destroyed"),
                    Err(e) => {
                        let _ = env.exception_clear();
                        crate::android_log(&format!("Palco: isDestroyed failed: {e}"));
                        return;
                    }
                }
            }
        });
    }

    fn load(app: &winit::platform::android::activity::AndroidApp) -> jni::errors::Result<Bridge> {
        let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr() as *mut jni::sys::JavaVM)? };
        let mut env = vm.attach_current_thread_permanently()?;
        let activity = unsafe { JObject::from_raw(app.activity_as_ptr() as jni::sys::jobject) };
        // The dex must stay in memory while the class loader reads it.
        let bytes: &'static mut [u8] = Box::leak(DEX.to_vec().into_boxed_slice());
        let buffer = unsafe { env.new_direct_byte_buffer(bytes.as_mut_ptr(), bytes.len())? };
        let parent = env.call_method(&activity, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?.l()?;
        let loader = env.new_object(
            "dalvik/system/InMemoryDexClassLoader",
            "(Ljava/nio/ByteBuffer;Ljava/lang/ClassLoader;)V",
            &[JValue::Object(&buffer), JValue::Object(&parent)],
        )?;
        let name = env.new_string("org.palco.app.Ime")?;
        let class = env.call_method(&loader, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;", &[JValue::Object(&name)])?.l()?;
        let class = JClass::from(class);
        let wname = env.new_string("org.palco.app.Web")?;
        let web = env.call_method(&loader, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;", &[JValue::Object(&wname)])?.l()?;
        let web = JClass::from(web);
        env.register_native_methods(
            &web,
            &[NativeMethod { name: "onPage".into(), sig: "(JLjava/lang/String;)V".into(), fn_ptr: on_page as *mut std::ffi::c_void }],
        )?;
        let web = env.new_global_ref(&web)?;
        let fname = env.new_string("org.palco.app.Files")?;
        let files = JClass::from(env.call_method(&loader, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;", &[JValue::Object(&fname)])?.l()?);
        env.register_native_methods(
            &files,
            &[
                NativeMethod { name: "onPicked".into(), sig: "(JLjava/lang/String;)V".into(), fn_ptr: on_picked as *mut std::ffi::c_void },
                NativeMethod { name: "onSaved".into(), sig: "(JZ)V".into(), fn_ptr: on_saved as *mut std::ffi::c_void },
            ],
        )?;
        let files = env.new_global_ref(&files)?;
        let mname = env.new_string("org.palco.app.Midi")?;
        let midi = JClass::from(env.call_method(&loader, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;", &[JValue::Object(&mname)])?.l()?);
        env.register_native_methods(
            &midi,
            &[NativeMethod { name: "onMidi".into(), sig: "([B)V".into(), fn_ptr: on_midi as *mut std::ffi::c_void }],
        )?;
        let midi = env.new_global_ref(&midi)?;
        let lname = env.new_string("org.palco.app.Life")?;
        let life = JClass::from(env.call_method(&loader, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;", &[JValue::Object(&lname)])?.l()?);
        let life = env.new_global_ref(&life)?;
        env.register_native_methods(
            &class,
            &[
                NativeMethod { name: "onText".into(), sig: "(Ljava/lang/String;)V".into(), fn_ptr: on_text as *mut std::ffi::c_void },
                NativeMethod { name: "onKey".into(), sig: "(I)V".into(), fn_ptr: on_key as *mut std::ffi::c_void },
            ],
        )?;
        let class = env.new_global_ref(&class)?;
        let activity = env.new_global_ref(&activity)?;
        Ok(Bridge { vm, class, web, files, midi, life, activity })
    }

    pub fn invitation() -> Option<String> {
        let b=BRIDGE.get()?.as_ref()?;
        let mut env=b.vm.attach_current_thread_permanently().ok()?;
        let intent=env.call_method(b.activity.as_obj(),"getIntent","()Landroid/content/Intent;",&[]).ok()?.l().ok()?;
        if intent.is_null(){return None;}
        let data=env.call_method(intent,"getDataString","()Ljava/lang/String;",&[]).ok()?.l().ok()?;
        if data.is_null(){return None;}
        let text=JString::from(data);
        let value:String=env.get_string(&text).ok()?.into();
        crate::invite::address(&value).map(|addr|addr.to_string())
    }

    pub fn init(ctx: &egui::Context) {
        let _ = CTX.set(ctx.clone());
        BRIDGE.get_or_init(|| {
            let app = crate::android_app()?;
            match load(app) {
                Ok(b) => {
                    crate::android_log("Palco: keyboard bridge ready");
                    life(&b, "watch");
                    Some(b)
                }
                Err(e) => {
                    crate::android_log(&format!("Palco: keyboard bridge failed: {e}"));
                    None
                }
            }
        });
    }

    pub fn available() -> bool {
        matches!(BRIDGE.get(), Some(Some(_)))
    }

    fn call(method: &str) {
        let Some(Some(b)) = BRIDGE.get() else { return };
        let Ok(mut env) = b.vm.attach_current_thread_permanently() else { return };
        let class: &JClass = b.class.as_obj().into();
        if env.call_static_method(class, method, "(Landroid/app/Activity;)V", &[JValue::Object(b.activity.as_obj())]).is_err() {
            let _ = env.exception_clear();
            crate::android_log(&format!("Palco: keyboard bridge call {method} failed"));
        }
    }

    pub fn set_typing(on: bool) {
        call(if on { "show" } else { "hide" });
    }

    pub fn restart() {
        call("restart");
    }

    /// Load `url` in the invisible browser and return the page's HTML: the
    /// first page that `ready` accepts, else the last one seen.
    pub fn web_get(url: &str, ready: &dyn Fn(&str) -> bool, timeout: std::time::Duration) -> Result<String, NoPage> {
        let Some(Some(b)) = BRIDGE.get() else { return Err(NoPage::NoBrowser) };
        let token = NEXT_TOKEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let (tx, rx) = channel();
        PAGES.lock().map_err(|_| NoPage::NoBrowser)?.get_or_insert_with(HashMap::new).insert(token, tx);
        let started = (|| -> jni::errors::Result<()> {
            let mut env = b.vm.attach_current_thread_permanently()?;
            let class: &JClass = b.web.as_obj().into();
            let u = env.new_string(url)?;
            let r = env.call_static_method(class, "load", "(Landroid/app/Activity;JLjava/lang/String;)V", &[JValue::Object(b.activity.as_obj()), JValue::Long(token), JValue::Object(&u)]);
            if r.is_err() {
                let _ = env.exception_clear();
            }
            r.map(|_| ())
        })();
        let mut last = Err(if started.is_ok() { NoPage::NoAnswer } else { NoPage::Dead });
        if started.is_ok() {
            let end = std::time::Instant::now() + timeout;
            while let Some(left) = end.checked_duration_since(std::time::Instant::now()) {
                match rx.recv_timeout(left) {
                    Ok(html) if html.is_empty() => {}
                    // (see Web.java)
                    Ok(html) if html == "!dead" => {
                        last = Err(NoPage::Dead);
                        break;
                    }
                    Ok(html) => {
                        let done = ready(&html);
                        last = Ok(html);
                        if done {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        }
        if let Ok(mut p) = PAGES.lock() {
            if let Some(m) = p.as_mut() {
                m.remove(&token);
            }
        }
        // close the hidden browser
        if let Ok(mut env) = b.vm.attach_current_thread_permanently() {
            let class: &JClass = b.web.as_obj().into();
            if env.call_static_method(class, "finish", "(J)V", &[JValue::Long(token)]).is_err() {
                let _ = env.exception_clear();
            }
        }
        last
    }

    /// Call a static method of one of the helper classes inside its own
    /// local-reference frame; `out` reads the answer before the frame closes.
    fn call_static<R>(
        which: fn(&Bridge) -> &GlobalRef,
        method: &str,
        sig: &str,
        args: &dyn Fn(&mut JNIEnv, &JObject) -> jni::errors::Result<Vec<jni::objects::JValueOwned<'static>>>,
        out: &dyn Fn(&mut JNIEnv, jni::objects::JValueOwned) -> Option<R>,
    ) -> Option<R> {
        let Some(Some(b)) = BRIDGE.get() else { return None };
        let mut env = b.vm.attach_current_thread_permanently().ok()?;
        env.push_local_frame(16).ok()?;
        let class: &JClass = which(b).as_obj().into();
        let result = (|| {
            let owned = args(&mut env, b.activity.as_obj()).ok()?;
            let vals: Vec<JValue> = owned.iter().map(|v| v.borrow()).collect();
            match env.call_static_method(class, method, sig, &vals) {
                Ok(v) => out(&mut env, v),
                Err(e) => {
                    let _ = env.exception_clear();
                    crate::android_log(&format!("Palco: {method} failed: {e}"));
                    None
                }
            }
        })();
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
        }
        unsafe {
            let _ = env.pop_local_frame(&JObject::null());
        }
        result
    }

    fn done(_env: &mut JNIEnv, _v: jni::objects::JValueOwned) -> Option<()> {
        Some(())
    }

    fn act(env: &mut JNIEnv, a: &JObject) -> jni::errors::Result<jni::objects::JValueOwned<'static>> {
        Ok(jni::objects::JValueOwned::Object(unsafe { JObject::from_raw(env.new_local_ref(a)?.into_raw()) }))
    }

    fn jstr(env: &mut JNIEnv, s: &str) -> jni::errors::Result<jni::objects::JValueOwned<'static>> {
        let j = env.new_string(s)?;
        Ok(jni::objects::JValueOwned::Object(unsafe { JObject::from_raw(j.into_raw()) }))
    }

    pub fn pick(token: i64, mimes: &str, many: bool) -> bool {
        call_static(|b| &b.files, "pick", "(Landroid/app/Activity;JLjava/lang/String;Z)V", &|env, a| {
            Ok(vec![act(env, a)?, jni::objects::JValueOwned::Long(token), jstr(env, mimes)?, jni::objects::JValueOwned::Bool(many as u8)])
        }, &done)
        .is_some()
    }

    pub fn save(token: i64, src: &str, name: &str, mime: &str) -> bool {
        call_static(|b| &b.files, "save", "(Landroid/app/Activity;JLjava/lang/String;Ljava/lang/String;Ljava/lang/String;)V", &|env, a| {
            Ok(vec![act(env, a)?, jni::objects::JValueOwned::Long(token), jstr(env, src)?, jstr(env, name)?, jstr(env, mime)?])
        }, &done)
        .is_some()
    }

    pub fn place(token: i64, name: &str, mime: &str) -> bool {
        call_static(|b| &b.files, "place", "(Landroid/app/Activity;JLjava/lang/String;Ljava/lang/String;)V", &|env, a| {
            Ok(vec![act(env, a)?, jni::objects::JValueOwned::Long(token), jstr(env, name)?, jstr(env, mime)?])
        }, &done)
        .is_some()
    }

    pub fn rewrite(token: i64, src: &str, uri: &str) -> bool {
        call_static(|b| &b.files, "rewrite", "(Landroid/app/Activity;JLjava/lang/String;Ljava/lang/String;)V", &|env, a| {
            Ok(vec![act(env, a)?, jni::objects::JValueOwned::Long(token), jstr(env, src)?, jstr(env, uri)?])
        }, &done)
        .is_some()
    }

    pub fn share_text(subject: &str, text: &str) -> bool {
        call_static(|b| &b.files, "shareText", "(Landroid/app/Activity;Ljava/lang/String;Ljava/lang/String;)V", &|env, a| {
            Ok(vec![act(env, a)?, jstr(env, subject)?, jstr(env, text)?])
        }, &done)
        .is_some()
    }

    pub fn keep_awake(on: bool) {
        use winit::platform::android::activity::WindowManagerFlags as Flags;
        let Some(app) = crate::android_app() else { return };
        let (add, remove) = if on { (Flags::KEEP_SCREEN_ON, Flags::empty()) } else { (Flags::empty(), Flags::KEEP_SCREEN_ON) };
        app.set_window_flags(add, remove);
    }

    pub fn battery() -> Option<u8> {
        call_static(|b| &b.files, "battery", "(Landroid/app/Activity;)I", &|env, a| Ok(vec![act(env, a)?]), &|_, v| v.i().ok())
            .filter(|v| (0..=100).contains(v))
            .map(|v| v as u8)
    }

    pub fn ask_mic() -> bool {
        call_static(|b| &b.files, "askMic", "(Landroid/app/Activity;)Z", &|env, a| Ok(vec![act(env, a)?]), &|_, v| v.z().ok()).unwrap_or(false)
    }

    pub fn open_url(url: &str) -> bool {
        call_static(|b| &b.files, "openUrl", "(Landroid/app/Activity;Ljava/lang/String;)V", &|env, a| Ok(vec![act(env, a)?, jstr(env, url)?]), &done).is_some()
    }

    pub fn usb_settings() -> bool {
        call_static(|b| &b.files, "usbSettings", "(Landroid/app/Activity;)V", &|env, a| Ok(vec![act(env, a)?]), &done).is_some()
    }

    pub fn print(path: &str, job: &str) -> bool {
        call_static(|b| &b.files, "print", "(Landroid/app/Activity;Ljava/lang/String;Ljava/lang/String;)V", &|env, a| {
            Ok(vec![act(env, a)?, jstr(env, path)?, jstr(env, job)?])
        }, &done)
        .is_some()
    }

    pub fn take_file_events() -> Vec<super::FileEvent> {
        FILE_EVENTS.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default()
    }

    pub fn midi_start() -> bool {
        call_static(|b| &b.midi, "start", "(Landroid/app/Activity;)Z", &|env, a| Ok(vec![act(env, a)?]), &|_, v| v.z().ok()).unwrap_or(false)
    }

    pub fn midi_bluetooth() {
        call_static(|b| &b.midi, "bluetooth", "(Landroid/app/Activity;)V", &|env, a| Ok(vec![act(env, a)?]), &done);
    }

    pub fn midi_send(data: &[u8]) {
        let data = data.to_vec();
        call_static(|b| &b.midi, "send", "([B)V", &move |env, _a| {
            let arr = env.byte_array_from_slice(&data)?;
            Ok(vec![jni::objects::JValueOwned::Object(unsafe { JObject::from_raw(arr.into_raw()) })])
        }, &done);
    }

    pub fn midi_devices() -> Vec<String> {
        midi_names("devices")
    }

    pub fn midi_keyboards() -> Vec<String> {
        midi_names("keyboards")
    }

    fn midi_names(method: &str) -> Vec<String> {
        call_static(|b| &b.midi, method, "()Ljava/lang/String;", &|_, _| Ok(vec![]), &|env, v| {
            let o = v.l().ok()?;
            let s: String = env.get_string(&JString::from(o)).ok()?.into();
            Some(s.lines().filter(|l| !l.is_empty()).map(String::from).collect())
        })
        .unwrap_or_default()
    }

    pub fn take_midi() -> Vec<Vec<u8>> {
        MIDI_IN.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default()
    }

    pub fn take_events() -> Vec<Event> {
        PENDING.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default()
    }
}

#[cfg(not(target_os = "android"))]
mod imp {
    use eframe::egui;
    pub fn init(_ctx: &egui::Context) {}
    pub fn available() -> bool {
        false
    }
    pub fn set_typing(_on: bool) {}
    pub fn restart() {}
    pub fn take_back() -> bool {
        false
    }
    pub fn go_home() {}
    pub fn take_events() -> Vec<egui::Event> {
        Vec::new()
    }
    pub fn web_get(_url: &str, _ready: &dyn Fn(&str) -> bool, _timeout: std::time::Duration) -> Result<String, super::NoPage> {
        Err(super::NoPage::NoBrowser)
    }
    pub fn pick(_token: i64, _mimes: &str, _many: bool) -> bool {
        false
    }
    pub fn save(_token: i64, _src: &str, _name: &str, _mime: &str) -> bool {
        false
    }
    pub fn place(_token: i64, _name: &str, _mime: &str) -> bool {
        false
    }
    pub fn rewrite(_token: i64, _src: &str, _uri: &str) -> bool {
        false
    }
    pub fn share_text(_subject: &str, _text: &str) -> bool {
        false
    }
    /// A computer prints from the program that shows PDFs: open the file there.
    #[cfg(windows)]
    pub fn print(path: &str, _job: &str) -> bool {
        use windows::core::{w, HSTRING, PCWSTR};
        use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
        let r = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(path), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
        r.0 as usize > 32 // smaller numbers are errors
    }
    #[cfg(not(windows))]
    pub fn print(path: &str, _job: &str) -> bool {
        let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
        std::process::Command::new(opener).arg(path).spawn().is_ok()
    }
    pub fn ask_mic() -> bool {
        true
    }
    #[cfg(windows)]
    pub fn keep_awake(on: bool) {
        use windows::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED};
        let state = if on { ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS };
        unsafe { SetThreadExecutionState(state) };
    }
    /// macOS has a program for this, which also ends when Palco does.
    #[cfg(target_os = "macos")]
    pub fn keep_awake(on: bool) {
        static HELPER: std::sync::Mutex<Option<std::process::Child>> = std::sync::Mutex::new(None);
        let Ok(mut helper) = HELPER.lock() else { return };
        if let Some(mut old) = helper.take() {
            let _ = old.kill();
            let _ = old.wait();
        }
        if on {
            *helper = std::process::Command::new("/usr/bin/caffeinate").args(["-d", "-i", "-w", &std::process::id().to_string()]).spawn().ok();
        }
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    pub fn keep_awake(_on: bool) {}
    #[cfg(windows)]
    pub fn battery() -> Option<u8> {
        use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
        let mut s = SYSTEM_POWER_STATUS::default();
        unsafe { GetSystemPowerStatus(&mut s) }.ok()?;
        // flag 128: no battery (a desktop computer); 255: unknown
        let none = s.BatteryFlag == 255 || s.BatteryFlag & 128 != 0;
        (!none && s.BatteryLifePercent <= 100).then_some(s.BatteryLifePercent)
    }
    #[cfg(not(windows))]
    pub fn battery() -> Option<u8> {
        // laptops on Linux; None on a desktop computer
        let rd = std::fs::read_dir("/sys/class/power_supply").ok()?;
        for e in rd.flatten() {
            if e.file_name().to_string_lossy().starts_with("BAT") {
                if let Ok(t) = std::fs::read_to_string(e.path().join("capacity")) {
                    return t.trim().parse().ok();
                }
            }
        }
        None
    }
    pub fn open_url(_url: &str) -> bool {
        false
    }
    pub fn usb_settings() -> bool {
        false
    }
    pub fn take_file_events() -> Vec<super::FileEvent> {
        Vec::new()
    }
}

/// Start the bridge (once; does nothing on a computer).
pub fn init(ctx: &egui::Context) {
    imp::init(ctx)
}

/// True when the system keyboard can type every letter (Android bridge loaded).
pub fn available() -> bool {
    imp::available()
}

/// Show or hide the keyboard as a text field gains or loses the cursor.
pub fn set_typing(on: bool) {
    imp::set_typing(on)
}

/// The cursor may have moved inside the field: start a fresh word.
pub fn restart() {
    imp::restart()
}

/// The phone's Back button was pressed (once for each press).
pub fn take_back() -> bool {
    imp::take_back()
}

/// Back with nothing left to close: leave the app in the background.
pub fn go_home() {
    imp::go_home()
}

/// What was typed since the last frame.
pub fn take_events() -> Vec<egui::Event> {
    imp::take_events()
}

/// Why the hidden browser brought no page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NoPage {
    /// this system has none (a computer)
    NoBrowser,
    /// it runs, but the page did not come
    NoAnswer,
    /// Android did not start it, or it crashed: only opening the app again helps
    Dead,
}

/// Android only: load a page in the system's browser engine (for sites that
/// refuse anything but a browser).
pub fn web_get(url: &str, ready: &dyn Fn(&str) -> bool, timeout: std::time::Duration) -> Result<String, NoPage> {
    imp::web_get(url, ready, timeout)
}

/// Answer from the system's file screens (Android).
#[derive(Debug, Clone)]
pub enum FileEvent {
    /// Files picked (copied into the app's folder); empty if cancelled.
    Picked(i64, Vec<std::path::PathBuf>),
    /// "Guardar como" finished (true if written).
    Saved(i64, bool),
}

/// Android: open the system file picker for these MIME types (comma separated).
/// The answer arrives later through `take_file_events`. False on a computer.
pub fn pick(token: i64, mimes: &str, many: bool) -> bool {
    imp::pick(token, mimes, many)
}

/// Android: "Guardar como" for a file the app made. False on a computer.
pub fn save(token: i64, src: &str, name: &str, mime: &str) -> bool {
    imp::save(token, src, name, mime)
}

/// Android: choose once where a file will be kept, to write it again later without
/// asking. The answer is a `FileEvent::Picked` with its address, the name of the app
/// that keeps it ("-" when unknown), and "1" if it may be written again. False on a computer.
pub fn place(token: i64, name: &str, mime: &str) -> bool {
    imp::place(token, name, mime)
}

/// Android: write `src` over the file chosen with `place`; answers with `Saved`. False on a computer.
pub fn rewrite(token: i64, src: &str, uri: &str) -> bool {
    imp::rewrite(token, src, uri)
}

/// Android: share text with another app (WhatsApp, e-mail...). False on a computer.
pub fn share_text(subject: &str, text: &str) -> bool {
    imp::share_text(subject, text)
}

/// Keep the screen on (a song is on screen, or the Studio is working). Does nothing on Linux.
pub fn keep_awake(on: bool) {
    imp::keep_awake(on)
}

/// Battery charge in percent (Android, Windows and Linux laptops); None when unknown.
pub fn battery() -> Option<u8> {
    imp::battery()
}

/// May the microphone be used? On Android this asks for it the first time
/// (and answers false until the person allows it). Always true on a computer.
pub fn ask_mic() -> bool {
    imp::ask_mic()
}

/// Android: open a web address in the phone's browser or app. False on a computer
/// (there egui's own `open_url` is used).
pub fn open_url(url: &str) -> bool {
    imp::open_url(url)
}

/// Android: the system screen where the USB cable is turned into a network.
pub fn usb_settings() -> bool {
    imp::usb_settings()
}

/// Print a PDF: the system print screen on Android; on a computer the PDF opens in the
/// usual PDF program, which prints it. False when that did not work.
pub fn print(path: &str, job: &str) -> bool {
    imp::print(path, job)
}

pub fn take_file_events() -> Vec<FileEvent> {
    imp::take_file_events()
}

#[cfg(target_os = "android")]
pub mod midi {
    pub fn start() -> bool {
        super::imp::midi_start()
    }
    pub fn bluetooth() {
        super::imp::midi_bluetooth()
    }
    pub fn send(data: &[u8]) {
        super::imp::midi_send(data)
    }
    pub fn devices() -> Vec<String> {
        super::imp::midi_devices()
    }
    pub fn keyboards() -> Vec<String> {
        super::imp::midi_keyboards()
    }
    pub fn take() -> Vec<Vec<u8>> {
        super::imp::take_midi()
    }
}

#[cfg(target_os = "android")]
pub use imp::invitation;
#[cfg(target_os = "android")]
pub use imp::leave_when_destroyed;

#[cfg(test)]
mod tests {
    /// The Java helpers travel compiled (`palco-ime.dex`): a method added to the
    /// source without compiling it again would only fail on the device.
    #[test]
    fn compiled_java_has_every_method() {
        let dex = include_bytes!("../android/palco-ime.dex");
        let sources = [
            include_str!("../android/java/org/palco/app/Files.java"),
            include_str!("../android/java/org/palco/app/Ime.java"),
            include_str!("../android/java/org/palco/app/Life.java"),
            include_str!("../android/java/org/palco/app/Midi.java"),
            include_str!("../android/java/org/palco/app/Web.java"),
        ];
        let mut seen = 0;
        for line in sources.iter().flat_map(|s| s.lines()) {
            let Some((head, _)) = line.trim().strip_prefix("public static ").and_then(|l| l.split_once('(')) else { continue };
            if head.contains('=') {
                continue;
            }
            let name = head.rsplit(' ').next().unwrap_or("");
            // a name in the dex: its length, the text, a zero
            let mut want = vec![name.len() as u8];
            want.extend_from_slice(name.as_bytes());
            want.push(0);
            assert!(dex.windows(want.len()).any(|w| w == want), "{name} is not in palco-ime.dex: run android/build-dex.sh");
            seen += 1;
        }
        assert!(seen > 10, "only {seen} methods found");
    }
}

#[cfg(all(test, target_os = "macos"))]
mod mac_tests {
    /// `cargo test --lib live_keep_awake -- --ignored`
    #[test]
    #[ignore]
    fn live_keep_awake() {
        let held = || {
            let me = std::process::id().to_string();
            let out = std::process::Command::new("/bin/ps").args(["-Ao", "ppid=,command="]).output().unwrap();
            String::from_utf8_lossy(&out.stdout).lines().any(|l| l.trim_start().starts_with(&me) && l.contains("caffeinate"))
        };
        super::keep_awake(true);
        assert!(held());
        super::keep_awake(false);
        assert!(!held());
    }
}
