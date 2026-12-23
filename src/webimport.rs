//! Import songs from the internet: download a chord page, turn it into song text
//! (OnSong format with [chords] in the lyrics).
//!
//! HTML pages are turned into text like this: drop
//! head/script/style, end every block element (p div h1–h6 table dl ol ul pre address form
//! blockquote fieldset) with a line break, strip the remaining tags and decode entities.
//! Two changes so chord charts survive: line breaks inside <pre> are kept and <br>/<tr>/<li>
//! also break lines. Pages that keep the chart in a data block with [ch]…[/ch] chord marks
//! are read from that block directly.

use crate::i18n::tr;
use crate::song;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::Duration;

const UA: &str = "Mozilla/5.0 (Linux; Android 13; Tablet) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0 Safari/537.36";
const MAX_BYTES: u64 = 6 * 1024 * 1024;
const BLOCK: [&str; 17] = ["p", "div", "h1", "h2", "h3", "h4", "h5", "h6", "table", "dl", "ol", "ul", "pre", "address", "form", "blockquote", "fieldset"];
const NON_CONTENT: [&str; 5] = ["head", "script", "style", "noscript", "svg"];

#[derive(Clone, Debug)]
pub struct SearchHit {
    pub title: String,
    pub artist: String,
    pub kind: String,
    pub rating: Option<f32>,
    pub votes: u32,
    pub url: String,
}

pub enum JobResult {
    Search(Result<Vec<SearchHit>, String>),
    Song(Result<String, String>),
}

/// A download running on its own thread.
pub struct Job {
    rx: Receiver<JobResult>,
    /// what to answer when it stops without a result
    lost: fn(String) -> JobResult,
}

impl Job {
    pub fn search(query: String) -> Job {
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(JobResult::Search(search(&query)));
        });
        Job { rx, lost: |e| JobResult::Search(Err(e)) }
    }

    pub fn song(url: String) -> Job {
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let r = fetch(&url).and_then(|html| extract(&html));
            let _ = tx.send(JobResult::Song(r));
        });
        Job { rx, lost: |e| JobResult::Song(Err(e)) }
    }

    pub fn poll(&self) -> Option<JobResult> {
        match self.rx.try_recv() {
            Ok(r) => Some(r),
            Err(TryRecvError::Empty) => None,
            // it stopped without an answer: the screen must not wait for ever
            Err(TryRecvError::Disconnected) => Some((self.lost)(tr("a página não pôde ser lida").into())),
        }
    }
}

pub fn fetch(url: &str) -> Result<String, String> {
    let url = url.trim();
    let url = if url.starts_with("http://") || url.starts_with("https://") { url.to_string() } else { format!("https://{url}") };
    fetch_direct(&url).or_else(|e| match e {
        FetchError::Refused => fetch_like_browser(&url).ok_or_else(|| tr("o site recusou o pedido (bloqueia aplicações)").to_string()),
        FetchError::Other(msg) => Err(msg),
    })
}

/// Why a page did not come. `Refused` is decided by the answer's status, never by the
/// message, which is translated.
enum FetchError {
    Refused,
    Other(String),
}

fn fetch_direct(url: &str) -> Result<String, FetchError> {
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(25)).user_agent(UA).build();
    let resp = agent
        .get(url)
        .set("Accept-Language", "pt-PT,pt;q=0.9,en;q=0.8")
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(403, _) | ureq::Error::Status(429, _) => FetchError::Refused,
            ureq::Error::Status(404, _) => FetchError::Other(tr("página não encontrada").to_string()),
            ureq::Error::Status(c, _) => FetchError::Other(crate::tf!("o site respondeu com o erro {c}")),
            ureq::Error::Transport(t) => FetchError::Other(crate::tf!("sem ligação ({})", t.kind())),
        })?;
    let mut body = String::new();
    use std::io::Read;
    resp.into_reader().take(MAX_BYTES).read_to_string(&mut body).map_err(|e| FetchError::Other(e.to_string()))?;
    Ok(body)
}

/// Some sites (Cifra Club) refuse anything that is not a real browser. On
/// Android the page is opened in the system's browser engine, out of
/// sight; on a computer the system's `curl` program is used (it talks
/// like a browser: HTTP/2 and compression).
fn fetch_like_browser(url: &str) -> Option<String> {
    // a chord page is ready once its chart block is there
    let looks_ok = |h: &str| h.contains("data-chord-content") && h.contains("</pre>");
    if let Some(h) = crate::ime::web_get(url, &looks_ok, Duration::from_secs(30)) {
        return Some(h).filter(|h| !h.contains("<H1>Access Denied</H1>"));
    }
    let mut out = std::process::Command::new("curl")
        // -q: no options from a file; --globoff: "[1-9]" in an address is not a range
        .args(["-q", "--globoff", "--proto", "=http,https", "--proto-redir", "=http,https", "--max-filesize", &MAX_BYTES.to_string()])
        .args(["-sSL", "--compressed", "--max-time", "25", "-A", UA, "-H", "Accept-Language: pt-PT,pt;q=0.9,en;q=0.8", "-H", "Accept: text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8", "--", url])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    // `--max-filesize` counts what travels, which may be compressed
    let mut body = Vec::new();
    use std::io::Read;
    let read = out.stdout.take()?.take(MAX_BYTES + 1).read_to_end(&mut body);
    if read.is_err() || body.len() as u64 > MAX_BYTES {
        let _ = out.kill();
        let _ = out.wait();
        return None;
    }
    let done = out.wait().ok()?.success();
    let body = String::from_utf8_lossy(&body).into_owned();
    (done && !body.is_empty() && !body.contains("<H1>Access Denied</H1>")).then_some(body)
}

/// Where a result comes from: the site's address without "https://www."
/// and without the page path ("tabs.ultimate-guitar.com" for example).
pub fn source_of(url: &str) -> String {
    let rest = url.split("://").nth(1).unwrap_or(url);
    let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    host.trim_start_matches("www.").to_string()
}

/// Percent-encode text for a URL query (UTF-8 bytes, so "ç", "ã" and the
/// like survive; spaces become "+").
pub fn url_encode(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Search every chord site at once (each in its own thread) and mix the
/// results, one from each site in turn. A site that fails is skipped; only
/// when all fail is the error shown.
pub fn search(query: &str) -> Result<Vec<SearchHit>, String> {
    if query.trim().is_empty() {
        return Ok(Vec::new());
    }
    let (cc, ug) = std::thread::scope(|sc| {
        let a = sc.spawn(|| search_cifraclub(query));
        let b = sc.spawn(|| search_ug(query));
        (a.join().unwrap_or_else(|_| Err(tr("erro interno").into())), b.join().unwrap_or_else(|_| Err(tr("erro interno").into())))
    });
    let err = match (&cc, &ug) {
        (Err(a), Err(_)) => Some(a.clone()),
        _ => None,
    };
    if let Some(e) = err {
        return Err(e);
    }
    let (cc, ug) = (cc.unwrap_or_default(), ug.unwrap_or_default());
    let mut out = Vec::with_capacity(cc.len() + ug.len());
    let (mut i, mut j) = (cc.into_iter(), ug.into_iter());
    loop {
        match (i.next(), j.next()) {
            (None, None) => break,
            (a, b) => out.extend(a.into_iter().chain(b)),
        }
    }
    Ok(out)
}

/// Cifra Club: its public song search (only entries with a chord chart,
/// ids starting "cm_"; "lm_" are lyrics only).
pub fn search_cifraclub(query: &str) -> Result<Vec<SearchHit>, String> {
    let q = url_encode(query.trim());
    let body = fetch(&format!("https://solr.sscdn.co/cifraclub-explore/v1/search?q={q}&type=songs"))?;
    let data: serde_json::Value = serde_json::from_str(&body).map_err(|_| tr("resposta inesperada do Cifra Club").to_string())?;
    let results = data.get("results").and_then(|r| r.as_array()).cloned().unwrap_or_default();
    Ok(results
        .iter()
        .filter_map(|r| {
            if r.get("type")?.as_str()? != "song" || !r.get("id")?.as_str()?.starts_with("cm_") {
                return None;
            }
            let artist = r.pointer("/artist/name").and_then(|v| v.as_str()).unwrap_or("");
            let artist_slug = r.pointer("/artist/slug")?.as_str()?;
            let slug = r.get("slug")?.as_str()?;
            Some(SearchHit {
                title: decode_entities(r.get("name")?.as_str()?),
                artist: decode_entities(artist),
                kind: "Chords".into(),
                rating: None,
                votes: 0,
                url: format!("https://www.cifraclub.com.br/{artist_slug}/{slug}/"),
            })
        })
        .collect())
}

/// Ultimate Guitar search (only chord charts and tabs are kept).
pub fn search_ug(query: &str) -> Result<Vec<SearchHit>, String> {
    let q = url_encode(query.trim());
    if q.is_empty() {
        return Ok(Vec::new());
    }
    let html = fetch(&format!("https://www.ultimate-guitar.com/search.php?search_type=title&value={q}"))?;
    let data = store_json(&html).ok_or(tr("resposta inesperada do site de pesquisa"))?;
    let results = data.pointer("/store/page/data/results").and_then(|r| r.as_array()).cloned().unwrap_or_default();
    let mut hits: Vec<SearchHit> = results
        .iter()
        .filter_map(|r| {
            let kind = r.get("type")?.as_str()?.to_string();
            if kind != "Chords" && kind != "Tabs" && kind != "Ukulele Chords" {
                return None;
            }
            Some(SearchHit {
                title: decode_entities(r.get("song_name")?.as_str()?),
                artist: decode_entities(r.get("artist_name").and_then(|a| a.as_str()).unwrap_or("")),
                kind,
                rating: r.get("rating").and_then(|v| v.as_f64()).map(|v| v as f32),
                votes: r.get("votes").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
                url: r.get("tab_url")?.as_str()?.to_string(),
            })
        })
        .collect();
    hits.sort_by(|a, b| (b.kind == "Chords").cmp(&(a.kind == "Chords")).then(b.votes.cmp(&a.votes)));
    Ok(hits)
}

/// The JSON a page keeps in `class="js-store" data-content="…"`.
fn store_json(html: &str) -> Option<serde_json::Value> {
    let i = html.find("js-store")?;
    let rest = &html[i..];
    let a = rest.find("data-content=\"")? + "data-content=\"".len();
    let b = rest[a..].find('"')?;
    serde_json::from_str(&decode_entities(&rest[a..a + b])).ok()
}

/// Turn a downloaded page into song text.
pub fn extract(html: &str) -> Result<String, String> {
    if html.contains("data-chord-content=\"true\"") {
        if let Some(song) = cifraclub_to_song(html) {
            return Ok(song);
        }
    }
    if let Some(data) = store_json(html) {
        if let Some(content) = data.pointer("/store/page/data/tab_view/wiki_tab/content").and_then(|c| c.as_str()) {
            let tab = data.pointer("/store/page/data/tab");
            let title = tab.and_then(|t| t.get("song_name")).and_then(|v| v.as_str()).unwrap_or(tr("Sem título"));
            let artist = tab.and_then(|t| t.get("artist_name")).and_then(|v| v.as_str()).unwrap_or("");
            let key = data.pointer("/store/page/data/tab_view/meta/tonality").and_then(|v| v.as_str()).unwrap_or("");
            let capo = data.pointer("/store/page/data/tab_view/meta/capo").and_then(|v| v.as_u64()).unwrap_or(0);
            return Ok(marked_chart_to_song(content, title, artist, key, capo));
        }
    }
    let text = html_to_text(html);
    let title = page_title(html);
    let body = chord_region(&text).ok_or(tr("não encontrei acordes nesta página"))?;
    let (t, a) = split_title(&title);
    Ok(finish(&body, &t, &a, "", 0))
}

/// Text of an HTML fragment without its tags (entities decoded).
fn strip_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    decode_entities(&out)
}

/// Cifra Club page: the chart is a `<pre data-chord-content="true">` block
/// with chords in `<b>` above the lyric lines; title and artist come from
/// the page title ("Song - Artist - Cifra Club"), the key from "Tom: X".
pub fn cifraclub_to_song(html: &str) -> Option<String> {
    let start = html.find("data-chord-content=\"true\"")?;
    let open_end = start + html[start..].find('>')? + 1;
    let close = open_end + html[open_end..].find("</pre>")?;
    let inner = html[open_end..close].replace("</div>", "");
    let text = strip_tags(&inner).replace('\u{200b}', "");
    // "[Intro] E A" -> "[Intro]" on its own line, then the chords
    let mut body = String::new();
    for line in text.lines() {
        let t = line.trim_start();
        if t.starts_with('[') {
            if let Some(end) = t.find(']') {
                let rest = t[end + 1..].trim();
                if !rest.is_empty() {
                    body.push_str(&t[..=end]);
                    body.push('\n');
                    body.push_str(rest);
                    body.push('\n');
                    continue;
                }
            }
        }
        body.push_str(line);
        body.push('\n');
    }
    let page = page_title(html);
    let mut parts = page.split(" - ");
    let title = parts.next().unwrap_or(tr("Sem título")).trim().to_string();
    let artist = parts.next().unwrap_or("").trim().to_string();
    let key = html
        .find("Tom<!-- -->:")
        .or_else(|| html.find("Tom:"))
        .and_then(|i| {
            let end = (i + 400..html.len()).find(|e| html.is_char_boundary(*e)).unwrap_or(html.len());
            let rest = &html[i..end];
            let b = rest.find("<button").or_else(|| rest.find("<a"))?;
            let gt = b + rest[b..].find('>')? + 1;
            let lt = gt + rest[gt..].find('<')?;
            Some(rest[gt..lt].trim().to_string())
        })
        .filter(|k| !k.is_empty() && k.len() <= 4)
        .unwrap_or_default();
    Some(finish(&body, &title, &artist, &key, 0))
}

/// Chart with `[ch]G[/ch]` chord marks, `[tab]` blocks and `[Verse]` headings.
pub fn marked_chart_to_song(content: &str, title: &str, artist: &str, key: &str, capo: u64) -> String {
    // The site stores accented letters as HTML entities ("Ver&atilde;o").
    let (content, title, artist) = (&decode_entities(content), &decode_entities(title), &decode_entities(artist));
    let t = content.replace("\r\n", "\n").replace("[tab]", "").replace("[/tab]", "").replace("[ch]", "").replace("[/ch]", "");
    finish(&t, title, artist, key, capo)
}

fn is_tab_staff(l: &str) -> bool {
    let t = l.trim();
    t.len() > 3 && t.chars().nth(1) == Some('|') && "eBGDAEbgda".contains(t.chars().next().unwrap_or(' ')) && t.matches('-').count() >= 3
}

/// Section headings, chords-over-lyrics conversion, header lines.
fn finish(body: &str, title: &str, artist: &str, key: &str, capo: u64) -> String {
    let mut lines: Vec<String> = Vec::new();
    for l in body.lines() {
        let l = l.trim_end();
        if is_tab_staff(l) {
            continue;
        }
        let t = l.trim();
        // "[Verse 1]" -> "Verse 1:"
        if t.starts_with('[') && t.ends_with(']') && t.len() > 2 && song::parse_chord(&t[1..t.len() - 1]).is_none() && !t[1..].contains('[') {
            lines.push(format!("{}:", &t[1..t.len() - 1]));
            continue;
        }
        lines.push(l.to_string());
    }
    // collapse runs of blank lines
    let mut out: Vec<String> = Vec::new();
    for l in lines {
        if l.trim().is_empty() && out.last().map(|p: &String| p.trim().is_empty()).unwrap_or(true) {
            continue;
        }
        out.push(l);
    }
    let converted = song::convert_chords_over_lyrics(&out.join("\n"));
    let mut head = format!("{}\n", title.trim());
    if !artist.trim().is_empty() {
        head += &format!("{}\n", artist.trim());
    }
    if !key.trim().is_empty() {
        head += &format!("Key: {}\n", key.trim());
    }
    if capo > 0 {
        head += &format!("Capo: {capo}\n");
    }
    format!("{head}\n{}\n", converted.trim())
}

fn page_title(html: &str) -> String {
    let lower = html.to_ascii_lowercase(); // the same length as `html`
    if let Some(i) = lower.find("<title") {
        if let Some(j) = lower[i..].find('>') {
            let start = i + j + 1;
            if let Some(k) = lower[start..].find("</title") {
                return decode_entities(html[start..start + k].trim());
            }
        }
    }
    String::new()
}

/// "Song - Artist - Site" / "Song | Artist" -> (song, artist)
fn split_title(t: &str) -> (String, String) {
    let norm = t.replace(['|', '–', '—'], " - ");
    let parts: Vec<String> = norm.split(" - ").map(|s| s.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|s| !s.is_empty()).collect();
    match parts.len() {
        0 => (tr("Sem título").into(), String::new()),
        1 => (parts[0].clone(), String::new()),
        _ => (parts[0].clone(), parts[1].clone()),
    }
}

/// Lines from just before the first chord line to just after the last one.
fn chord_region(text: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    let is_chords = |l: &str| song::is_chord_line(l) && l.split_whitespace().count() <= 16;
    let first = lines.iter().position(|l| is_chords(l))?;
    let last = lines.iter().rposition(|l| is_chords(l))?;
    let mut start = first;
    // keep a heading right above the first chords ("Intro:", "[Verse]")
    if start > 0 && lines[start - 1].trim().len() <= 24 && !lines[start - 1].trim().is_empty() {
        start -= 1;
    }
    let end = (last + 2).min(lines.len());
    Some(lines[start..end].join("\n"))
}

/// Named HTML entities for accented letters and common punctuation.
fn named_entity(name: &str) -> Option<char> {
    // Letters: base letter + accent name ("atilde" = ã, "Eacute" = É, "ccedil" = ç).
    const ACCENTS: [(&str, &str, &str); 7] = [
        ("grave", "aeiouAEIOU", "àèìòùÀÈÌÒÙ"),
        ("acute", "aeiouyAEIOUY", "áéíóúýÁÉÍÓÚÝ"),
        ("circ", "aeiouAEIOU", "âêîôûÂÊÎÔÛ"),
        ("tilde", "anoANO", "ãñõÃÑÕ"),
        ("uml", "aeiouyAEIOUY", "äëïöüÿÄËÏÖÜŸ"),
        ("cedil", "cC", "çÇ"),
        ("ring", "aA", "åÅ"),
    ];
    let mut chars = name.chars();
    if let Some(base) = chars.next() {
        let suffix = chars.as_str();
        for (acc, bases, out) in ACCENTS {
            if suffix == acc {
                if let Some(i) = bases.chars().position(|b| b == base) {
                    return out.chars().nth(i);
                }
            }
        }
    }
    let c = match name {
        "oslash" => 'ø',
        "Oslash" => 'Ø',
        "szlig" => 'ß',
        "aelig" => 'æ',
        "AElig" => 'Æ',
        "ordm" => 'º',
        "ordf" => 'ª',
        "deg" => '°',
        "laquo" => '«',
        "raquo" => '»',
        "lsquo" | "rsquo" | "sbquo" => '\'',
        "ldquo" | "rdquo" | "bdquo" => '"',
        "ndash" => '–',
        "mdash" => '—',
        "hellip" => '…',
        "middot" => '·',
        "bull" => '•',
        "euro" => '€',
        "copy" => '©',
        "reg" => '®',
        "trade" => '™',
        "iexcl" => '¡',
        "iquest" => '¿',
        "times" => '×',
        "frac12" => '½',
        "sharp" => '♯',
        "flat" => '♭',
        _ => return None,
    };
    Some(c)
}

pub fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(j) = rest.char_indices().take(12).find(|(_, c)| *c == ';').map(|(k, _)| k) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let ent = &rest[1..j];
        let rep = match ent {
            "nbsp" => Some(' '),
            "quot" => Some('"'),
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "apos" => Some('\''),
            _ if !ent.starts_with('#') => named_entity(ent),
            _ if ent.starts_with("#x") || ent.starts_with("#X") => u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32),
            _ if ent.starts_with('#') => ent[1..].parse::<u32>().ok().and_then(char::from_u32),
            _ => None,
        };
        match rep {
            Some(c) => {
                out.push(if c == '\u{a0}' { ' ' } else { c });
                rest = &rest[j + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// HTML -> plain text (see the module note).
pub fn html_to_text(html: &str) -> String {
    let mut out = String::new();
    let bytes = html.as_bytes();
    let lower = html.to_ascii_lowercase();
    let mut i = 0;
    let mut pre = 0i32;
    let mut text_start = 0;
    let flush = |out: &mut String, seg: &str, pre: i32| {
        if pre > 0 {
            out.push_str(seg);
        } else {
            let seg = seg.replace(['\n', '\r', '\t'], " ");
            for c in seg.chars() {
                if c == ' ' && (out.ends_with(' ') || out.ends_with('\n') || out.is_empty()) {
                    continue;
                }
                out.push(c);
            }
        }
    };
    while i < bytes.len() {
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }
        flush(&mut out, &html[text_start..i], pre);
        // comment
        if lower[i..].starts_with("<!--") {
            i = lower[i..].find("-->").map(|k| i + k + 3).unwrap_or(bytes.len());
            text_start = i;
            continue;
        }
        // a tag cut short by the end of the page
        let Some(end) = lower[i..].find('>').map(|k| i + k) else {
            text_start = bytes.len();
            break;
        };
        let tag = &lower[i + 1..end];
        let closing = tag.starts_with('/');
        let name: String = tag.trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
        i = end + 1;
        if !closing && NON_CONTENT.contains(&name.as_str()) && !tag.ends_with('/') {
            let close = format!("</{name}");
            i = lower[i..].find(&close).map(|k| i + k).unwrap_or(bytes.len());
            i = lower[i..].find('>').map(|k| i + k + 1).unwrap_or(bytes.len());
        } else if name == "pre" {
            if closing {
                pre = (pre - 1).max(0);
                out.push('\n');
            } else {
                if !out.ends_with('\n') && !out.is_empty() {
                    out.push('\n');
                }
                pre += 1;
            }
        } else if name == "br" || (closing && (BLOCK.contains(&name.as_str()) || name == "tr" || name == "li")) {
            out.push('\n');
        }
        text_start = i;
    }
    if text_start < bytes.len() {
        flush(&mut out, &html[text_start..], pre);
    }
    let decoded = decode_entities(&out);
    decoded.lines().map(|l| l.trim_end()).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    #[test]
    fn odd_pages_do_not_stop_the_import() {
        for n in 390..402 {
            super::extract(&format!("<title>A - B</title><pre>[C]a\n</pre>Tom:{}ã{}", "x".repeat(n), "y".repeat(50))).ok();
        }
        assert_eq!(super::page_title("İ<title>é</title>"), "é");
        assert_eq!(super::html_to_text("Olá <").trim(), "Olá");
        assert_eq!(super::html_to_text("Olá <b").trim(), "Olá");
        let (_, rx) = std::sync::mpsc::channel();
        let job = super::Job { rx, lost: |e| super::JobResult::Song(Err(e)) };
        assert!(matches!(job.poll(), Some(super::JobResult::Song(Err(_)))));
    }

    #[test]
    fn cifraclub_page() {
        let html = "<html><head><title>Noite De Ver&atilde;o - Banda Exemplo - Cifra Club</title></head><body>\
<span>Tom<!-- -->: </span> <button type=\"button\">A</button></div>\
<pre class=\"x\" data-chord-content=\"true\"><div class=\"k\">\u{200b}[Intro] <b>E</b>  <b>A</b>\n\n</div>\
<div class=\"k\">\u{200b}<b>A</b>\n\u{200b}Lembra a noite no mar\n</div>\
<div class=\"k\">\u{200b}[Refrão]\n\u{200b}<b>A</b>      <b>E</b>\n\u{200b}Vem cantar comigo\n</div></pre></body></html>";
        let song = super::extract(html).expect("chart");
        println!("{song}");
        assert!(song.starts_with("Noite De Verão\nBanda Exemplo\n"));
        assert!(song.contains("Key: A"));
        assert!(song.contains("Intro:"));
        assert!(song.contains("[A]Lembra a noite no mar"));
        assert!(song.contains("[A]Vem can[E]tar comigo"));
        assert!(!song.contains('\u{200b}'));
    }

    #[test]
    fn a_refusal_tries_the_other_way_in_every_language() {
        use std::io::{Read, Write};
        for lang in 0..crate::i18n::LANGUAGES.len() {
            crate::i18n::set_language(lang);
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}/[1-3]", l.local_addr().unwrap());
            // refuses the first request, answers the second (curl's)
            let site = std::thread::spawn(move || {
                for reply in ["HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n", "HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\nola!"] {
                    let (mut c, _) = l.accept().unwrap();
                    let _ = c.read(&mut [0u8; 4096]);
                    c.write_all(reply.as_bytes()).unwrap();
                }
            });
            assert_eq!(super::fetch(&url).as_deref(), Ok("ola!"), "language {lang}");
            site.join().unwrap();
        }
    }

    #[test]
    fn source_is_the_site_address() {
        assert_eq!(super::source_of("https://tabs.ultimate-guitar.com/tab/x/y-chords-1"), "tabs.ultimate-guitar.com");
        assert_eq!(super::source_of("https://www.cifraclub.com.br/a/b/"), "cifraclub.com.br");
    }

    #[test]
    fn url_encoding_keeps_portuguese_letters() {
        assert_eq!(super::url_encode("Canção do Mar"), "Can%C3%A7%C3%A3o+do+Mar");
        assert_eq!(super::url_encode("é à"), "%C3%A9+%C3%A0");
    }

    use super::*;

    #[test]
    fn marked_chart() {
        let c = "[tab]    [ch]G7[/ch]\r\ne|-----|\r\nB|--3--|\r\nG|--4--|[/tab]\r\n\r\n[Verse 1]\r\n[tab] [ch]G[/ch]      [ch]G7[/ch]\r\nAmazing Grace, how sweet[/tab]\r\n";
        let s = marked_chart_to_song(c, "Amazing Grace", "Trad.", "G", 0);
        assert!(s.starts_with("Amazing Grace\nTrad.\nKey: G\n"), "{s}");
        assert!(s.contains("Verse 1:"), "{s}");
        assert!(s.contains("A[G]mazing [G7]Grace, how sweet"), "{s}");
        assert!(!s.contains("e|---"));
        let p = song::parse(&s);
        assert_eq!(p.meta.title, "Amazing Grace");
        assert_eq!(p.sections(), vec!["Verse 1".to_string()]);
    }

    #[test]
    fn html_page() {
        let h = "<html><head><title>Minha Canção - Autor X - Cifras</title><style>p{}</style></head><body><nav>Menu Início</nav>\
                 <div><h1>Minha Canção</h1></div><pre><b>Intro:</b> <b>C</b>  <b>G</b>\n\n<b>C</b>      <b>G</b>\nCanta a luz do dia\n<b>Am</b>     <b>F</b>\nE o mar também</pre><p>Comentários &amp; mais</p></body></html>";
        let s = extract(h).unwrap();
        assert!(s.starts_with("Minha Canção\nAutor X\n"), "{s}");
        assert!(s.contains("[C]Canta a[G] luz do dia"), "{s}");
        assert!(s.contains("[Am]E o mar[F] também"), "{s}");
        assert!(!s.contains("Comentários"), "{s}");
    }

    #[test]
    fn entities() {
        assert_eq!(decode_entities("a&amp;b &#233; &#xE9;&nbsp;x &bogus"), "a&b é é x &bogus");
        assert_eq!(decode_entities("Noite De Ver&atilde;o — Jos&eacute; Exemplo"), "Noite De Verão — José Exemplo");
        assert_eq!(decode_entities("Can&ccedil;&atilde;o &Agrave; &ecirc; &ocirc;&otilde; &uacute;&ordm;"), "Canção À ê ôõ úº");
    }
}

#[cfg(test)]
mod live {
    /// Real network check: `cargo test --lib live_ -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_search_and_import() {
        let hits = super::search("amazing grace").expect("search");
        assert!(!hits.is_empty());
        let h = hits.iter().find(|h| h.kind == "Chords").expect("a chord chart");
        let text = super::fetch(&h.url).and_then(|p| super::extract(&p)).expect("import");
        println!("{}\n---\n{}", h.url, &text[..text.len().min(700)]);
        let p = crate::song::parse(&text);
        assert!(!crate::song::chords_in(&p).is_empty());
    }

    /// Portuguese search: titles and the imported chart keep their accents.
    #[test]
    #[ignore]
    fn live_portuguese_accents() {
        let hits = super::search("Canção do Mar").expect("search");
        for h in &hits {
            println!("{} — {}", h.title, h.artist);
            assert!(!h.title.contains('&') && !h.artist.contains("&"), "entity left in {}", h.title);
        }
        let h = hits.iter().find(|h| h.title.contains("Canção")).expect("a result with ç and ã");
        let text = super::fetch(&h.url).and_then(|p| super::extract(&p)).expect("import");
        println!("---\n{}", text.chars().take(500).collect::<String>());
        assert!(!text.contains("&atilde;") && !text.contains("&eacute;"));
    }

    /// Cifra Club: search and import a Portuguese song.
    #[test]
    #[ignore]
    fn live_cifraclub() {
        let hits = super::search_cifraclub("canção do mar").expect("search");
        for h in hits.iter().take(5) {
            println!("{} — {}  {}", h.title, h.artist, h.url);
        }
        let h = hits.first().expect("a result");
        let text = super::fetch(&h.url).and_then(|p| super::extract(&p)).expect("import");
        println!("---\n{}", text.chars().take(600).collect::<String>());
        let p = crate::song::parse(&text);
        assert!(!crate::song::chords_in(&p).is_empty());
        let all = super::search("canção do mar").expect("both sites");
        assert!(all.iter().any(|h| h.url.contains("cifraclub")) && all.iter().any(|h| h.url.contains("ultimate-guitar")));
    }
}
