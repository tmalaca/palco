//! The sites asked for the words of a song when LRCLIB does not have it, all at
//! the same time. Most keep each song at an address made from its names and
//! need only a line in `SITES`; the others are searched first.

use crate::lyrics::{chart_words, core, is_the_song, singular, tidy, words, Found, JOINS};
use crate::webimport::{self, decode_entities, fetch, fetch_quick, html_to_text, url_encode, SearchHit};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

pub const OVH: &str = "lyrics.ovh";

/// (title, artist)
type Names = (String, String);

/// A site with one page for each song.
struct Site {
    name: &'static str,
    /// the page of (title, artist)
    page: fn(&str, &str) -> String,
    /// what is written in the tag that holds the lyrics
    mark: &'static str,
    /// what else is in there: tags with this in them are left out
    but: &'static [&'static str],
}

const SITES: [Site; 10] = [
    Site { name: "Vagalume", page: |t, a| format!("https://www.vagalume.com.br/{}/{}.html", slug(a, "-"), slug(t, "-")), mark: "id=lyrics", but: &[] },
    Site { name: "Letras.com.br", page: |t, a| format!("https://www.letras.com.br/{}/{}", slug(a, "-"), slug(t, "-")), mark: "class=\"lyrics-section\"", but: &["<h2", "<h3"] },
    Site { name: "Tekstowo", page: |t, a| format!("https://www.tekstowo.pl/piosenka,{},{}.html", slug(&apart(a), "_"), slug(&apart(t), "_")), mark: "class=\"inner-text\"", but: &[] },
    Site { name: "KBoing", page: |t, a| format!("https://www.kboing.com.br/{}/{}/", slug(a, "-"), slug(t, "-")), mark: "id=\"lyricpage\"", but: &["<b>"] },
    Site { name: "LyricsMania", page: |t, a| format!("https://www.lyricsmania.com/{}_lyrics_{}.html", slug(t, "_"), slug(a, "_")), mark: "class=\"lyrics-body\"", but: &["<h2", "<h3", "<strong"] },
    Site { name: "Paroles.net", page: |t, a| format!("https://www.paroles.net/{}/paroles-{}", slug(a, "-"), slug(t, "-")), mark: "<article class=\"lyrics\"", but: &["<h2", "<h3"] },
    Site { name: "Coveralia", page: |t, a| format!("https://www.coveralia.com/letras/{}-{}.php", slug(t, "-"), slug(a, "-")), mark: "class=\"alincentro margen5\" style=\"min-height", but: &[] },
    Site { name: "eLyrics", page: |t, a| format!("https://www.elyrics.net/read/{}/{}-lyrics/{}-lyrics.html", first(a), slug(a, "-"), slug(t, "-")), mark: "id='inlyr'", but: &["<div"] },
    Site { name: "Lyrics On Demand", page: |t, a| format!("https://www.lyricsondemand.com/{}/{}lyrics/{}lyrics.html", first(a), slug(a, ""), slug(t, "")), mark: "class=\"lcontent\"", but: &[] },
    Site { name: "OldieLyrics", page: |t, a| format!("https://www.oldielyrics.com/lyrics/{}/{}.html", slug(a, "_"), slug(t, "_")), mark: "itemprop=\"text\"", but: &[] },
];

/// The other sources, in the order their answers are shown.
const OTHERS: [&str; 5] = ["Musica.com", "NetEase", "Cifra Club", "Ultimate Guitar", OVH];

/// Where a source comes in the list (LRCLIB is the first).
pub fn place(source: &str) -> usize {
    let mut all = SITES.iter().map(|s| s.name).chain(OTHERS);
    all.position(|n| n == source).map_or(0, |i| i + 1)
}

fn slug(s: &str, between: &str) -> String {
    words(s).join(between)
}

/// "Don't" as two words, where a site keeps it as "don_t".
fn apart(s: &str) -> String {
    s.replace(['\'', '’'], " ")
}

fn first(artist: &str) -> String {
    slug(artist, "").chars().take(1).collect()
}

/// Every site at once. Ends a moment after the first right answer (so there
/// is more than one text to choose from), never waiting for the slow ones.
/// Also says whether there is internet at all.
pub fn ask_all(title: &str, artist: &str) -> (Vec<Found>, bool) {
    let (t, a) = (core(title), core(artist));
    // the song list of Cifra Club gives the right names of what was typed
    let listed = webimport::songs_listed(&format!("{t} {a}"));
    let reached = listed.is_ok();
    let listed = listed.unwrap_or_default();
    let right = |h: &SearchHit| is_the_song(&Found { title: h.title.clone(), artist: h.artist.clone(), ..Default::default() }, title, artist);
    let known = listed.iter().find(|h| right(h)).cloned();
    let names = spellings(known.as_ref().map(|h| (core(&h.title), core(&h.artist))), &t, &a);
    let query = format!("{t} {a}").trim().to_string();

    let (tx, rx) = channel::<Vec<Found>>();
    let ask = |job: Box<dyn FnOnce() -> Vec<Found> + Send>| {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(job());
        });
    };
    for site in &SITES {
        let names = names.clone();
        ask(Box::new(move || on_page(site, &names).into_iter().collect()));
    }
    for search in [musica, netease] {
        let (q, t, a) = (query.clone(), title.to_string(), artist.to_string());
        ask(Box::new(move || search(&q, &t, &a)));
    }
    if let Some((t, a)) = names.first().cloned() {
        ask(Box::new(move || ovh(&t, &a).into_iter().collect()));
    }
    drop(tx);

    let mut out: Vec<Found> = Vec::new();
    let mut until = Instant::now() + Duration::from_secs(20);
    let mut sure = false;
    while let Ok(l) = rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
        out.extend(l);
        if !sure && out.iter().any(|f| f.source != OVH && is_the_song(f, title, artist)) {
            sure = true;
            until = until.min(Instant::now() + Duration::from_millis(2500));
        }
    }
    if sure {
        return (out, true);
    }
    // last, a chart without its chords
    let chart = |source: &'static str, h: SearchHit| {
        let words = tidy(&chart_words(&webimport::extract(&fetch(&h.url).ok()?).ok()?));
        enough(&words).then(|| Found { title: h.title, artist: h.artist, text: words, source, ..Default::default() })
    };
    let one = listed.into_iter().find(|h| right(h) && !h.url.is_empty()).and_then(|h| chart("Cifra Club", h));
    let one = one.or_else(|| {
        let hits = webimport::search_ug(&query).ok()?;
        chart("Ultimate Guitar", hits.into_iter().find(|h| h.kind != "Tabs" && right(h))?)
    });
    let reached = reached || !out.is_empty() || one.is_some();
    out.extend(one);
    (out, reached)
}

/// The names a site may have the song under: the right ones, or, when they
/// are not known, what was typed and its small variations.
fn spellings(known: Option<Names>, t: &str, a: &str) -> Vec<Names> {
    let mut out: Vec<Names> = known.clone().into_iter().collect();
    if a.is_empty() {
        // "Garota Atrevida dos Irmãos Verdade", "Contentores - Xutos"
        let l: Vec<&str> = t.split_whitespace().collect();
        let cuts = (1..l.len().saturating_sub(1)).rev().filter(|&i| JOINS.contains(&l[i].to_lowercase().as_str()) || ["-", "–"].contains(&l[i]));
        out.extend(cuts.map(|i| (l[..i].join(" "), l[i + 1..].join(" "))));
        out.truncate(3);
    } else {
        out.push((t.to_string(), a.to_string()));
    }
    // Vagalume has Irmãos Verdades as "irmaos-verdade"
    let Some(base) = out.first().cloned() else { return out };
    let other = base.1.strip_suffix('s').map_or_else(|| format!("{}s", base.1), str::to_string);
    out.push((base.0.clone(), other));
    // "D.A.M.A" is "dama" in some sites
    let w = words(&base.1);
    if w.len() > 1 && w.iter().all(|x| x.len() == 1) {
        out.push((base.0, w.concat()));
    }
    let mut seen: Vec<String> = Vec::new();
    out.retain(|(t, a)| {
        let k = format!("{}/{}", slug(t, "-"), slug(a, "-"));
        let new = !seen.contains(&k) && !k.starts_with('/') && !k.ends_with('/');
        seen.push(k);
        new
    });
    out
}

/// The song in one site, under the first name that has it.
fn on_page(site: &Site, names: &[Names]) -> Option<Found> {
    names.iter().find_map(|(t, a)| {
        let html = fetch_quick(&(site.page)(t, a)).ok()?;
        let text = read_page(site, &html, t, a)?;
        // written as the site writes them: "garota atrevida" is "Garota Atrevida"
        let name = page_title(&html).unwrap_or_default();
        let proper = |s: &str| name.split(['|', '\n']).flat_map(|x| x.split(" - ")).map(str::trim).find(|x| singular(x) == singular(s)).unwrap_or(s).to_string();
        Some(Found { title: proper(t), artist: proper(a), text, source: site.name, ..Default::default() })
    })
}

/// What the page says it is.
fn page_title(html: &str) -> Option<String> {
    Some(decode_entities(html.split_once("<title")?.1.split_once('>')?.1.split("</title>").next()?))
}

/// The lyrics in a page, if the page says it is of this song (some sites
/// answer with their front page when they do not have it).
fn read_page(site: &Site, html: &str, title: &str, artist: &str) -> Option<String> {
    let name = singular(&page_title(html)?);
    let glued = name.concat();
    let there = |s: &str| singular(s).iter().all(|w| name.contains(w)) || glued.contains(&singular(s).concat());
    if !there(title) || !there(artist) {
        return None;
    }
    let (inside, _) = element(html, site.mark).or_else(|| element(html, &quoted(site.mark)))?;
    let mut inside = inside.to_string();
    for b in site.but {
        inside = without(&inside, b);
    }
    let text = tidy(&page_words(&inside));
    let text = only_sung(&text);
    enough(&text).then_some(text)
}

/// Without who wrote it ("Songwriters: …", "© …") nor the signature of who
/// typed it ("-Kardiala-").
fn only_sung(text: &str) -> String {
    let credit = |l: &str| {
        let low = l.to_lowercase();
        ["songwriter", "writer(s):", "written by", "compositor", "autor:", "autores:", "composição:"].iter().any(|c| low.starts_with(c))
            || (low.contains('©') || low.contains("publ.")) && ["music", "publ", "ltd"].iter().any(|w| low.contains(w))
    };
    let signature = |l: &str| l.len() > 2 && l.starts_with('-') && l.ends_with('-') && !l.contains(' ');
    let mut out: Vec<String> = Vec::new();
    for stanza in text.split("\n\n") {
        let l: Vec<&str> = stanza.lines().collect();
        // the names after "Songwriters:" may take more than one line
        if l.first().is_some_and(|l| credit(l)) && l.len() <= 4 {
            continue;
        }
        let l: Vec<&str> = l.into_iter().filter(|l| !credit(l) && !signature(l)).collect();
        if !l.is_empty() {
            out.push(l.join("\n"));
        }
    }
    out.join("\n\n")
}

/// `id=lyrics` written `id="lyrics"`.
fn quoted(mark: &str) -> String {
    mark.split_once('=').map_or(String::new(), |(k, v)| format!("{k}=\"{}\"", v.trim_matches(['"', '\''])))
}

/// More than a "we do not have this one yet".
fn enough(text: &str) -> bool {
    text.lines().filter(|l| !l.is_empty()).count() >= 4
}

/// The text of a piece of a page; a paragraph is a stanza.
fn page_words(html: &str) -> String {
    html_to_text(&html.replace("</p>", "</p><br>"))
}

/// The inside of the first tag with `mark` written in it, up to where that
/// same tag closes, and where the whole element is.
fn element<'a>(html: &'a str, mark: &str) -> Option<(&'a str, std::ops::Range<usize>)> {
    if mark.is_empty() {
        return None;
    }
    let mut from = 0;
    loop {
        // tag by tag, each read once, however the page is made (a tag with "<"
        // inside a value is passed over)
        let start = from + html[from..].find('<')?;
        let end = start + 1 + html[start + 1..].find(['<', '>'])?;
        if html[end..].starts_with('<') {
            from = end;
            continue;
        }
        let head = &html[start..=end];
        let tag: String = head[1..].chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
        let marked = if mark.starts_with('<') { head.starts_with(mark) } else { head.contains(mark) };
        if !marked || tag.is_empty() || tag == "script" || tag == "style" {
            from = end + 1;
            continue;
        }
        let (open, close) = (format!("<{tag}"), format!("</{tag}"));
        let mut depth = 1;
        let mut i = end + 1;
        let body = i;
        while let Some(k) = html[i..].find('<') {
            let j = i + k;
            let rest = &html[j..];
            let whole = |t: &str| rest.starts_with(t) && !rest[t.len()..].starts_with(|c: char| c.is_ascii_alphanumeric());
            if rest.starts_with("<script") {
                i = j + rest.find("</script").unwrap_or(rest.len() - 1) + 1;
                continue;
            }
            if whole(&close) {
                depth -= 1;
                if depth == 0 {
                    return Some((&html[body..j], start..j + rest.find('>').map_or(rest.len(), |x| x + 1)));
                }
            } else if whole(&open) {
                depth += 1;
            }
            i = j + 1;
        }
        return None;
    }
}

/// The page without the elements that have `mark` in their tag.
fn without(html: &str, mark: &str) -> String {
    let (mut out, mut rest) = (String::with_capacity(html.len()), html);
    while let Some((_, r)) = element(rest, mark) {
        out += &rest[..r.start];
        rest = &rest[r.end..];
    }
    out + rest
}

fn json(url: &str) -> serde_json::Value {
    fetch_quick(url).ok().and_then(|b| serde_json::from_str(&b).ok()).unwrap_or_default()
}

/// Of what a search found (title, artist, where), the song asked for.
fn chosen(hits: Vec<(String, String, String)>, title: &str, artist: &str) -> Option<(String, String, String)> {
    hits.into_iter().find(|(t, a, at)| !at.is_empty() && is_the_song(&Found { title: t.clone(), artist: a.clone(), ..Default::default() }, title, artist))
}

fn musica(query: &str, title: &str, artist: &str) -> Vec<Found> {
    let one = || {
        let list = fetch_quick(&format!("https://www.musica.com/letras.asp?t2={}", url_encode(query))).ok()?;
        let (t, a, at) = chosen(musica_hits(&list), title, artist)?;
        let text = read_musica(&fetch_quick(&at).ok()?)?;
        Some(Found { title: t, artist: a, text, source: "Musica.com", ..Default::default() })
    };
    one().into_iter().collect()
}

/// `<a href="…letras.asp?letra=1"><b>Artist</b><br>Title</a>`
fn musica_hits(html: &str) -> Vec<(String, String, String)> {
    let one = |x: &str| {
        let id: String = x.chars().take_while(|c| c.is_ascii_digit()).collect();
        let link = html_to_text(x.split_once('>')?.1.split("</a>").next()?);
        let mut l = link.lines().map(str::trim).filter(|l| !l.is_empty());
        let (a, t) = (l.next()?.to_string(), l.next()?.to_string());
        Some((t, a, format!("https://www.musica.com/letras.asp?letra={id}")))
    };
    html.split("letras.asp?letra=").skip(1).filter_map(one).collect()
}

fn read_musica(html: &str) -> Option<String> {
    let (inside, _) = element(html, "id=\"letra\"")?;
    Some(tidy(&page_words(&without(&without(inside, "<h2"), "class=\"btnaz\"")))).filter(|t| enough(t))
}

fn netease(query: &str, title: &str, artist: &str) -> Vec<Found> {
    let v = json(&format!("https://music.163.com/api/search/get?s={}&type=1&limit=5", url_encode(query)));
    let one = || {
        let (t, a, id) = chosen(netease_hits(&v), title, artist)?;
        let l = json(&format!("https://music.163.com/api/song/lyric?id={id}&lv=1"));
        let text = untimed(l["lrc"]["lyric"].as_str()?);
        enough(&text).then(|| Found { title: t, artist: a, text, source: "NetEase", ..Default::default() })
    };
    one().into_iter().collect()
}

fn netease_hits(v: &serde_json::Value) -> Vec<(String, String, String)> {
    let songs = v["result"]["songs"].as_array().cloned().unwrap_or_default();
    let one = |x: &serde_json::Value| {
        let who: Vec<&str> = x["artists"].as_array()?.iter().filter_map(|a| a["name"].as_str()).collect();
        Some((x["name"].as_str()?.to_string(), who.join(", "), x["id"].as_u64()?.to_string()))
    };
    songs.iter().filter_map(one).collect()
}

/// "[00:12.30]Olá" → "Olá", without the lines that say who wrote it.
fn untimed(lrc: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for l in lrc.lines() {
        let mut l = l.trim();
        while let Some((time, r)) = l.strip_prefix('[').and_then(|x| x.split_once(']')) {
            if !time.starts_with(|c: char| c.is_ascii_digit()) && !time.contains(':') {
                break;
            }
            l = r.trim();
        }
        let chinese = |s: &str| s.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c));
        if l.split_once([':', '：']).is_some_and(|(who, _)| chinese(who)) {
            continue;
        }
        out.push(l);
    }
    tidy(&out.join("\n"))
}

fn ovh(t: &str, a: &str) -> Option<Found> {
    let path = |s: &str| url_encode(s).replace('+', "%20");
    let text = read_ovh(&fetch_quick(&format!("https://api.lyrics.ovh/v1/{}/{}", path(a), path(t))).ok()?)?;
    Some(Found { title: t.into(), artist: a.into(), text, source: OVH, ..Default::default() })
}

fn read_ovh(body: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    let text = v["lyrics"].as_str()?;
    // it sometimes begins with "Paroles de la chanson … par …"
    let text = if text.starts_with("Paroles de la chanson") { text.split_once('\n')?.1 } else { text };
    Some(tidy(text)).filter(|t| !t.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(name: &str) -> &'static Site {
        SITES.iter().find(|s| s.name == name).unwrap()
    }

    fn read(name: &str, title: &str, inside: &str) -> Option<String> {
        read_page(site(name), &format!("<html><title> {title} </title><body><div>x</div>{inside}<div>y</div>"), "Noite", "Banda Ã")
    }

    #[test]
    fn the_addresses() {
        let at = |n: &str| (site(n).page)("Don't Fly", "Irmãos Verdades");
        assert_eq!(at("Vagalume"), "https://www.vagalume.com.br/irmaos-verdades/dont-fly.html");
        assert_eq!(at("Tekstowo"), "https://www.tekstowo.pl/piosenka,irmaos_verdades,don_t_fly.html");
        assert_eq!(at("eLyrics"), "https://www.elyrics.net/read/i/irmaos-verdades-lyrics/dont-fly-lyrics.html");
        assert_eq!(at("Lyrics On Demand"), "https://www.lyricsondemand.com/i/irmaosverdadeslyrics/dontflylyrics.html");
        assert_eq!((place("LRCLIB"), place("Vagalume"), place(OVH)), (0, 1, 15));
    }

    #[test]
    fn the_names_tried() {
        let n = |k: Option<(&str, &str)>, t: &str, a: &str| spellings(k.map(|(t, a)| (t.into(), a.into())), t, a).into_iter().map(|x| x.1).collect::<Vec<_>>();
        assert_eq!(n(Some(("Garota Atrevida", "Irmãos Verdades")), "garota atrevida", "irmaos verdade"), ["Irmãos Verdades", "irmaos verdade"]);
        assert_eq!(n(None, "Noite", "D.A.M.A"), ["D.A.M.A", "D.A.M.As", "dama"]);
        assert!(n(None, "Noite", "").is_empty());
        assert_eq!(n(None, "garota atrevida dos irmaos verdade", ""), ["irmaos verdade", "irmaos verdades"]);
        assert_eq!(n(None, "Porto de Abrigo - Banda", "")[0], "Banda");
    }

    #[test]
    fn pages_are_read() {
        let four = "Um,\ndois.\n\nRefrão:\ntrês\nquatro";
        assert_eq!(read("Vagalume", "Noite - Banda &#227; - VAGALUME", "<div id=lyrics data-x=y>Um,<br>dois.<br><br>Refr&#227;o: tr&#234;s<br>quatro</div>").as_deref(), Some(four));
        assert_eq!(read("Letras.com.br", "Noite | Banda ã - LETRAS", "<section class=\"lyrics-section\"><p>Um,<br/>dois.</p>\n<p>[Refrão]<br/>três<br/>quatro<br/>-Alguem-</p></section>").as_deref(), Some(four));
        assert_eq!(read("Paroles.net", "Paroles Noite par Banda ã", "<article class=\"lyrics\" id=x><h2>Noite</h2><div>Um,<br>dois.<br><br></div><div><script>if(a<b){'</article>'}</script></div><div>[Refrão]<br>três<br>quatro</div></article>").as_deref(), Some(four));
        assert_eq!(read("eLyrics", "NOITE Lyrics - BANDA Ã", "<div id='inlyr' class=x>Songwriters: Alguém, <br>Outro;<br><br>Um,<br>dois.<div><div>pub</div></div><br><br>[Refrão]<br>três<br>quatro</div>").as_deref(), Some(four));
        assert_eq!(read("KBoing", "Noite - Banda ã", "<span id=\"lyricpage\"><br><b>Noite</b><br>Um,<br>dois.<br><br>[Refrão]<br>três<br>quatro</span>").as_deref(), Some(four));
        // the front page, another song, no words yet
        assert_eq!(read("Vagalume", "Letras de músicas", "<div id=lyrics>1<br>2<br>3<br>4</div>"), None);
        assert_eq!(read("Vagalume", "Dia - Banda ã", "<div id=lyrics>1<br>2<br>3<br>4</div>"), None);
        assert_eq!(read("Vagalume", "Noite - Banda ã", "<div id=lyrics>Letra indisponível</div>"), None);
        assert_eq!(read("Vagalume", "Noite - Banda ã", ""), None);
    }

    #[test]
    fn hostile_pages_are_read_quickly() {
        let start = std::time::Instant::now();
        assert_eq!(without(&"<b></b>".repeat(800_000), "<b>"), "");
        for page in ["< id=x ", "<script id=x ", "<a id=x ", "id=x "] {
            without(&format!("<p>{}", page.repeat(400_000)), "id=x");
        }
        without(&format!("<{}>{}", "p".repeat(2_000_000), "id=x ".repeat(400_000)), "id=x");
        assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
        assert!(SITES.iter().all(|s| (s.page)("a", "b").starts_with("https://")));
    }

    #[test]
    fn searches_are_read() {
        assert_eq!(musica_hits("<a href=\"https://www.musica.com/letras.asp?letra=12\"><b>Banda</b><br>Noite</a> <a href=\"letras.asp?letra=3\">só</a>"), [("Noite".into(), "Banda".into(), "https://www.musica.com/letras.asp?letra=12".into())]);
        assert_eq!(read_musica("<div id=\"letra\"><h2>Noite</h2><div><a class=\"btnaz\">Traducida</a></div><p>Um<br>dois</p><p>três<br>quatro</p></div>").as_deref(), Some("Um\ndois\n\ntrês\nquatro"));
        assert_eq!(untimed("[by:x]\n[00:00.00] 作词 : Alguém\n[00:01.10]Um\n[00:02.00][00:09.00]dois\n[00:03]\n[00:04.5]três"), "Um\ndois\n\ntrês");
        assert_eq!(read_ovh(r#"{"lyrics":"Paroles de la chanson T par A\r\num\ndois"}"#).as_deref(), Some("um\ndois"));
        assert_eq!(read_ovh(r#"{"error":"No lyrics found"}"#), None);
    }

    /// Each site by itself: `cargo test --lib live_sites -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_sites() {        let songs = [("Yellow", "Coldplay"), ("Garota Atrevida", "Irmãos Verdades")];
        let jobs: Vec<_> = songs
            .iter()
            .flat_map(|&(t, a)| {
                let q = format!("{t} {a}");
                let mut l: Vec<(&str, std::thread::JoinHandle<Vec<Found>>)> = Vec::new();
                let names = spellings(None, t, a);
                for s in &SITES {
                    let names = names.clone();
                    l.push((s.name, std::thread::spawn(move || on_page(s, &names).into_iter().collect())));
                }
                for (n, f) in [("Musica.com", musica as fn(&str, &str, &str) -> Vec<Found>), ("NetEase", netease)] {
                    let q = q.clone();
                    l.push((n, std::thread::spawn(move || f(&q, t, a))));
                }
                l.push((OVH, std::thread::spawn(move || ovh(t, a).into_iter().collect())));
                l.into_iter().map(move |(n, j)| (t, n, j))
            })
            .collect();
        let mut yellow = 0;
        for (t, n, j) in jobs {
            let r = j.join().unwrap();
            yellow += (t == "Yellow" && !r.is_empty()) as usize;
            let show = r.first().map(|f| {
                let l: Vec<&str> = f.text.lines().collect();
                (l.len(), f.text.matches("\n\n").count(), l[..2].join(" / "), l[l.len() - 2..].join(" / "))
            });
            println!("{t} · {n}: {show:?}");
        }
        assert!(yellow >= 12, "{yellow}");
    }
}
