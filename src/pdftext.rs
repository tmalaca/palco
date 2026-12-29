//! Songs from a PDF's text: the text is read with its position and size, then
//! titles (the big lines), artists, key/capo/tempo lines, section names, chord
//! lines and lyrics are recognised, one song after another. Chords written above
//! the lyrics are put inside the lyric at the letter they sit over. A PDF made of
//! pictures only (a scan) or of music notation gives no songs, and is then kept
//! as sheet music.

use hayro::hayro_interpret::font::{Glyph as PdfGlyph, GlyphRun};
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::kurbo::{Affine, BezPath, Point};
use hayro::hayro_interpret::{
    interpret_page, BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps, InterpreterCache, InterpreterSettings, SoftMask,
};

/// One character on a page (PDF units, y measured down from the top).
#[derive(Clone, Debug)]
struct Ch {
    x: f32,
    y: f32,
    w: f32,
    size: f32,
    text: String,
}

#[derive(Default)]
struct Collector {
    chars: Vec<Ch>,
    paths: usize,
    unknown: usize,
    page_h: f32,
}

impl<'a> Device<'a> for Collector {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {
        self.paths += 1;
    }
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode, _: bool, _: bool) {}
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        for g in run.glyphs() {
            let t = props.transform * g.transform();
            let [a, b, c, d, _, _] = t.as_coeffs();
            let p = t * Point::ORIGIN;
            // glyph space has 1000 units per em
            let size = (c.hypot(d) * 1000.0) as f32;
            let adv = match &**g {
                PdfGlyph::Outline(o) => o.advance_width().unwrap_or(500.0),
                PdfGlyph::Type3(_) => 500.0,
            };
            let w = (adv as f64 * a.hypot(b)) as f32;
            let text = match g.as_unicode() {
                Some(BfString::Char(ch)) => ch.to_string(),
                Some(BfString::String(s)) => s,
                None => {
                    self.unknown += 1;
                    continue;
                }
            };
            // music-notation fonts use the private-use area
            if text.chars().any(|ch| ('\u{E000}'..='\u{F8FF}').contains(&ch)) {
                self.unknown += 1;
                continue;
            }
            if size < 1.0 {
                continue;
            }
            self.chars.push(Ch { x: p.x as f32, y: self.page_h - p.y as f32, w, size, text });
        }
    }
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

/// A line of text with each character's position.
#[derive(Clone, Debug)]
struct Line {
    page: usize,
    y: f32,
    size: f32,
    page_h: f32,
    /// (x, character) — spaces included where the gaps are
    chars: Vec<(f32, char)>,
    text: String,
}

impl Line {
    /// Words with the x where each starts.
    fn words(&self) -> Vec<(f32, String)> {
        let mut out: Vec<(f32, String)> = Vec::new();
        let mut cur: Option<(f32, String)> = None;
        for (x, c) in &self.chars {
            if c.is_whitespace() {
                if let Some(w) = cur.take() {
                    out.push(w);
                }
            } else {
                match &mut cur {
                    Some((_, s)) => s.push(*c),
                    None => cur = Some((*x, c.to_string())),
                }
            }
        }
        if let Some(w) = cur {
            out.push(w);
        }
        out
    }
}

/// Read every page's characters and group them into lines.
fn read_lines(bytes: &[u8]) -> Option<(Vec<Line>, usize, usize, usize)> {
    let pdf = hayro::hayro_syntax::Pdf::new(bytes.to_vec()).ok()?;
    let cache = InterpreterCache::new();
    let settings = InterpreterSettings::default();
    let mut lines = Vec::new();
    let (mut paths, mut unknown, mut known) = (0, 0, 0);
    for (pi, page) in pdf.pages().iter().enumerate() {
        let crop = page.intersected_crop_box();
        let bbox = hayro::hayro_interpret::kurbo::Rect::new(crop.x0, crop.y0, crop.x1, crop.y1);
        let mut dev = Collector { page_h: crop.y1 as f32, ..Default::default() };
        let mut ctx = Context::new(Affine::IDENTITY, bbox, &cache, page.xref(), settings.clone());
        interpret_page(page, &mut ctx, &mut dev);
        paths += dev.paths;
        unknown += dev.unknown;
        known += dev.chars.len();
        let page_h = (crop.y1 - crop.y0) as f32;
        let mut chars = dev.chars;
        chars.sort_by(|a, b| a.y.total_cmp(&b.y));
        // rows: characters whose baselines are close
        let mut rows: Vec<Vec<Ch>> = Vec::new();
        for c in chars {
            match rows.last_mut() {
                Some(r) if (c.y - r[0].y).abs() < 0.4 * r[0].size.max(c.size) => r.push(c),
                _ => rows.push(vec![c]),
            }
        }
        for mut r in rows {
            r.sort_by(|a, b| a.x.total_cmp(&b.x));
            let size = {
                let mut s: Vec<f32> = r.iter().filter(|c| !c.text.trim().is_empty()).map(|c| c.size).collect();
                s.sort_by(|a, b| a.total_cmp(b));
                s.get(s.len() / 2).copied().unwrap_or(r[0].size)
            };
            let mut out: Vec<(f32, char)> = Vec::new();
            let mut end: Option<f32> = None;
            for c in &r {
                if let Some(e) = end {
                    let gap = c.x - e;
                    let last_space = out.last().map(|(_, ch)| ch.is_whitespace()).unwrap_or(true);
                    if gap > 0.18 * size && !last_space && !c.text.starts_with(char::is_whitespace) {
                        out.push((e, ' '));
                    }
                }
                let n = c.text.chars().count().max(1) as f32;
                for (k, ch) in c.text.chars().enumerate() {
                    out.push((c.x + c.w * k as f32 / n, ch));
                }
                end = Some(c.x + c.w);
            }
            let text: String = out.iter().map(|(_, c)| *c).collect();
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            if text.is_empty() {
                continue;
            }
            lines.push(Line { page: pi, y: r[0].y, size, page_h, chars: out, text });
        }
    }
    Some((lines, paths, unknown, known))
}

// ------------------------------------------------------------ recognising lines

/// Section names (lower case, no accents, hyphens as spaces) in Portuguese,
/// English, Spanish and French, singular and plural.
const SECTION_NAMES: [&str; 74] = [
    "verse", "verses", "verso", "versos", "estrofe", "estrofes", "estrofa", "estrofas", "strophe", "couplet", "chorus", "refrao", "refroes", "refrain", "coro",
    "estribillo", "bridge", "ponte", "pont", "puente", "pre chorus", "prechorus", "pre", "pre refrao", "prerefrao", "pre refrain", "pre coro", "precoro",
    "pre estribillo", "post chorus", "postchorus", "pos refrao", "pos chorus", "pos coro", "post coro", "intro", "introducao", "introduccion", "introduction",
    "entrada", "outro", "final", "fim", "fin", "ending", "end", "finale", "tag", "interlude", "interludio", "intermedio", "solo", "instrumental", "coda",
    "riff", "vamp", "hook", "breakdown", "rap", "parte", "part", "partie", "chant", "canto", "recitativo", "recitado", "falado", "spoken", "turnaround",
    "ad lib", "adlib", "passagem", "bridge chorus", "refrao final",
];

/// Short codes written in capitals: "V1", "C", "PC", "CH2", "BR" (OpenSong style).
const SECTION_CODES: [&str; 12] = ["V", "C", "CH", "PC", "PRE", "B", "BR", "R", "T", "I", "O", "P"];

/// Numbers, ordinals and repeat marks around a section name: "1", "2x", "x3",
/// "1ª", "2nd", "segunda", "último", "bis".
fn is_section_marker(w: &str) -> bool {
    const WORDS: [&str; 34] = [
        "primeira", "primeiro", "segunda", "segundo", "terceira", "terceiro", "quarta", "quarto", "quinta", "quinto", "ultima", "ultimo", "first", "second",
        "third", "fourth", "fifth", "last", "primer", "primera", "tercer", "tercera", "premier", "premiere", "deuxieme", "troisieme", "dernier", "derniere",
        "bis", "repeat", "repetir", "repete", "a", "b",
    ];
    let w = w.trim_matches(|c| c == '(' || c == ')' || c == '.' || c == ',');
    if w.is_empty() || WORDS.contains(&w) {
        return true;
    }
    let digits = w.trim_start_matches('x').trim_end_matches('x');
    if !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) {
        return true; // "2", "x2", "2x"
    }
    // "1a", "2o", "1st", "2nd", "3rd", "4th", "2e", "2eme"
    let n = w.trim_start_matches(|c: char| c.is_ascii_digit());
    n.len() < w.len() && ["a", "o", "st", "nd", "rd", "th", "e", "eme", "er", "re"].contains(&n)
}

/// Lower case, accents off, "ª/º" as letters, hyphens and slashes as spaces.
pub(crate) fn fold(s: &str) -> String {
    s.chars()
        .flat_map(|c| c.to_lowercase())
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'ª' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'º' | '°' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            '-' | '_' | '/' | '–' => ' ',
            c => c,
        })
        .collect()
}

/// "Verse 1", "[Chorus]", "Refrão:", "PONTE", "Pré-Refrão", "1ª Estrofe",
/// "Refrão (x2)", "Último Refrão", "V1" → the section name.
pub(crate) fn section_name(t: &str) -> Option<String> {
    let s = t.trim().trim_matches(|c| c == '[' || c == ']' || c == '(' || c == ')').trim();
    let s = s.strip_suffix(':').unwrap_or(s).trim();
    if s.is_empty() || s.chars().count() > 30 {
        return None;
    }
    let words: Vec<&str> = s.split_whitespace().collect();
    if words.len() > 5 {
        return None;
    }
    // capital codes: "V1", "PC", "C2"
    if words.len() == 1 {
        let code = s.trim_end_matches(|c: char| c.is_ascii_digit());
        if SECTION_CODES.contains(&code) && (code.len() > 1 || code.len() < s.len() || matches!(code, "V" | "R" | "T" | "I" | "O" | "P")) {
            return Some(s.to_string());
        }
    }
    // the name once numbers, ordinals and repeat marks are taken away
    let folded = fold(s);
    let mut toks: Vec<&str> = folded.split_whitespace().collect();
    let all = toks.join(" ");
    toks.retain(|w| !is_section_marker(w));
    let core = toks.join(" ").replace(['.', ',', ':'], "");
    let core = core.trim();
    let known = |n: &str| SECTION_NAMES.contains(&n) || SECTION_NAMES.contains(&n.trim_end_matches('s'));
    if (!core.is_empty() && known(core)) || (core.is_empty() && known(&all)) {
        return Some(s.to_string());
    }
    // "Refrão Final", "Final Chorus", "Verso Final"
    if let Some(c) = core.strip_suffix(" final").or_else(|| core.strip_prefix("final ")) {
        if known(c) {
            return Some(s.to_string());
        }
    }
    // short label ending with ":" ("Coda:", "Rap:")
    if t.trim().ends_with(':') && words.len() <= 3 && !crate::song::is_chord_line(s) && s.chars().count() <= 20 {
        return Some(s.to_string());
    }
    None
}

#[derive(Default, Clone, Debug, PartialEq)]
struct Meta {
    key: Option<String>,
    capo: Option<String>,
    tempo: Option<String>,
    time: Option<String>,
}

fn is_key(s: &str) -> bool {
    let s = s.trim();
    let mut it = s.chars();
    matches!(it.next(), Some('A'..='G')) && it.as_str().chars().all(|c| matches!(c, '#' | 'b' | 'm' | '♯' | '♭')) && s.chars().count() <= 4
}

/// A line of key / capo / tempo / time facts ("Key: G  ·  Capo 2  ·  90 BPM  ·  4/4").
fn meta_line(t: &str) -> Option<Meta> {
    meta_parts(t).or_else(|| meta_parts(&split_facts(t)))
}

/// "Tom: G Capo 2 72 BPM" → "Tom: G | Capo 2 | 72 BPM" (facts written with spaces only).
fn split_facts(t: &str) -> String {
    const LABELS: [&str; 16] = ["key", "tom", "tonalidade", "tono", "tonalité", "tonalite", "tonart", "capo", "cejilla", "capotraste", "tempo", "bpm", "time", "compasso", "compás", "mesure"];
    let words: Vec<&str> = t.split_whitespace().collect();
    let mut parts: Vec<Vec<&str>> = Vec::new();
    for (i, w) in words.iter().enumerate() {
        let low = w.to_lowercase();
        let low = low.trim_end_matches(':');
        let prev_label = i > 0 && LABELS.contains(&words[i - 1].to_lowercase().trim_end_matches(':'));
        let starts = parts.is_empty()
            || LABELS.contains(&low) && !(low == "bpm" && words[i - 1].chars().all(|c| c.is_ascii_digit()))
            || (!prev_label && w.chars().all(|c| c.is_ascii_digit()) && words.get(i + 1).map(|n| n.eq_ignore_ascii_case("bpm")).unwrap_or(false))
            || (!prev_label && w.contains('/') && w.split('/').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())) && !words[i - 1].eq_ignore_ascii_case("in") && !words[i - 1].eq_ignore_ascii_case("em") && !words[i - 1].eq_ignore_ascii_case("en"));
        if starts {
            parts.push(vec![w]);
        } else {
            parts.last_mut().unwrap().push(w);
        }
    }
    parts.iter().map(|p| p.join(" ")).collect::<Vec<_>>().join(" | ")
}

fn meta_parts(t: &str) -> Option<Meta> {
    let mut m = Meta::default();
    let parts: Vec<&str> = t.split(['·', '|', ',', ';', '•']).map(|p| p.trim()).filter(|p| !p.is_empty()).collect();
    if parts.is_empty() {
        return None;
    }
    let mut any = false;
    for p in parts {
        let low = p.to_lowercase();
        let num = |s: &str| -> Option<String> {
            let d: String = s.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit() || *c == '.').collect();
            (!d.is_empty()).then_some(d)
        };
        let after = |s: &str| s.trim_start_matches(|c: char| c.is_alphabetic() || c == 'é' || c == 'á').trim_start_matches([':', '-', ' ', '=']).trim().to_string();
        let words: Vec<&str> = low.split_whitespace().collect();
        let head = words.first().copied().unwrap_or("").trim_end_matches(':');
        if ["key", "tom", "tonalidade", "tono", "tonalité", "tonalite", "tonart"].contains(&head) {
            let v = after(p);
            let v = v.strip_prefix("of ").unwrap_or(&v).trim().to_string();
            if is_key(&v) {
                m.key = Some(v);
                any = true;
                continue;
            }
            return None;
        }
        if ["capo", "cejilla", "capotraste"].contains(&head) {
            m.capo = num(&low);
            any |= m.capo.is_some();
            m.capo.as_ref()?;
            continue;
        }
        if ["tempo", "bpm"].contains(&head) {
            m.tempo = num(&low);
            m.tempo.as_ref()?;
            any = true;
            continue;
        }
        if words.len() == 2 && words[1] == "bpm" && num(words[0]).is_some() {
            m.tempo = num(words[0]);
            any = true;
            continue;
        }
        if ["time", "compasso", "compás", "compas", "mesure"].contains(&head) {
            let v = after(p);
            if v.contains('/') {
                m.time = Some(v);
                any = true;
                continue;
            }
            return None;
        }
        // "68 BPM in 3/4", "90 BPM em 4/4"
        if words.len() == 4 && words[1] == "bpm" && words[3].contains('/') {
            m.tempo = num(words[0]);
            m.time = Some(words[3].to_string());
            any = true;
            continue;
        }
        if let Some((a, b)) = low.split_once('/') {
            if a.trim().parse::<u32>().is_ok() && b.trim().parse::<u32>().is_ok() && low.len() <= 5 {
                m.time = Some(low.clone());
                any = true;
                continue;
            }
        }
        // a duration ("3:30") goes along with the facts
        if let Some((a, b)) = low.split_once(':') {
            if a.parse::<u32>().is_ok() && b.len() == 2 && b.parse::<u32>().is_ok() {
                continue;
            }
        }
        return None;
    }
    any.then_some(m)
}

fn is_page_number(t: &str) -> bool {
    let low = t.to_lowercase();
    let low = low.trim();
    low.chars().all(|c| c.is_ascii_digit() || c == '/' || c == ' ' || c == '-')
        || ["page ", "página ", "pág. ", "pag. ", "seite "].iter().any(|p| low.starts_with(p) && low[p.len()..].trim().chars().all(|c| c.is_ascii_digit() || c == '/' || c == ' '))
}

/// Chords written above a lyric, put inside it at the letter each one sits over.
fn merge(chords: &Line, lyric: &Line) -> String {
    let words = chords.words();
    let mut out: Vec<char> = Vec::new();
    let mut ci = 0;
    let lc = &lyric.chars;
    for (k, (x, c)) in lc.iter().enumerate() {
        let next_x = lc.get(k + 1).map(|n| n.0).unwrap_or(f32::MAX);
        while ci < words.len() && words[ci].0 < next_x - 0.05 * lyric.size && (words[ci].0 < x + (next_x - x) * 0.5 || k == 0 && words[ci].0 < *x) {
            out.push('[');
            out.extend(words[ci].1.chars());
            out.push(']');
            ci += 1;
        }
        out.push(*c);
    }
    // chords after the end of the lyric
    while ci < words.len() {
        if out.last().map(|c| *c != ' ').unwrap_or(false) {
            out.push(' ');
        }
        out.push('[');
        out.extend(words[ci].1.chars());
        out.push(']');
        ci += 1;
    }
    let s: String = out.into_iter().collect();
    s.trim_end().to_string()
}

/// Chords written above tablature: a line of their own, each chord at the
/// column of the string it sits over.
fn above_tab(chords: &Line, staff: &Line) -> String {
    let blank = staff.chars.iter().take_while(|c| c.1.is_whitespace()).count();
    let xs: Vec<f32> = staff.chars[blank..].iter().map(|c| c.0).collect();
    let wide = ((xs[xs.len() - 1] - xs[0]) / (xs.len() - 1).max(1) as f32).max(0.1);
    let (mut out, mut col, mut p) = (String::new(), 0, 0);
    for (k, (x, c)) in chords.words().iter().enumerate() {
        // both go from left to right
        while p < xs.len() && xs[p] <= x - wide * 0.5 {
            p += 1;
        }
        let at = if p < xs.len() {
            p
        } else {
            // a file may put text any distance off the page
            xs.len() - 1 + (((x - xs[xs.len() - 1]) / wide).round() as usize).min(200)
        };
        let at = at.max(if k == 0 { 0 } else { col + 1 });
        out += &" ".repeat(at - col);
        out += &format!("[{c}]");
        col = at + c.chars().count();
    }
    out
}

#[derive(Default, Debug)]
struct Draft {
    title: String,
    title_size: f32,
    artist: String,
    meta: Meta,
    body: Vec<Line>,
}

impl Draft {
    fn has_chords(&self) -> bool {
        self.body.iter().any(|l| crate::song::is_chord_line(&l.text))
    }

    /// `body_size`: the usual text size; `pitch`: the usual distance between lines.
    fn text(&self, body_size: f32, pitch: f32) -> String {
        let blank_gap = (2.1 * body_size).max(1.6 * pitch);
        let pair_gap = (2.2 * body_size).max(1.6 * pitch);
        let mut out = String::new();
        out += self.title.trim();
        out.push('\n');
        if !self.artist.is_empty() {
            out += self.artist.trim();
            out.push('\n');
        }
        if let Some(k) = &self.meta.key {
            out += &format!("Key: {k}\n");
        }
        if let Some(c) = &self.meta.capo {
            out += &format!("Capo: {c}\n");
        }
        if let Some(t) = &self.meta.tempo {
            out += &format!("Tempo: {t}\n");
        }
        if let Some(t) = &self.meta.time {
            out += &format!("Time: {t}\n");
        }
        out.push('\n');
        let mut body: Vec<String> = Vec::new();
        let mut i = 0;
        let mut prev: Option<&Line> = None;
        while i < self.body.len() {
            let l = &self.body[i];
            // a clearly bigger gap than a line: a blank line (new verse)
            if let Some(p) = prev {
                if p.page == l.page && l.y - p.y > blank_gap && body.last().map(|b| !b.is_empty() && !b.ends_with(':')).unwrap_or(false) {
                    body.push(String::new());
                }
            }
            if let Some(name) = section_name(&l.text) {
                if body.last().map(|b| !b.is_empty()).unwrap_or(false) {
                    body.push(String::new());
                }
                body.push(format!("{name}:"));
                prev = Some(l);
                i += 1;
                continue;
            }
            if crate::song::is_chord_line(&l.text) && !l.text.contains('[') {
                let next = self.body.get(i + 1);
                // over tablature the chords stay on a line of their own
                if let Some(n) = next.filter(|n| n.page == l.page && n.y - l.y < pair_gap && crate::tab::is_tab_line(&n.text)) {
                    body.push(above_tab(l, n));
                    prev = Some(l);
                    i += 1;
                    continue;
                }
                let lyric = next.filter(|n| {
                    n.page == l.page && n.y - l.y < pair_gap && !crate::song::is_chord_line(&n.text) && section_name(&n.text).is_none() && !n.text.contains('[')
                });
                if let Some(n) = lyric {
                    body.push(merge(l, n));
                    prev = Some(n);
                    i += 2;
                } else {
                    body.push(l.words().iter().map(|(_, c)| format!("[{c}]")).collect::<Vec<_>>().join(" "));
                    prev = Some(l);
                    i += 1;
                }
                continue;
            }
            // ("Am  F  x4": chords too)
            body.push(crate::formats::counted_chords(&l.text).unwrap_or_else(|| l.text.clone()));
            prev = Some(l);
            i += 1;
        }
        while body.last().map(|b| b.is_empty()).unwrap_or(false) {
            body.pop();
        }
        out += &body.join("\n");
        out.push('\n');
        out
    }
}

/// The songs found in a PDF, as song text (empty when the PDF has no usable text).
pub fn songs_from_pdf(bytes: &[u8]) -> Vec<String> {
    let Some((lines, paths, unknown, known)) = read_lines(bytes) else { return Vec::new() };
    if lines.is_empty() {
        return Vec::new();
    }
    // text written as ChordPro / OnSong already
    if lines.iter().any(|l| l.text.to_lowercase().starts_with("{title:") || l.text.to_lowercase().starts_with("{t:")) {
        let all: String = lines.iter().map(|l| l.text.clone() + "\n").collect();
        return crate::importer::split_chordpro(&all).into_iter().map(|t| crate::formats::import_text(&t)).collect();
    }
    // the size most of the text has
    let body_size = {
        let mut w: Vec<(f32, usize)> = lines.iter().map(|l| (l.size, l.text.len())).collect();
        w.sort_by(|a, b| a.0.total_cmp(&b.0));
        let total: usize = w.iter().map(|x| x.1).sum();
        let mut acc = 0;
        let mut med = w[0].0;
        for (s, n) in &w {
            acc += n;
            if acc * 2 >= total {
                med = *s;
                break;
            }
        }
        med
    };
    // headers/footers: page numbers and small text at the very top or bottom
    let pages = lines.iter().map(|l| l.page).max().unwrap_or(0) + 1;
    let repeated = |t: &str| pages >= 3 && lines.iter().filter(|o| o.text == t).map(|o| o.page).collect::<std::collections::BTreeSet<_>>().len() * 2 >= pages;
    let lines: Vec<Line> = lines
        .iter()
        .filter(|l| {
            let edge = l.y < l.page_h * 0.06 || l.y > l.page_h * 0.94;
            !(edge && (is_page_number(&l.text) || l.size < body_size * 0.85 || repeated(&l.text)))
        })
        .cloned()
        .collect();
    // the usual distance from one line to the next (documents with wide spacing)
    let pitch = {
        let mut d: Vec<f32> = lines.windows(2).filter(|w| w[0].page == w[1].page).map(|w| w[1].y - w[0].y).filter(|d| *d > body_size * 0.6 && *d < body_size * 5.0).collect();
        d.sort_by(|a, b| a.total_cmp(b));
        d.get(d.len() / 2).copied().unwrap_or(body_size * 1.2).max(body_size)
    };
    let is_title = |l: &Line| l.size >= body_size * 1.25 && l.text.chars().count() <= 90 && !crate::song::is_chord_line(&l.text) && section_name(&l.text).is_none();
    let any_title = lines.iter().any(is_title);

    let mut drafts: Vec<Draft> = Vec::new();
    let mut cur = Draft::default();
    let mut header = true; // still before the first lyric/chord/section line
    for (i, l) in lines.iter().enumerate() {
        let first_line = i == 0;
        if (any_title && is_title(l)) || (!any_title && first_line) {
            if !cur.title.is_empty() && header && (l.size - cur.title_size).abs() < 0.5 && cur.artist.is_empty() {
                // a title on two lines
                cur.title.push(' ');
                cur.title += &l.text;
                continue;
            }
            if !cur.title.is_empty() && !header && l.text.trim() == cur.title.trim() {
                // the title again at the top of the next page
                continue;
            }
            if !cur.title.is_empty() || !cur.body.is_empty() {
                drafts.push(std::mem::take(&mut cur));
            }
            cur.title = l.text.clone();
            cur.title_size = l.size;
            header = true;
            continue;
        }
        if header {
            if let Some(m) = meta_line(&l.text) {
                cur.meta.key = m.key.or(cur.meta.key.take());
                cur.meta.capo = m.capo.or(cur.meta.capo.take());
                cur.meta.tempo = m.tempo.or(cur.meta.tempo.take());
                cur.meta.time = m.time.or(cur.meta.time.take());
                continue;
            }
            let chordy = crate::song::is_chord_line(&l.text);
            if cur.artist.is_empty() && !cur.title.is_empty() && !chordy && section_name(&l.text).is_none() && l.text.chars().count() <= 60 {
                let lower = l.text.to_lowercase();
                let by = ["by ", "de ", "por ", "par ", "von ", "- ", "– "].iter().find(|p| lower.starts_with(**p));
                let next_gap = lines.get(i + 1).filter(|n| n.page == l.page).map(|n| n.y - l.y).unwrap_or(f32::MAX);
                let next_is_meta = lines.get(i + 1).map(|n| meta_line(&n.text).is_some()).unwrap_or(false);
                let different = (l.size - body_size).abs() > body_size * 0.05;
                let t = l.text.trim();
                let bracketed = t.len() > 2 && ((t.starts_with('(') && t.ends_with(')')) || (t.starts_with('[') && t.ends_with(']') && section_name(t).is_none()));
                if by.is_some() || bracketed || different || next_is_meta || next_gap > 1.9 * body_size {
                    let a = match by {
                        Some(p) => l.text[p.len()..].trim().to_string(),
                        None if bracketed => t[1..t.len() - 1].trim().to_string(),
                        None => t.to_string(),
                    };
                    cur.artist = a;
                    continue;
                }
            }
            header = false;
        }
        if let Some(m) = meta_line(&l.text) {
            // facts written later in the song still belong to it
            if cur.meta == Meta::default() {
                cur.meta = m;
                continue;
            }
        }
        cur.body.push(l.clone());
    }
    if !cur.title.is_empty() || !cur.body.is_empty() {
        drafts.push(cur);
    }
    // a contents page: numbered lines and no chords
    let contents = |d: &Draft| {
        let listy = d.body.iter().filter(|l| numbered_prefix(&l.text).is_some()).count();
        !d.has_chords() && listy * 10 >= d.body.len() * 6
    };
    drafts.retain(|d| !d.body.is_empty() && !contents(d));
    // numbered titles ("1. Song") from a printed set
    let numbered = drafts.len() >= 2 && drafts.iter().all(|d| numbered_prefix(&d.title).is_some());
    let mut out = Vec::new();
    for mut d in drafts {
        if numbered {
            if let Some(rest) = numbered_prefix(&d.title) {
                d.title = rest.to_string();
            }
        }
        if d.title.is_empty() {
            d.title = crate::i18n::tr("Sem título").to_string();
        }
        out.push(d.text(body_size, pitch));
    }
    // music notation (many drawn staff lines or note glyphs, no chords): not a chord chart
    let chords = out.iter().any(|t| t.contains('['));
    if !chords && (paths > 150 * pages || unknown > known / 3) {
        return Vec::new();
    }
    out
}

fn numbered_prefix(t: &str) -> Option<&str> {
    let t = t.trim();
    let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 || digits > 3 {
        return None;
    }
    let rest = &t[digits..];
    rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")).map(|r| r.trim())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_chord_far_off_the_page_takes_no_memory() {
        let line = |chars: Vec<(f32, char)>| super::Line { page: 0, y: 0., size: 10., page_h: 800., text: chars.iter().map(|c| c.1).collect(), chars };
        let staff = line("e|--0--|".chars().enumerate().map(|(i, c)| (i as f32 * 6., c)).collect());
        for x in [1e6, 1e13, f32::INFINITY, f32::NAN] {
            let out = super::above_tab(&line(vec![(x, 'G')]), &staff);
            assert!(out.len() < 300 && out.ends_with("[G]"), "{x}: {}", out.len());
        }
        assert_eq!(super::above_tab(&line(vec![(12., 'G')]), &staff), "  [G]");
    }

    /// `PALCO_PDF=file.pdf cargo test --lib dump_pdf -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn dump_pdf() {
        let p = std::env::var("PALCO_PDF").expect("PALCO_PDF");
        let b = std::fs::read(p).unwrap();
        if let Some((lines, paths, unk, known)) = read_lines(&b) {
            eprintln!("paths {paths} unknown {unk} known {known}");
            for l in &lines {
                eprintln!("p{} y{:6.1} s{:4.1} |{}", l.page, l.y, l.size, l.text);
                if std::env::var("PALCO_PDF_X").is_ok() {
                    eprintln!("    {:?}", l.chars.iter().map(|(x, c)| format!("{c}{x:.0}")).collect::<Vec<_>>().join(" "));
                }
            }
        }
        for (i, s) in songs_from_pdf(&b).iter().enumerate() {
            eprintln!("===== {i}\n{s}");
        }
    }
    use super::*;
    use crate::pdfout::{songs_pdf, PrintSong};

    fn print(texts: &[&str], numbered: bool) -> Vec<u8> {
        let songs: Vec<PrintSong> = texts.iter().enumerate().map(|(i, t)| PrintSong { text: t.to_string(), shift: 0, number: numbered.then_some(i + 1), ..Default::default() }).collect();
        let cover = numbered.then(|| "Concerto\n1. Canção da Manhã (A)\n2. Amazing Grace (G)".to_string());
        songs_pdf("Teste", &songs, cover.as_deref(), crate::song::Enharmonic::Auto)
    }

    #[test]
    fn printed_set_comes_back_as_separate_songs() {
        crate::i18n::set_language(crate::i18n::PORTUGUESE);
        let a = "Canção da Manhã\nBanda Azul\nKey: A\nTempo: 90\nTime: 4/4\n\nVerso 1:\n[A]Olá, coração de [E]verão\n[F#m]Ação e emoção sem [D]fim\n\nRefrão:\n[D]Canta comi[E]go\n";
        let b = "Amazing Grace\nJohn Newton\nKey: G\n\nVerse 1:\nA[G]mazing grace, how [G7]sweet the [C]sound\nthat [G]saved a wretch like [D]me\n";
        let pdf = print(&[a, b], true);
        let songs = songs_from_pdf(&pdf);
        assert_eq!(songs.len(), 2, "{songs:#?}");
        let p = crate::song::parse(&songs[0]);
        assert_eq!(p.meta.title, "Canção da Manhã");
        assert_eq!(p.meta.artist, "Banda Azul");
        assert_eq!(p.meta.key.as_deref(), Some("A"));
        assert_eq!(p.meta.tempo, Some(90.0));
        assert_eq!(p.meta.time, Some((4, 4)));
        assert!(songs[0].contains("Verso 1:"), "{}", songs[0]);
        assert!(songs[0].contains("[A]Olá, coração de [E]verão"), "{}", songs[0]);
        assert!(songs[0].contains("Refrão:"));
        let q = crate::song::parse(&songs[1]);
        assert_eq!(q.meta.title, "Amazing Grace");
        assert_eq!(q.meta.artist, "John Newton");
        assert!(songs[1].contains("A[G]mazing grace, how [G7]sweet the [C]sound"), "{}", songs[1]);
        assert!(songs[1].contains("that [G]saved a wretch like [D]me"), "{}", songs[1]);
    }

    #[test]
    fn one_song_pdf_without_artist() {
        crate::i18n::set_language(crate::i18n::PORTUGUESE);
        let a = "Só Uma\n\nVerso:\n[C]Linha um da [G]letra\nLinha dois sem acordes\n";
        let songs = songs_from_pdf(&print(&[a], false));
        assert_eq!(songs.len(), 1, "{songs:#?}");
        let p = crate::song::parse(&songs[0]);
        assert_eq!(p.meta.title, "Só Uma");
        assert_eq!(p.meta.artist, "");
        assert!(songs[0].contains("[C]Linha um da [G]letra"), "{}", songs[0]);
        assert!(songs[0].contains("Linha dois sem acordes"));
    }

    #[test]
    fn chords_over_tablature_stay_above_it() {
        let a = "Só Uma\n\nIntro:\n[C7M]          [Am7]\nE|-----------------------|\nB|-------12-------12-----|\nG|----12-------12--------|\nD|-10-------10-----------|\nA|-----------------------|\nE|-----------------------|\n\n     [Em]     [D5]\nE|-----------------------|\nB|-------10-------10-----|\n";
        let songs = songs_from_pdf(&print(&[a], false));
        assert_eq!(songs.len(), 1, "{songs:#?}");
        let tabs = |t: &str| crate::song::parse(t).blocks.into_iter().filter_map(|b| if let crate::song::Block::Tab(t) = b { Some((t.chords, t.lines)) } else { None }).collect::<Vec<_>>();
        assert_eq!(tabs(a).len(), 2);
        assert_eq!(tabs(&songs[0]), tabs(a), "{}", songs[0]);
    }

    #[test]
    fn recognises_facts_and_sections() {
        assert_eq!(meta_line("Tom: G  ·  Capo 2  ·  90 BPM  ·  4/4").map(|m| (m.key, m.capo, m.tempo, m.time)), Some((Some("G".into()), Some("2".into()), Some("90".into()), Some("4/4".into()))));
        assert_eq!(meta_line("Key of F#m").and_then(|m| m.key), Some("F#m".into()));
        assert!(meta_line("Tom Jobim").is_none());
        assert_eq!(meta_line("Tom: G Capo 2 72 BPM").map(|m| (m.key, m.capo, m.tempo)), Some((Some("G".into()), Some("2".into()), Some("72".into()))));
        assert_eq!(meta_line("Key: Am Time: 3/4").map(|m| (m.key, m.time)), Some((Some("Am".into()), Some("3/4".into()))));
        assert_eq!(meta_line("Key: D 68 BPM in 6/8").map(|m| (m.key, m.tempo, m.time)), Some((Some("D".into()), Some("68".into()), Some("6/8".into()))));
        assert!(meta_line("Capo the morning light").is_none());
        assert!(meta_line("Amazing grace how sweet").is_none());
        assert_eq!(section_name("[Chorus]").as_deref(), Some("Chorus"));
        assert_eq!(section_name("Verso 2:").as_deref(), Some("Verso 2"));
        assert_eq!(section_name("PRE-CHORUS").as_deref(), Some("PRE-CHORUS"));
        assert!(section_name("Verse of the day was long and sunny").is_none());
        assert!(section_name("A minha canção").is_none());
        for ok in [
            "Refrão", "refrão 1", "Refrão 2", "REFRÃO 3:", "Refrao", "Verso 1", "verso 2", "Verso 3", "Versos", "Estrofe 2", "1ª Estrofe", "2º Verso", "Pré-Refrão",
            "Pre Refrão", "Pós-Refrão", "Refrão (x2)", "Refrão 2x", "Último Refrão", "Refrão Final", "Final Chorus", "Second Verse", "Chorus 2", "Pre-Chorus 1",
            "Ponte", "Intro", "Introdução", "Interlúdio", "Final", "Fim", "Solo", "Coro", "Estribillo", "Puente", "Couplet 2", "Primeira Parte", "Parte 2", "Parte A",
            "V1", "C2", "PC", "BR", "[Verse 2]", "Tag",
        ] {
            assert!(section_name(ok).is_some(), "{ok}");
        }
        for no in ["C", "B", "A", "Eu canto para ti", "O refrão da minha vida é", "Verso de um poema antigo e longo"] {
            assert!(section_name(no).is_none(), "{no}");
        }
        assert!(is_page_number("3 / 12") && is_page_number("Página 2"));
    }
}
