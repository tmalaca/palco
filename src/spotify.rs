//! Songs from Spotify for the AI Studio (computers only): search by song,
//! artist or album, and fetch the chosen track with spotDL
//! (https://github.com/spotDL/spotify-downloader, MIT).
//!
//! The search is the one of Spotify's own web player and needs no account.
//! spotDL reads the track's details from its Spotify link and takes the sound
//! from YouTube Music: Spotify's own files are never downloaded.

use crate::i18n::tr;
use crate::studio_engine::{deno, fetch_file, has_deno, lines_lossy, which, LinkMsg};
use crate::webimport::{quiet_command, url_encode};
use sha2::Digest;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::Duration;

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

// --------------------------------------------------------------- the search

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub title: String,
    /// every artist, "A, B"
    pub artist: String,
    pub album: String,
    pub seconds: u32,
    /// https://open.spotify.com/track/…
    pub url: String,
}

/// Any public player page gives an anonymous key for the search.
const EMBED_PAGE: &str = "https://open.spotify.com/embed/track/73nNXl2PZ1Z6j2pbfl8N8R";
/// The name Spotify's player gives its search (changes now and then: see `current_hash`).
const SEARCH_HASH: &str = "384b40abf8539c17d0627bc004f87b92b98bead65ff7173f68895633c66b1c06";
/// How many results are asked for (artists and albums among them are left out).
const RESULTS: u32 = 30;

/// The link of one track, cleaned ("…/intl-pt/track/ID?si=…" and "spotify:track:ID" too).
pub fn track_link(s: &str) -> Option<String> {
    let s = s.trim();
    let rest = match s.strip_prefix("spotify:track:") {
        Some(r) => r,
        None if is_spotify(s) => s.split_once("/track/")?.1,
        None => return None,
    };
    let id: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
    (id.len() == 22).then(|| format!("https://open.spotify.com/track/{id}"))
}

/// Any page of Spotify (a track, an album, a playlist…).
pub fn is_spotify(s: &str) -> bool {
    let s = s.trim();
    ["https://open.spotify.com/", "http://open.spotify.com/"].iter().any(|p| s.starts_with(p))
}

/// Search in the background.
pub fn search(query: String) -> Receiver<Result<Vec<Track>, String>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let _ = tx.send(search_now(&query));
    });
    rx
}

fn search_now(query: &str) -> Result<Vec<Track>, String> {
    let page = get(EMBED_PAGE, None)?;
    let token = between(&page, "\"accessToken\":\"", "\"").ok_or_else(|| changed().to_string())?;
    let first = ask(query, token, SEARCH_HASH);
    if let Ok(Some(t)) = &first {
        return Ok(t.clone());
    }
    // the player was updated: read the search's new name from it and try once more
    match current_hash() {
        Some(h) if h != SEARCH_HASH => ask(query, token, &h)?.ok_or_else(|| changed().to_string()),
        _ => Err(first.err().unwrap_or_else(|| changed().to_string())),
    }
}

fn changed() -> &'static str {
    tr("o Spotify mudou a pesquisa; cole o link da faixa em vez disso")
}

/// None: Spotify answered, but not with search results.
fn ask(query: &str, token: &str, hash: &str) -> Result<Option<Vec<Track>>, String> {
    let variables = serde_json::json!({"query": query.trim(), "limit": RESULTS, "numberOfTopResults": RESULTS, "offset": 0, "includeAuthors": false}).to_string();
    let extensions = serde_json::json!({"persistedQuery": {"version": 1, "sha256Hash": hash}}).to_string();
    let enc = |s: &str| url_encode(s).replace('+', "%20");
    let url = format!("https://api-partner.spotify.com/pathfinder/v1/query?operationName=searchSuggestions&variables={}&extensions={}", enc(&variables), enc(&extensions));
    Ok(parse_tracks(&get(&url, Some(token))?))
}

/// The tracks in an answer, in Spotify's order.
fn parse_tracks(json: &str) -> Option<Vec<Track>> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let items = v.pointer("/data/searchV2/topResultsV2/itemsV2")?.as_array()?;
    let mut out: Vec<Track> = Vec::new();
    for d in items.iter().filter_map(|i| i.pointer("/item/data")).filter(|d| d["__typename"] == "Track") {
        let Some(url) = d["uri"].as_str().and_then(track_link) else { continue };
        let artists: Vec<&str> = d.pointer("/artists/items").and_then(|a| a.as_array()).into_iter().flatten().filter_map(|a| a.pointer("/profile/name")?.as_str()).collect();
        let t = Track {
            title: d["name"].as_str().unwrap_or_default().to_string(),
            artist: artists.join(", "),
            album: d.pointer("/albumOfTrack/name").and_then(|n| n.as_str()).unwrap_or_default().to_string(),
            seconds: (d.pointer("/duration/totalMilliseconds").and_then(|n| n.as_f64()).unwrap_or(0.0) / 1000.0).round() as u32,
            url,
        };
        if !t.title.is_empty() && !out.iter().any(|o| o.url == t.url) {
            out.push(t);
        }
    }
    Some(out)
}

/// The search's present name, from the web player itself (a 5 MB script).
fn current_hash() -> Option<String> {
    let page = get("https://open.spotify.com/", None).ok()?;
    let script = page.split('"').find(|s| s.starts_with("https://") && s.contains("/web-player/web-player.") && s.ends_with(".js"))?;
    hash_in(&get(script, None).ok()?)
}

fn hash_in(script: &str) -> Option<String> {
    let h = between(script, "\"searchSuggestions\",\"query\",\"", "\"")?;
    (h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit())).then(|| h.to_string())
}

fn between<'a>(text: &'a str, from: &str, to: &str) -> Option<&'a str> {
    let rest = &text[text.find(from)? + from.len()..];
    Some(&rest[..rest.find(to)?])
}

fn get(url: &str, token: Option<&str>) -> Result<String, String> {
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(25)).user_agent(UA).build();
    let mut req = agent.get(url).set("Accept-Language", "pt-PT,pt;q=0.9,en;q=0.8");
    if let Some(t) = token {
        req = req.set("Authorization", &format!("Bearer {t}"));
    }
    // a server that stumbles (502, 503, 504) usually answers a moment later
    let mut answer = req.clone().call();
    for wait in [500, 1500] {
        if !matches!(answer, Err(ureq::Error::Status(502..=504, _))) {
            break;
        }
        std::thread::sleep(Duration::from_millis(wait));
        answer = req.clone().call();
    }
    let resp = answer.map_err(|e| match e {
        ureq::Error::Status(429, _) => tr("o Spotify pediu para esperar; tente daqui a pouco").to_string(),
        ureq::Error::Status(c, _) => crate::tf!("o site respondeu com o erro {c}"),
        ureq::Error::Transport(t) => crate::tf!("sem ligação ({})", t.kind()),
    })?;
    let mut body = Vec::new();
    resp.into_reader().take(20 << 20).read_to_end(&mut body).map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&body).into_owned())
}

// ---------------------------------------------------------------- spotDL

/// The file name on this computer, the end of its name in spotDL's releases,
/// and a known release: address and SHA-256.
#[cfg(target_os = "windows")]
const SPOTDL: (&str, &str, &str, &str) = (
    "spotdl.exe",
    "-win32.exe",
    "https://github.com/spotDL/spotify-downloader/releases/download/v4.6.0/spotdl-4.6.0-win32.exe",
    "e674030c3337cd74120a3a086887ce1a5195765cfc17e1971a2807e0a398b505",
);
#[cfg(target_os = "macos")]
const SPOTDL: (&str, &str, &str, &str) = (
    "spotdl",
    "-darwin",
    "https://github.com/spotDL/spotify-downloader/releases/download/v4.6.0/spotdl-4.6.0-darwin",
    "957bb335e773ab67fc7a65574b0465ad828849944025a84cdfc9466a4336e3bb",
);
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
const SPOTDL: (&str, &str, &str, &str) = (
    "spotdl",
    "-linux",
    "https://github.com/spotDL/spotify-downloader/releases/download/v4.6.0/spotdl-4.6.0-linux",
    "99eb14032e252af30f1c6bdc7461057c324754978afe30c6583ed6b3ec3257bf",
);
const LATEST: &str = "https://api.github.com/repos/spotDL/spotify-downloader/releases/latest";
/// The command line used here is the one of spotDL 4.
const MAJOR: &str = "v4.";

/// The FFmpeg spotDL itself would fetch, with its SHA-256. Fetched here, so
/// that the bar moves while it comes and the file is checked.
#[cfg(target_os = "windows")]
const FFMPEG: Option<(&str, &str)> = Some((
    "https://github.com/eugeneware/ffmpeg-static/releases/download/b4.4/win32-x64",
    "8d7e6cf86ba7e0462643d3cc3745455adca6c9af5795574d67d125ae238296b2",
));
#[cfg(not(target_os = "windows"))]
const FFMPEG: Option<(&str, &str)> = None;

/// Is all spotDL needs already on this computer? (else about 170 MB come first)
pub fn ready(models: &Path) -> bool {
    models.join(SPOTDL.0).is_file() && has_ffmpeg(&models.join("spotdl-home")) && has_deno(models)
}

/// Address and SHA-256 of the newest spotDL 4, as GitHub lists them.
fn newest(json: &str) -> Option<(String, String)> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    if !v["tag_name"].as_str()?.starts_with(MAJOR) {
        return None;
    }
    let a = v["assets"].as_array()?.iter().find(|a| a["name"].as_str().is_some_and(|n| n.ends_with(SPOTDL.1)))?;
    let url = a["browser_download_url"].as_str().filter(|u| u.starts_with("https://github.com/spotDL/"))?;
    Some((url.to_string(), a["digest"].as_str()?.strip_prefix("sha256:")?.to_lowercase()))
}

fn sha256(p: &Path) -> Result<String, String> {
    let mut f = std::fs::File::open(p).map_err(|e| e.to_string())?;
    let mut h = sha2::Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        match f.read(&mut buf).map_err(|e| e.to_string())? {
            0 => break,
            n => h.update(&buf[..n]),
        }
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Our own copy of spotDL: downloaded once, checked, and renewed when a month
/// old (YouTube changes, and old copies stop working).
fn program(models: &Path, cancel: &AtomicBool, tx: &Sender<LinkMsg>) -> Result<PathBuf, String> {
    let own = models.join(SPOTDL.0);
    let age = std::fs::metadata(&own).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
    let old = age.is_some_and(|a| a.as_secs() > 30 * 86_400);
    if own.is_file() && !old {
        return Ok(own);
    }
    let (url, sum) = get(LATEST, None).ok().and_then(|j| newest(&j)).unwrap_or_else(|| (SPOTDL.2.into(), SPOTDL.3.into()));
    let r = (|| {
        std::fs::create_dir_all(models).map_err(|e| e.to_string())?;
        if !(old && sha256(&own)? == sum) {
            let new = models.join(format!("new-{}", SPOTDL.0));
            fetch_file(&url, &new, cancel, tx, tr("A descarregar o spotDL (só desta vez)…"))?;
            if sha256(&new)? != sum {
                let _ = std::fs::remove_file(&new);
                return Err(tr("o spotDL chegou estragado; tente outra vez").to_string());
            }
            std::fs::rename(&new, &own).map_err(|e| e.to_string())?;
        }
        if let Ok(f) = std::fs::File::options().append(true).open(&own) {
            let _ = f.set_modified(std::time::SystemTime::now());
        }
        Ok(())
    })();
    match r {
        Ok(()) => Ok(own),
        // no renewal today: the copy we have may still do
        Err(_) if old && !cancel.load(Ordering::Relaxed) => Ok(own),
        Err(e) => which(SPOTDL.0).filter(|_| !cancel.load(Ordering::Relaxed)).ok_or(e),
    }
}

/// spotDL with its own home and temporary folders, so it leaves nothing
/// in the person's.
fn spotdl(exe: &Path, home: &Path, work: &Path) -> Command {
    let mut c = quiet_command(exe);
    let mut path = vec![exe.parent().unwrap_or(home).to_path_buf()];
    path.extend(std::env::var_os("PATH").iter().flat_map(std::env::split_paths));
    if let Ok(p) = std::env::join_paths(path) {
        c.env("PATH", p);
    }
    for k in ["USERPROFILE", "HOME"] {
        c.env(k, home);
    }
    for k in ["TEMP", "TMP", "TMPDIR"] {
        c.env(k, work.join("tmp"));
    }
    // (accents in the output)
    c.env("PYTHONUTF8", "1").current_dir(work);
    c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        c.process_group(0);
    }
    c
}

/// Run to the end, giving every line written. When cancelled, the program and
/// those it started are stopped.
fn run(mut c: Command, cancel: &AtomicBool, mut line: impl FnMut(&str)) -> Result<bool, String> {
    let mut child = c.spawn().map_err(|e| e.to_string())?;
    let (ltx, lrx) = channel::<String>();
    let streams: [Option<Box<dyn Read + Send>>; 2] = [child.stdout.take().map(|s| Box::new(s) as _), child.stderr.take().map(|s| Box::new(s) as _)];
    for s in streams.into_iter().flatten() {
        let ltx = ltx.clone();
        std::thread::spawn(move || {
            for l in lines_lossy(s) {
                let _ = ltx.send(l);
            }
        });
    }
    drop(ltx);
    loop {
        if cancel.load(Ordering::Relaxed) {
            let id = child.id();
            #[cfg(windows)]
            let _ = quiet_command("taskkill").args(["/T", "/F", "/PID", &id.to_string()]).output();
            #[cfg(unix)]
            let _ = quiet_command("kill").args(["-KILL", "--", &format!("-{id}")]).output();
            let _ = child.kill();
            let _ = child.wait();
            return Err(tr("Cancelado").into());
        }
        match lrx.recv_timeout(Duration::from_millis(200)) {
            Ok(l) => line(l.trim()),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    Ok(child.wait().map(|s| s.success()).unwrap_or(false))
}

/// spotDL makes the MP3 with FFmpeg: the computer's, else the copy spotDL fetches.
fn has_ffmpeg(home: &Path) -> bool {
    let name = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
    home.join(".spotdl").join(name).is_file() || home.join(".config/spotdl").join(name).is_file() || which(name).is_some()
}

/// FFmpeg from where spotDL gets it, put where spotDL looks for it.
fn fetch_ffmpeg(home: &Path, cancel: &AtomicBool, tx: &Sender<LinkMsg>) -> Result<(), String> {
    let Some((url, sum)) = FFMPEG else { return Err(String::new()) };
    let dir = home.join(".spotdl");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let new = dir.join("new-ffmpeg.exe");
    fetch_file(url, &new, cancel, tx, tr("A descarregar o FFmpeg (só desta vez)…"))?;
    if sha256(&new)? != sum {
        let _ = std::fs::remove_file(&new);
        return Err(String::new());
    }
    std::fs::rename(&new, dir.join("ffmpeg.exe")).map_err(|e| e.to_string())
}

/// What spotDL says it is doing: "Artist - Title: Downloading".
fn step(line: &str) -> Option<(&'static str, f32)> {
    match line.rsplit_once(": ")?.1 {
        "Searching for song" => Some((tr("A encontrar a gravação…"), 0.45)),
        "Getting audio meta" => Some((tr("A encontrar a gravação…"), 0.55)),
        "Downloading" => Some((tr("A buscar o áudio…"), 0.65)),
        "Converting" => Some((tr("A buscar o áudio…"), 0.85)),
        "Embedding metadata" => Some((tr("A buscar o áudio…"), 0.95)),
        _ => None,
    }
}

/// Fetch the sound of a Spotify track (its link) into `out_dir` with spotDL.
pub fn fetch(link: String, out_dir: PathBuf, models: PathBuf, cancel: Arc<AtomicBool>) -> Receiver<LinkMsg> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let r = fetch_now(&link, &out_dir, &models, &cancel, &tx);
        let _ = tx.send(LinkMsg::Done(r.map(|p| (p, None))));
    });
    rx
}

fn fetch_now(link: &str, out_dir: &Path, models: &Path, cancel: &AtomicBool, tx: &Sender<LinkMsg>) -> Result<PathBuf, String> {
    let link = track_link(link).ok_or_else(|| tr("este link do Spotify não é de uma faixa; procure a música pelo nome").to_string())?;
    let exe = program(models, cancel, tx)?;
    let home = models.join("spotdl-home");
    clear_old_work(&home);
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let work = home.join(format!("work-{ms}"));
    let r = (|| {
        let out = work.join("out");
        for d in [&out, &work.join("tmp"), out_dir] {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        let mut said = Vec::new();
        if !has_ffmpeg(&home) && fetch_ffmpeg(&home, cancel, tx).is_err() {
            if cancel.load(Ordering::Relaxed) {
                return Err(tr("Cancelado").into());
            }
            // the other way: spotDL gets it by itself
            let _ = tx.send(LinkMsg::Step(tr("A descarregar o FFmpeg (só desta vez)…").into(), 0.32));
            let mut c = spotdl(&exe, &home, &work);
            c.arg("--download-ffmpeg");
            run(c, cancel, |l| said.push(l.to_string()))?;
            if !has_ffmpeg(&home) {
                return Err(crate::tf!("não foi possível descarregar o FFmpeg ({})", complaint(&said)));
            }
            said.clear();
        }
        // without Deno, YouTube refuses many of the downloads. spotDL finds
        // ours on the PATH (see `spotdl`); if it can't be had, try all the same
        if deno(models, cancel, tx).is_none() && cancel.load(Ordering::Relaxed) {
            return Err(tr("Cancelado").into());
        }
        let _ = tx.send(LinkMsg::Step(tr("A encontrar a gravação…").into(), 0.4));
        for attempt in 1.. {
            said.clear();
            let mut c = spotdl(&exe, &home, &work);
            // (`--lyrics` with nothing after it: don't spend time looking for them)
            c.args(["download", &link, "--format", "mp3", "--simple-tui", "--print-errors", "--lyrics", "--output"]).arg(out.join("{artists} - {title}.{output-ext}"));
            run(c, cancel, |l| match step(l) {
                Some((s, p)) => drop(tx.send(LinkMsg::Step(s.into(), p))),
                None => said.push(l.to_string()),
            })?;
            let got = std::fs::read_dir(&out).ok().into_iter().flatten().flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|x| x == "mp3") && p.metadata().is_ok_and(|m| m.len() > 0));
            match got {
                Some(p) => return keep(&p, out_dir),
                // YouTube refuses now and then, and gives the same sound a moment later
                None if refused(&said) && attempt < ATTEMPTS => {
                    let _ = tx.send(LinkMsg::Step(tr("O YouTube recusou; a tentar outra vez…").into(), 0.4));
                    pause(Duration::from_secs(2 * attempt), cancel);
                }
                None if refused(&said) => return Err(tr("o YouTube recusou o áudio desta faixa; tente outra vez daqui a pouco").into()),
                None => return Err(crate::tf!("o spotDL não conseguiu esta faixa ({})", complaint(&said))),
            }
        }
        unreachable!()
    })();
    // (on Windows a program just stopped may hold its files a moment longer)
    for _ in 0..10 {
        if std::fs::remove_dir_all(&work).is_ok() || !work.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    r
}

/// How often a track refused by YouTube is asked for.
const ATTEMPTS: u64 = 4;

/// Did YouTube refuse the sound (and not: the song wasn't found)?
fn refused(said: &[String]) -> bool {
    // (spotDL breaks its lines at 80 characters)
    let all = said.join(" ");
    all.contains("AudioProviderError") && all.contains("download error")
}

/// Wait, but not longer than the person wants to.
fn pause(time: Duration, cancel: &AtomicBool) {
    let t0 = std::time::Instant::now();
    while t0.elapsed() < time && !cancel.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Folders left behind when Palco was closed in the middle of a download.
fn clear_old_work(home: &Path) {
    for e in std::fs::read_dir(home).ok().into_iter().flatten().flatten() {
        let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|a| a.as_secs() > 86_400);
        if old && e.file_name().to_string_lossy().starts_with("work-") {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// The line that explains a failure: the last with an error, else the last one.
fn complaint(said: &[String]) -> String {
    let lines = || said.iter().map(|l| l.trim()).filter(|l| !l.is_empty());
    let l = lines().filter(|l| l.contains("Error") || l.contains("rror:")).last().or_else(|| lines().last()).unwrap_or("?");
    l.chars().take(200).collect()
}

/// Move the file into the recordings folder. A recording already there under
/// that name is never replaced (a song may be using it).
fn keep(from: &Path, dir: &Path) -> Result<PathBuf, String> {
    let stem = from.file_stem().and_then(|s| s.to_str()).unwrap_or("Spotify").to_string();
    let mut to = dir.join(format!("{stem}.mp3"));
    let mut n = 2;
    while to.exists() {
        if std::fs::read(&to).ok() == std::fs::read(from).ok() {
            return Ok(to);
        }
        to = dir.join(format!("{stem} ({n}).mp3"));
        n += 1;
    }
    if std::fs::rename(from, &to).is_err() {
        // the folders are on different disks
        std::fs::copy(from, &to).map_err(|e| e.to_string())?;
    }
    Ok(to)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_links_are_recognised() {
        let want = Some("https://open.spotify.com/track/73nNXl2PZ1Z6j2pbfl8N8R".to_string());
        assert_eq!(track_link("https://open.spotify.com/track/73nNXl2PZ1Z6j2pbfl8N8R?si=abc"), want);
        assert_eq!(track_link(" https://open.spotify.com/intl-pt/track/73nNXl2PZ1Z6j2pbfl8N8R "), want);
        assert_eq!(track_link("spotify:track:73nNXl2PZ1Z6j2pbfl8N8R"), want);
        assert_eq!(track_link("https://open.spotify.com/album/73nNXl2PZ1Z6j2pbfl8N8R"), None);
        assert_eq!(track_link("https://example.com/track/73nNXl2PZ1Z6j2pbfl8N8R"), None);
        assert_eq!(track_link("Ouvi Dizer"), None);
    }

    #[test]
    fn only_tracks_come_out_of_the_answer() {
        let json = r#"{"data":{"searchV2":{"topResultsV2":{"itemsV2":[
            {"item":{"data":{"__typename":"Artist","uri":"spotify:artist:1","profile":{"name":"Ornatos Violeta"}}}},
            {"item":{"data":{"__typename":"Track","name":"Ouvi Dizer","uri":"spotify:track:73nNXl2PZ1Z6j2pbfl8N8R","duration":{"totalMilliseconds":235600},
              "artists":{"items":[{"profile":{"name":"Ornatos Violeta"}},{"profile":{"name":"Vítor Espadinha"}}]},"albumOfTrack":{"name":"O Monstro Precisa de Amigos"}}}},
            {"item":{"data":{"__typename":"Track","name":"Ouvi Dizer","uri":"spotify:track:73nNXl2PZ1Z6j2pbfl8N8R"}}},
            {"item":{}}]}}}}"#;
        let t = parse_tracks(json).unwrap();
        assert_eq!(t.len(), 1);
        assert_eq!((t[0].title.as_str(), t[0].artist.as_str(), t[0].album.as_str(), t[0].seconds), ("Ouvi Dizer", "Ornatos Violeta, Vítor Espadinha", "O Monstro Precisa de Amigos", 236));
        // an answer without results is not the same as a refusal
        assert_eq!(parse_tracks(r#"{"data":{"searchV2":{"topResultsV2":{"itemsV2":[]}}}}"#), Some(vec![]));
        assert_eq!(parse_tracks(r#"{"errors":[{"message":"PersistedQueryNotFound"}]}"#), None);
    }

    #[test]
    fn the_new_search_name_is_read_from_the_player() {
        let h = "a".repeat(64);
        assert_eq!(hash_in(&format!(r#"x=new q("searchSuggestions","query","{h}",null)"#)), Some(h));
        assert_eq!(hash_in(r#"("searchSuggestions","query","short")"#), None);
    }

    #[test]
    fn the_newest_spotdl_must_be_a_version_4_with_a_checksum() {
        let j = |tag: &str, digest: &str| format!(r#"{{"tag_name":"{tag}","assets":[{{"name":"spotdl-x{}","browser_download_url":"https://github.com/spotDL/x","digest":{digest}}}]}}"#, SPOTDL.1);
        assert_eq!(newest(&j("v4.7.0", "\"sha256:AB\"")), Some(("https://github.com/spotDL/x".into(), "ab".into())));
        assert_eq!(newest(&j("v5.0.0", "\"sha256:ab\"")), None);
        assert_eq!(newest(&j("v4.7.0", "null")), None);
    }

    #[test]
    fn progress_and_errors_are_read_from_the_output() {
        assert_eq!(step("Ornatos Violeta - Ouvi Dizer: Downloading").map(|s| s.1), Some(0.65));
        assert_eq!(step("Processing query: https://open.spotify.com/track/x"), None);
        let said: Vec<String> = ["Processing query: x", "LookupError: No results found for song: X", "", "0/1 complete"].map(String::from).to_vec();
        assert_eq!(complaint(&said), "LookupError: No results found for song: X");
        assert!(!refused(&said));
        // as spotDL 4.6 writes it, broken into lines
        let said: Vec<String> = ["1/1 complete", "https://open.spotify.com/track/x - AudioProviderError:", "YT-DLP download error - https://music.youtube.com/watch?v=y"].map(String::from).to_vec();
        assert!(refused(&said));
    }

    #[test]
    fn a_recording_is_never_replaced() {
        let d = std::env::temp_dir().join(format!("palco-keep-{}", std::process::id()));
        let out = d.join("out");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("A - B.mp3"), "old").unwrap();
        std::fs::write(d.join("A - B.mp3"), "new").unwrap();
        assert_eq!(keep(&d.join("A - B.mp3"), &out).unwrap(), out.join("A - B (2).mp3"));
        assert_eq!(std::fs::read_to_string(out.join("A - B.mp3")).unwrap(), "old");
        // the same sound again: the one already there is used
        std::fs::write(d.join("A - B.mp3"), "old").unwrap();
        assert_eq!(keep(&d.join("A - B.mp3"), &out).unwrap(), out.join("A - B.mp3"));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    #[ignore]
    fn live_spotify_finds_by_song_artist_and_album() {
        for (q, artist) in [("ouvi dizer", "Ornatos Violeta"), ("xutos & pontapés", "Xutos"), ("o monstro precisa de amigos", "Ornatos Violeta"), ("\"canção\" do mar", "Dulce Pontes")] {
            let t = search_now(q).unwrap();
            eprintln!("{q}: {} — {:?}", t.len(), t.iter().take(2).map(|t| format!("{} / {} / {} / {}", t.title, t.artist, t.album, t.seconds)).collect::<Vec<_>>());
            assert!(t.len() >= 3 && t.iter().any(|t| t.artist.contains(artist)), "{q}");
            assert!(t.iter().all(|t| t.seconds > 0 && !t.artist.is_empty()));
        }
        eprintln!("nothing: {:?}", search_now("zxqwvkjhgfd qpwoeirutyzz").map(|t| t.len()));
    }

    #[test]
    #[ignore]
    fn live_spotify_player_still_names_its_search() {
        let h = current_hash().unwrap();
        eprintln!("same as built in: {}", h == SEARCH_HASH);
        assert!(newest(&get(LATEST, None).unwrap()).is_some());
    }

    /// Needs the internet: PALCO_SPOTIFY_TEST=<track link> PALCO_LINK_MODELS=<dir>
    #[test]
    #[ignore]
    fn fetches_a_spotify_track() {
        let models = PathBuf::from(std::env::var("PALCO_LINK_MODELS").unwrap());
        let out = models.join("recordings");
        let t0 = std::time::Instant::now();
        let rx = fetch(std::env::var("PALCO_SPOTIFY_TEST").unwrap(), out, models.clone(), Arc::new(AtomicBool::new(false)));
        let mut last = String::new();
        loop {
            match rx.recv().unwrap() {
                LinkMsg::Step(s, p) => {
                    if s != last {
                        eprintln!("{:>5.1}s {p:.2} {s}", t0.elapsed().as_secs_f32());
                        last = s;
                    }
                }
                LinkMsg::Done(r) => {
                    let p = r.unwrap().0;
                    let (_, total) = crate::player::open_source(&p, 44_100).unwrap();
                    eprintln!("{:>5.1}s got {} ({total:.0} s)", t0.elapsed().as_secs_f32(), p.file_name().unwrap().to_string_lossy());
                    assert!(total > 30.0);
                    break;
                }
            }
        }
        // nothing left behind
        let left: Vec<_> = std::fs::read_dir(models.join("spotdl-home")).unwrap().flatten().map(|e| e.file_name()).filter(|n| n.to_string_lossy().starts_with("work-")).collect();
        assert!(left.is_empty(), "{left:?}");
    }

    /// Stopping in the middle ends spotDL and clears its folder.
    #[test]
    #[ignore]
    fn cancels_a_spotify_track() {
        let models = PathBuf::from(std::env::var("PALCO_LINK_MODELS").unwrap());
        let cancel = Arc::new(AtomicBool::new(false));
        let rx = fetch(std::env::var("PALCO_SPOTIFY_TEST").unwrap(), models.join("cancelled"), models.clone(), cancel.clone());
        std::thread::sleep(Duration::from_secs(6));
        cancel.store(true, Ordering::Relaxed);
        let t0 = std::time::Instant::now();
        let r = loop {
            if let LinkMsg::Done(r) = rx.recv().unwrap() {
                break r;
            }
        };
        eprintln!("stopped after {:.1}s", t0.elapsed().as_secs_f32());
        assert!(r.is_err());
        assert_eq!(std::fs::read_dir(models.join("cancelled")).unwrap().count(), 0);
        let left = std::fs::read_dir(models.join("spotdl-home")).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("work-")).count();
        assert_eq!(left, 0);
    }
}
