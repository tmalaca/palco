//! Interface languages: English (the default), Portuguese (Portugal), French
//! and Spanish. The program's own text is written in Portuguese; `tr` and
//! `tf!` look it up in `i18n/strings.tsv` (one line per text: Portuguese, English,
//! French, Spanish; `\n` stands for a line break). A text missing from the
//! table is shown as written.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

/// Names shown in the language picker (each in its own language), in the
/// order of `Settings::language`.
pub const LANGUAGES: [&str; 4] = ["English", "Português", "Français", "Español"];
pub const ENGLISH: usize = 0;
pub const PORTUGUESE: usize = 1;

#[cfg(not(test))]
static LANG: AtomicUsize = AtomicUsize::new(ENGLISH);
// tests run side by side in threads: each test thread has its own language
#[cfg(test)]
thread_local! {
    static LANG: AtomicUsize = const { AtomicUsize::new(ENGLISH) };
}
const TABLE: &str = include_str!("i18n/strings.tsv");

pub fn set_language(l: usize) {
    let l = l.min(LANGUAGES.len() - 1);
    #[cfg(not(test))]
    LANG.store(l, Ordering::Relaxed);
    #[cfg(test)]
    LANG.with(|v| v.store(l, Ordering::Relaxed));
}

pub fn language() -> usize {
    #[cfg(not(test))]
    return LANG.load(Ordering::Relaxed);
    #[cfg(test)]
    return LANG.with(|v| v.load(Ordering::Relaxed));
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('\\') => out.push('\\'),
                Some(o) => {
                    out.push('\\');
                    out.push(o);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Portuguese text → [English, French, Spanish].
fn table() -> &'static HashMap<&'static str, [&'static str; 3]> {
    static T: OnceLock<HashMap<&'static str, [&'static str; 3]>> = OnceLock::new();
    T.get_or_init(|| {
        let mut m = HashMap::new();
        for line in TABLE.lines() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() < 2 {
                continue;
            }
            let leak = |s: &str| -> &'static str { Box::leak(unescape(s).into_boxed_str()) };
            let get = |i: usize| cols.get(i).map(|c| leak(c)).unwrap_or("");
            m.insert(leak(cols[0]), [get(1), get(2), get(3)]);
        }
        m
    })
}

fn lookup(pt: &str, lang: usize) -> Option<&'static str> {
    let col = match lang {
        PORTUGUESE => return None,
        ENGLISH => 0,
        l => l - 1,
    };
    table().get(pt).map(|t| t[col]).filter(|t| !t.is_empty())
}

/// Is this Portuguese text in the table?
#[cfg(test)]
pub(crate) fn known(pt: &str) -> bool {
    table().contains_key(pt)
}

/// The text in the chosen language (or as written, when there is no translation).
pub fn tr(pt: &str) -> &str {
    lookup(pt, language()).unwrap_or(pt)
}

enum Piece<'a> {
    Lit(String),
    Hole(&'a str),
}

/// Split a format template into literal text and `{…}` holes.
fn pieces(t: &str) -> Vec<Piece<'_>> {
    let mut out = Vec::new();
    let mut lit = String::new();
    let b = t.as_bytes();
    let mut i = 0;
    while i < t.len() {
        let c = b[i];
        if c == b'{' && b.get(i + 1) == Some(&b'{') {
            lit.push('{');
            i += 2;
        } else if c == b'}' && b.get(i + 1) == Some(&b'}') {
            lit.push('}');
            i += 2;
        } else if c == b'{' {
            let end = t[i..].find('}').map(|e| i + e).unwrap_or(t.len() - 1);
            out.push(Piece::Lit(std::mem::take(&mut lit)));
            out.push(Piece::Hole(&t[i + 1..end]));
            i = end + 1;
        } else {
            let ch = t[i..].chars().next().unwrap();
            lit.push(ch);
            i += ch.len_utf8();
        }
    }
    out.push(Piece::Lit(lit));
    out
}

fn hole_name(h: &str) -> &str {
    h.split(':').next().unwrap_or("")
}

/// Re-write `out` — `pt` already filled in — with the translated template:
/// the values are read back from between the template's fixed words. Holes
/// keep their order unless the translation names them (`{n}`).
pub fn retemplate_in(pt: &str, out: String, lang: usize) -> String {
    let Some(target) = lookup(pt, lang) else { return out };
    let src = pieces(pt);
    // values: text between the literal parts
    let mut values: Vec<&str> = Vec::new();
    let mut names: Vec<&str> = Vec::new();
    let mut pos = 0;
    let mut k = 0;
    while k < src.len() {
        match &src[k] {
            Piece::Lit(l) => {
                if !out[pos..].starts_with(l.as_str()) {
                    return out;
                }
                pos += l.len();
            }
            Piece::Hole(h) => {
                let next = match src.get(k + 1) {
                    Some(Piece::Lit(l)) => l.as_str(),
                    _ => "",
                };
                let end = if next.is_empty() {
                    if k + 2 < src.len() {
                        return out; // two holes side by side: cannot tell them apart
                    }
                    out.len()
                } else {
                    match out[pos..].find(next) {
                        Some(e) => pos + e,
                        None => return out,
                    }
                };
                values.push(&out[pos..end]);
                names.push(hole_name(h));
                pos = end;
            }
        }
        k += 1;
    }
    let mut res = String::new();
    let mut seq = 0;
    for p in pieces(target) {
        match p {
            Piece::Lit(l) => res.push_str(&l),
            Piece::Hole(h) => {
                let n = hole_name(h);
                let idx = if !n.is_empty() && names.iter().filter(|x| **x == n).count() == 1 {
                    names.iter().position(|x| *x == n).unwrap()
                } else {
                    seq
                };
                seq += 1;
                res.push_str(values.get(idx).copied().unwrap_or(""));
            }
        }
    }
    res
}

pub fn retemplate(pt: &str, out: String) -> String {
    retemplate_in(pt, out, language())
}

/// `format!` whose template is translated: `tf!("{n} músicas")`.
#[macro_export]
macro_rules! tf {
    ($fmt:literal $($rest:tt)*) => {
        $crate::i18n::retemplate($fmt, ::std::format!($fmt $($rest)*))
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A symbol the fonts lack shows as an empty box. Texts and the sources' own
    /// labels are checked with both typefaces.
    #[test]
    fn every_symbol_can_be_drawn() {
        let mut used: std::collections::BTreeSet<char> = TABLE.lines().filter(|l| !l.starts_with('#')).flat_map(str::chars).collect();
        for manual in [include_str!("i18n/manual.pt.txt"), include_str!("i18n/manual.en.txt"), include_str!("i18n/manual.fr.txt"), include_str!("i18n/manual.es.txt")] {
            used.extend(manual.chars());
        }
        let mut dirs = vec![std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/src"))];
        while let Some(d) = dirs.pop() {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    dirs.push(p);
                } else if p.file_name().is_some_and(|n| n == "panels.rs") || p.parent().is_some_and(|d| d.ends_with("app")) {
                    let text = std::fs::read_to_string(&p).unwrap();
                    let code = text.split("#[cfg(test)]\nmod tests").next().unwrap();
                    used.extend(code.lines().map(|l| l.split("//").next().unwrap()).flat_map(str::chars));
                }
            }
        }
        for classic in [false, true] {
            let ctx = eframe::egui::Context::default();
            crate::theme::set_fonts(&ctx, classic);
            let _ = ctx.run(Default::default(), |_| {});
            let font = eframe::egui::FontId::proportional(16.0);
            let missing: Vec<char> = used.iter().copied().filter(|c| !c.is_control() && !ctx.fonts(|f| f.has_glyph(&font, *c))).collect();
            assert!(missing.is_empty(), "classic={classic}: {missing:?}");
        }
    }

    /// Every text the screens ask for has its translations.
    #[test]
    fn no_text_is_left_untranslated() {
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                } else if p.extension().is_some_and(|x| x == "rs") && p.file_name().is_some_and(|n| n != "i18n.rs") {
                    out.push(p);
                }
            }
        }
        let mut files = Vec::new();
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
        let mut missing = Vec::new();
        for f in files {
            let src = std::fs::read_to_string(&f).unwrap();
            for start in ["tr(\"", "tf!(\""] {
                for (at, _) in src.match_indices(start) {
                    // `foo_tr("` is another function.
                    if src[..at].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_') {
                        continue;
                    }
                    let rest = &src[at + start.len()..];
                    let mut end = 0;
                    let b = rest.as_bytes();
                    while end < b.len() && b[end] != b'"' {
                        end += if b[end] == b'\\' { 2 } else { 1 };
                    }
                    let key = unescape(&rest[..end].replace("\\\"", "\""));
                    if key.chars().any(char::is_alphabetic) && table().get(key.as_str()).is_none_or(|t| t.iter().any(|x| x.is_empty())) {
                        missing.push(format!("{}: {key}", f.file_name().unwrap().to_string_lossy()));
                    }
                }
            }
        }
        missing.sort();
        missing.dedup();
        assert!(missing.is_empty(), "without translation:\n{}", missing.join("\n"));
    }
    #[test]
    fn table_is_well_formed() {
        // every line: four columns, no duplicate keys, same holes in each language
        let mut seen = std::collections::HashSet::new();
        for (n, line) in TABLE.lines().enumerate() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let cols: Vec<&str> = line.split('\t').collect();
            assert_eq!(cols.len(), 4, "line {}: {line}", n + 1);
            assert!(seen.insert(cols[0]), "line {}: repeated {}", n + 1, cols[0]);
            let holes = |s: &str| {
                let mut v: Vec<String> = pieces(s).into_iter().filter_map(|p| if let Piece::Hole(h) = p { Some(h.to_string()) } else { None }).collect();
                v.sort();
                v
            };
            for c in &cols[1..] {
                assert!(!c.trim().is_empty(), "line {}: empty translation", n + 1);
                assert_eq!(holes(cols[0]), holes(c), "line {}: {c}", n + 1);
            }
        }
        assert!(seen.len() > 500);
    }

    #[test]
    fn words_and_templates_translate() {
        assert_eq!(lookup("Músicas", ENGLISH), Some("Songs"));
        assert_eq!(lookup("Músicas", 2), Some("Chansons"));
        assert_eq!(lookup("Músicas", 3), Some("Canciones"));
        assert_eq!(lookup("Músicas", PORTUGUESE), None);
        let n = 3;
        let pt = "{n} música(s) adicionada(s)";
        assert_eq!(retemplate_in(pt, format!("{n} música(s) adicionada(s)"), ENGLISH), "3 song(s) added");
        assert_eq!(retemplate_in(pt, format!("{n} música(s) adicionada(s)"), PORTUGUESE), "3 música(s) adicionada(s)");
        // values with the template's own words, and holes at both ends
        let t = "Tom de {k}";
        assert_eq!(retemplate_in(t, "Tom de C#m".into(), ENGLISH), "Key of C#m");
        // a text the table does not know stays as it is
        assert_eq!(retemplate_in("xyz {a}", "xyz 1".into(), ENGLISH), "xyz 1");
    }
}
