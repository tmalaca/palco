//! A small browser window (Windows). Some chord sites (Cifra Club) only answer a
//! browser, so the page the person asked for is opened in the system's own one
//! (WebView2, part of Windows 11) and the chart is read from it as soon as it is
//! there. The window works out of sight and only shows itself when the chart
//! takes long: the site may be asking something, and the person can answer it
//! right there. Closing the window gives up. Adverts and trackers are refused
//! before they are fetched (`allowed`), as on Android.
//!
//! The window lives in a second copy of this program
//! (`palco --web-page <address> <window title>`), because a program can only
//! have one window loop; the page comes back through its standard output.

use std::time::{Duration, Instant};
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};

/// Longest wait, with time for a person to answer a question from the site.
const PATIENCE: Duration = Duration::from_secs(120);
/// How long the window works out of sight before it shows itself.
const HIDDEN: Duration = Duration::from_secs(8);
const REFUSED: &str = "palco:refused";

/// Runs inside the page: hands it over once the chart is there.
const WATCH: &str = r#"
(function () {
  var sent = false, full = 0;
  setInterval(function () {
    if (sent || !document.documentElement) return;
    var pre = document.querySelector('pre[data-chord-content]');
    var store = document.querySelector('.js-store[data-content]');
    if (document.readyState !== 'loading' && ((pre && pre.textContent.trim()) || store)) {
      sent = true;
      window.ipc.postMessage(document.documentElement.outerHTML);
    } else if (document.readyState === 'complete' && document.title === 'Access Denied') {
      sent = true;
      window.ipc.postMessage('palco:refused');
    } else if (document.readyState === 'complete') {
      // the site's own page (it names itself), all loaded, but with no chart:
      // no use waiting. A question from the site is no such page.
      full += 1;
      var visit = performance.getEntriesByType('navigation')[0] || {};
      var missing = visit.responseStatus === 404 || visit.responseStatus === 410;
      if ((missing && full > 5) || (full > 50 && document.querySelector('meta[property="og:title"]'))) {
        sent = true;
        window.ipc.postMessage(document.documentElement.outerHTML);
      }
    }
  }, 200);
})();
"#;

fn is_web(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

/// The host of an address, in small letters ("www.cifraclub.com.br").
fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map_or("", |x| x.1);
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit('@').next().unwrap_or("");
    host.split(':').next().unwrap_or("").to_lowercase()
}

/// `host` is `site` or one of its parts ("akamai.cifraclub.com.br").
fn within(host: &str, site: &str) -> bool {
    host == site || host.strip_suffix(site).is_some_and(|h| h.ends_with('.'))
}

/// Cifra Club's own addresses: everything a chart needs comes from these.
const CIFRA_CLUB: [&str; 2] = ["cifraclub.com.br", "sscdn.co"];
/// "Are you a person?" questions, which must be able to show themselves.
const QUESTIONS: [&str; 5] = ["challenges.cloudflare.com", "hcaptcha.com", "recaptcha.net", "www.google.com", "www.gstatic.com"];
/// Adverts and trackers, for pages of other sites.
const ADS: [&str; 46] = [
    "doubleclick.net", "googlesyndication.com", "googleadservices.com", "googletagservices.com", "googletagmanager.com", "google-analytics.com",
    "adservice.google.com", "amazon-adsystem.com", "adnxs.com", "adsrvr.org", "adform.net", "adsafeprotected.com", "advertising.com", "criteo.com",
    "criteo.net", "taboola.com", "outbrain.com", "pubmatic.com", "rubiconproject.com", "openx.net", "casalemedia.com", "indexww.com", "smartadserver.com",
    "teads.tv", "seedtag.com", "sharethrough.com", "33across.com", "3lift.com", "bidswitch.net", "id5-sync.com", "liadm.com", "lijit.com", "media.net",
    "moatads.com", "quantserve.com", "quantcount.com", "scorecardresearch.com", "chartbeat.com", "hotjar.com", "clarity.ms", "facebook.net", "navdmp.com",
    "tailtarget.com", "permutive.com", "primis.tech", "vidazoo.com",
];

/// May the page `page` fetch `url`? On Cifra Club only its own addresses (and
/// the person check); elsewhere all but the known advert and tracker ones.
fn allowed(page: &str, url: &str) -> bool {
    if !is_web(url) {
        return true; // data:, blob: – nothing leaves the computer
    }
    let (page, host) = (host_of(page), host_of(url));
    let any = |list: &[&str]| list.iter().any(|s| within(&host, s));
    if any(&QUESTIONS) || host == page {
        return true;
    }
    if CIFRA_CLUB.iter().any(|s| within(&page, s)) {
        any(&CIFRA_CLUB)
    } else {
        !any(&ADS)
    }
}

/// Answer the requests `allowed` refuses with an empty page, before they leave.
fn block_ads(view: &wry::WebView, page: &str) -> windows::core::Result<()> {
    use webview2_com::{Microsoft::Web::WebView2::Win32::*, WebResourceRequestedEventHandler};
    use windows::core::{Interface, HSTRING, PWSTR};
    use wry::WebViewExtWindows;
    let (web, env, page) = (view.webview(), view.environment(), page.to_string());
    let said = std::env::var_os("PALCO_ADS").is_some(); // list what was refused
    // SAFETY: plain WebView2 calls on this window's own thread
    unsafe {
        let all = HSTRING::from("*");
        match web.cast::<ICoreWebView2_22>() {
            // also what the page's frames and workers ask for
            Ok(w) => w.AddWebResourceRequestedFilterWithRequestSourceKinds(&all, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL)?,
            Err(_) => web.AddWebResourceRequestedFilter(&all, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?,
        }
        let mut token = 0;
        web.add_WebResourceRequested(
            &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut uri = PWSTR::null();
                args.Request()?.Uri(&mut uri)?;
                let url = webview2_com::take_pwstr(uri);
                if !allowed(&page, &url) {
                    if said {
                        eprintln!("{}", host_of(&url));
                    }
                    args.SetResponse(&env.CreateWebResourceResponse(None, 403, &HSTRING::from("Blocked"), &HSTRING::new())?)?;
                }
                Ok(())
            })),
            &mut token,
        )
    }
}

/// Open `url` in the browser window and wait for the page (None if it was
/// refused, closed or never showed a chart).
pub fn get(url: &str, title: &str) -> Option<String> {
    if !is_web(url) {
        return None;
    }
    let mut window = crate::webimport::quiet_command(program()?);
    window.args(["--web-page", url, title]);
    crate::webimport::page_from(window)
}

/// This program (the checks run from a folder somewhere below it).
fn program() -> Option<std::path::PathBuf> {
    let me = std::env::current_exe().ok()?;
    if cfg!(test) {
        return me.ancestors().skip(1).map(|d| d.join("palco.exe")).find(|p| p.is_file());
    }
    Some(me)
}

/// The second copy: read the page, print it, leave.
pub fn run(url: &str, title: &str) -> ! {
    if !is_web(url) {
        std::process::exit(2);
    }
    let events = EventLoopBuilder::<String>::with_user_event().build();
    let icon = image::load_from_memory(include_bytes!("../site/icon.png")).ok().and_then(|i| tao::window::Icon::from_rgba(i.thumbnail_exact(64, 64).to_rgba8().into_raw(), 64, 64).ok());
    let window = tao::window::WindowBuilder::new()
        .with_title(title)
        .with_window_icon(icon)
        .with_visible(false)
        .with_inner_size(tao::dpi::LogicalSize::new(760.0, 640.0))
        .build(&events);
    let Ok(window) = window else { std::process::exit(3) };
    // its cookies stay apart from the person's browser
    let folder = dirs::cache_dir().map(|d| d.join("Palco").join("navegador"));
    let mut context = wry::WebContext::new(folder);
    let page = events.create_proxy();
    let view = wry::WebViewBuilder::new_with_web_context(&mut context)
        .with_initialization_script(WATCH)
        .with_ipc_handler(move |m| {
            let _ = page.send_event(m.into_body());
        })
        .with_navigation_handler(|to| is_web(&to) || to.starts_with("about:"))
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_download_started_handler(|_, _| false)
        .build(&window);
    let view = match view {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(4)
        }
    };
    // the page only starts once its adverts can be refused (without the
    // blocker it still works, just with them)
    if let Err(e) = block_ads(&view, url) {
        eprintln!("{e}");
    }
    if view.load_url(url).is_err() {
        std::process::exit(4);
    }
    let start = Instant::now();
    let mut shown = false;
    events.run(move |event, _, flow| {
        let _keep = &view;
        if !shown && start.elapsed() >= HIDDEN {
            shown = true;
            window.set_visible(true);
            window.set_focus();
        }
        *flow = ControlFlow::WaitUntil(start + if shown { PATIENCE } else { HIDDEN });
        match event {
            Event::UserEvent(html) if html == REFUSED => std::process::exit(5),
            Event::UserEvent(html) => {
                use std::io::Write;
                let mut o = std::io::stdout();
                let ok = o.write_all(html.as_bytes()).and_then(|_| o.flush()).is_ok();
                std::process::exit(if ok { 0 } else { 6 });
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => std::process::exit(1),
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) if start.elapsed() >= PATIENCE => std::process::exit(1),
            _ => {}
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ads_are_refused_and_the_page_is_not() {
        let cc = "https://www.cifraclub.com.br/legiao-urbana/tempo-perdido/";
        for ok in [
            cc,
            "https://akamai.sscdn.co/cc/js/app.js",
            "https://solr.sscdn.co/x",
            "https://cifraclub.com.br/x",
            "https://challenges.cloudflare.com/turnstile/v0/api.js",
            "https://www.google.com/recaptcha/api.js",
            "data:image/png;base64,AA==",
        ] {
            assert!(allowed(cc, ok), "{ok}");
        }
        for ad in [
            "https://securepubads.g.doubleclick.net/tag/js/gpt.js",
            "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js",
            "https://www.googletagmanager.com/gtm.js",
            "https://algum-anuncio-novo.example/x.js",
            // look-alikes of the site's own address
            "https://cifraclub.com.br.example/x",
            "https://notcifraclub.com.br/x",
            "https://example/https://www.cifraclub.com.br/",
            "https://www.cifraclub.com.br@example/x",
        ] {
            assert!(!allowed(cc, ad), "{ad}");
        }
        let other = "https://www.exemplo.pt/cifra";
        assert!(allowed(other, "https://cdn.exemplo.net/app.js"));
        assert!(!allowed(other, "https://static.criteo.net/js/ld/publishertag.js"));
        assert!(!allowed(other, "https://SECUREPUBADS.g.DoubleClick.net:443/x"));
    }
}
