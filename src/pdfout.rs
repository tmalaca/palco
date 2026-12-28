//! Chord charts to PDF (SongbookPro "Print or save this song as a pdf",
//! "Print Overview", "Print chords"; MobileSheets "Export"). A small PDF
//! writer with the 14 standard fonts (no font files needed), WinAnsi text so
//! Portuguese letters (ç, ã, é...) come out right. Chords sit above the lyric
//! in a fixed-width font so they line up with the syllable, as on screen.

use crate::importer::CP1252;
use crate::song::{self, Block, Enharmonic};

const W: f32 = 595.0; // A4 in points
const H: f32 = 842.0;
const M: f32 = 48.0;

/// One song ready to print: its text with the key it is played in.
#[derive(Default)]
pub struct PrintSong {
    pub text: String,
    pub shift: i32,
    pub number: Option<usize>,
    /// sheet music shown in place of the text (PDFs and images)
    pub sheets: Vec<std::path::PathBuf>,
}

/// A picture that fills one page.
struct Picture {
    page: usize,
    jpeg: Vec<u8>,
    size: [usize; 2],
}

/// Page content being built.
struct Doc {
    pages: Vec<String>,
    pictures: Vec<Picture>,
    cur: String,
    y: f32,
    page_no: usize,
    footer: String,
}

impl Doc {
    fn new(footer: &str) -> Self {
        let mut d = Doc { pages: Vec::new(), pictures: Vec::new(), cur: String::new(), y: H - M, page_no: 0, footer: footer.to_string() };
        d.start_page();
        d
    }

    fn start_page(&mut self) {
        self.page_no += 1;
        self.cur = String::new();
        self.y = H - M;
        let f = format!("{} · {}", self.footer, self.page_no);
        self.text(1, 8.0, M, 24.0, &f, (0.45, 0.45, 0.45));
    }

    fn finish_page(&mut self) {
        let c = std::mem::take(&mut self.cur);
        self.pages.push(c);
    }

    fn new_page(&mut self) {
        self.finish_page();
        self.start_page();
    }

    /// Room for `h` points, else a new page.
    fn need(&mut self, h: f32) {
        if self.y - h < M {
            self.new_page();
        }
    }

    /// font: 1 Helvetica, 2 Helvetica-Bold, 3 Courier, 4 Courier-Bold, 5 Helvetica-Oblique
    fn text(&mut self, font: u8, size: f32, x: f32, y: f32, s: &str, rgb: (f32, f32, f32)) {
        self.cur += &format!("{:.3} {:.3} {:.3} rg BT /F{font} {size:.1} Tf {x:.2} {y:.2} Td ({}) Tj ET\n", rgb.0, rgb.1, rgb.2, escape(s));
    }

    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, rgb: (f32, f32, f32)) {
        self.cur += &format!("{:.3} {:.3} {:.3} rg {x:.2} {y:.2} {w:.2} {h:.2} re f\n", rgb.0, rgb.1, rgb.2);
    }

    /// A line as long as it comes: what does not fit goes on in the next ones.
    fn lines_at(&mut self, font: u8, size: f32, s: &str, rgb: (f32, f32, f32)) {
        for l in wrapped(s, size) {
            self.line_at(font, size, &l, rgb);
        }
    }

    fn line_at(&mut self, font: u8, size: f32, s: &str, rgb: (f32, f32, f32)) {
        self.need(size * 1.25);
        self.y -= size * 1.25;
        let y = self.y;
        self.text(font, size, M, y, s, rgb);
    }
}

/// Text to a PDF string in WinAnsi (Latin-1 plus a few extras).
fn escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        let b: u32 = match c {
            '♭' => 'b' as u32,
            '♯' => '#' as u32,
            c if (c as u32) < 256 => c as u32,
            c if CP1252.contains(&c) => 0x80 + CP1252.iter().position(|x| *x == c).unwrap_or(0) as u32,
            _ => '?' as u32,
        };
        match b {
            0x28 => out += "\\(",
            0x29 => out += "\\)",
            0x5c => out += "\\\\",
            b if (0x20..0x7f).contains(&b) => out.push(b as u8 as char),
            b => out += &format!("\\{b:03o}"),
        }
    }
    out
}

/// `s` cut between words to fit the page in a Helvetica of `size` (its letters are,
/// one with another, a little over half as wide as they are tall).
fn wrapped(s: &str, size: f32) -> Vec<String> {
    let max = ((W - 2.0 * M) / (size * 0.56)) as usize;
    let mut out = vec![String::new()];
    for w in s.split_whitespace() {
        let last = out.last_mut().unwrap();
        if !last.is_empty() && chars(last) + 1 + chars(w) > max {
            out.push(w.to_string());
        } else {
            if !last.is_empty() {
                last.push(' ');
            }
            last.push_str(w);
        }
    }
    out
}

fn chars(s: &str) -> usize {
    s.chars().count()
}

/// Pages of sheet music in one document, at most: each is a picture kept in memory.
pub const MOST_SHEETS: usize = 200;

/// Sheet music that is not in the document.
#[derive(Default, Debug, PartialEq)]
pub struct LeftOut {
    /// files that are missing or cannot be read
    pub files: usize,
    /// pages that cannot be drawn
    pub pages: usize,
    /// pages after `MOST_SHEETS`
    pub over: usize,
}

/// The pages of a song that is sheet music, each as wide and tall as the paper allows, up
/// to `room` in all. Returns false when there is none.
fn sheets_into(doc: &mut Doc, ps: &PrintSong, room: &mut usize, left: &mut LeftOut) -> bool {
    let mut any = false;
    for path in &ps.sheets {
        let Some(sheet) = crate::sheet::Sheet::open(path).ok().filter(|s| s.pages() > 0) else {
            left.files += 1;
            continue;
        };
        for page in 0..sheet.pages() {
            if *room == 0 {
                left.over += sheet.pages() - page;
                break;
            }
            // (150 dots per inch)
            let drawn = sheet.draw(page, 1240).and_then(|img| Ok((jpeg(&img)?, img.size)));
            let Ok((jpeg, size)) = drawn else {
                left.pages += 1;
                continue;
            };
            *room -= 1;
            if any {
                doc.new_page();
            } else if let Some(n) = ps.number {
                doc.line_at(2, 12.0, &format!("{n}. {}", song::parse(&ps.text).meta.title), (0.0, 0.0, 0.0));
                doc.y -= 6.0;
            }
            any = true;
            let (w, h) = (size[0] as f32, size[1] as f32);
            let (left, bottom) = (24.0, 36.0);
            let top = if doc.y < H - M { doc.y } else { H - 24.0 };
            let k = ((W - 2.0 * left) / w).min((top - bottom) / h);
            doc.cur += &format!("q {:.2} 0 0 {:.2} {:.2} {:.2} cm /Im Do Q\n", w * k, h * k, (W - w * k) / 2.0, top - h * k);
            doc.pictures.push(Picture { page: doc.pages.len(), jpeg, size });
        }
    }
    any
}

fn jpeg(img: &eframe::egui::ColorImage) -> Result<Vec<u8>, String> {
    let rgb: Vec<u8> = img.pixels.iter().flat_map(|c| [c.r(), c.g(), c.b()]).collect();
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85).encode(&rgb, img.size[0] as u32, img.size[1] as u32, image::ExtendedColorType::Rgb8).map_err(|e| e.to_string())?;
    Ok(out)
}

/// Write one song into the document.
fn song_into(doc: &mut Doc, ps: &PrintSong, pref: Enharmonic) {
    let text = if ps.shift != 0 { song::transpose_text(&ps.text, ps.shift, pref) } else { ps.text.clone() };
    let p = song::parse(&text);
    let m = &p.meta;
    let title = match ps.number {
        Some(n) => format!("{n}. {}", m.title),
        None => m.title.clone(),
    };
    doc.need(60.0);
    doc.lines_at(2, 20.0, &title, (0.0, 0.0, 0.0));
    if !m.artist.is_empty() {
        doc.lines_at(1, 12.0, &m.artist, (0.3, 0.3, 0.3));
    }
    let mut info = Vec::new();
    if let Some(k) = &m.key {
        info.push(crate::tf!("Tom: {k}"));
    }
    if let Some(c) = m.capo.filter(|c| *c > 0) {
        info.push(crate::tf!("Capo {c}"));
    }
    if let Some(t) = m.tempo {
        info.push(format!("{t:.0} BPM"));
    }
    if let Some((a, b)) = m.time {
        info.push(format!("{a}/{b}"));
    }
    if let Some(d) = m.duration {
        info.push(song::format_duration(d));
    }
    if !info.is_empty() {
        doc.line_at(1, 10.0, &info.join("  ·  "), (0.35, 0.35, 0.35));
    }
    doc.y -= 8.0;
    // fixed-width text: how many characters fit on a line
    let size = 11.0;
    let cw = size * 0.6;
    let max = ((W - 2.0 * M) / cw) as usize;
    for b in &p.blocks {
        match b {
            Block::Section(name) => {
                doc.need(size * 4.0);
                doc.y -= 6.0;
                doc.line_at(2, 12.0, &format!("{name}:"), (0.0, 0.0, 0.0));
            }
            Block::Comment(c) => {
                for c in wrapped(c, 10.5) {
                    doc.need(size * 1.8);
                    let y = doc.y - size * 1.3;
                    doc.rect(M - 3.0, y - 3.0, (chars(&c) as f32 * 5.6 + 8.0).min(W - 2.0 * M + 6.0), size + 5.0, (1.0, 0.94, 0.55));
                    doc.line_at(5, 10.5, &c, (0.1, 0.1, 0.1));
                }
            }
            Block::Blank => doc.y -= size * 0.6,
            Block::Tab(t) => {
                // smaller letters before cutting the staff; a staff never
                // continues on the next page
                let room = W - 2.0 * M;
                let small = (room / 0.6 / t.columns().max(1) as f32).clamp(7.5, 10.0);
                if ps.shift != 0 {
                    doc.need(small * 1.25 * (t.lines.len() + 2) as f32);
                    doc.line_at(5, 9.0, crate::i18n::tr("Tablatura no tom original"), (0.35, 0.35, 0.35));
                }
                for piece in t.pieces((room / (small * 0.6)) as usize) {
                    doc.need(small * 1.25 * (piece.lines.len() + 1) as f32);
                    let mut above = String::new();
                    for (at, c) in &piece.chords {
                        let at = (*at).max(if above.is_empty() { 0 } else { chars(&above) + 1 });
                        above += &" ".repeat(at - chars(&above));
                        above += c;
                    }
                    if !above.is_empty() {
                        doc.line_at(4, small, &above, (0.0, 0.42, 0.40));
                    }
                    for l in &piece.lines {
                        doc.line_at(3, small, l, (0.0, 0.0, 0.0));
                    }
                    doc.y -= small * 0.5;
                }
            }
            Block::Line(l) => {
                let mut chord = String::new();
                let mut lyric = String::new();
                for (c, t) in &l.segs {
                    if let Some(c) = c {
                        let at = chars(&lyric).max(chars(&chord) + if chord.is_empty() { 0 } else { 1 });
                        while chars(&lyric) < at && !t.is_empty() {
                            lyric.push(' ');
                        }
                        while chars(&chord) < at {
                            chord.push(' ');
                        }
                        chord += c;
                    }
                    lyric += t;
                }
                if l.only_marks() {
                    // "x2" and bar lines go beside the chords, not under them
                    let words = l.segs.iter().flat_map(|(c, t)| c.as_deref().into_iter().chain(t.split_whitespace()));
                    chord = words.collect::<Vec<_>>().join("  ");
                    lyric.clear();
                }
                // long lines wrap at the last space that fits and is not under the middle of a chord
                let mut ch: Vec<char> = chord.chars().collect();
                let mut ly: Vec<char> = lyric.trim_end().chars().collect();
                loop {
                    let n = ch.len().max(ly.len());
                    let by = if ly.is_empty() { &ch } else { &ly };
                    let cut = if n <= max { n } else { (max / 3 + 1..max.min(by.len())).rev().find(|&p| by[p] == ' ' && !(ch.get(p - 1).is_some_and(|c| *c != ' ') && ch.get(p).is_some_and(|c| *c != ' '))).unwrap_or(max) };
                    let (c1, c2) = ch.split_at(cut.min(ch.len()));
                    let (l1, l2) = ly.split_at(cut.min(ly.len()));
                    let (c1, l1): (String, String) = (c1.iter().collect(), l1.iter().collect());
                    doc.need(size * 2.6);
                    if !c1.trim().is_empty() {
                        doc.line_at(4, size, &c1, (0.0, 0.42, 0.40));
                    }
                    if !l1.trim().is_empty() {
                        doc.line_at(3, size, &l1, (0.0, 0.0, 0.0));
                    }
                    let (c2, l2) = (c2.to_vec(), l2.to_vec());
                    if c2.is_empty() && l2.is_empty() {
                        break;
                    }
                    // both rows move left together, or the chords would leave their letters
                    let empty = |l: &[char]| if l.is_empty() { usize::MAX } else { l.iter().take_while(|c| **c == ' ').count() };
                    let skip = empty(&c2).min(empty(&l2));
                    ch = c2.into_iter().skip(skip).collect();
                    ly = l2.into_iter().skip(skip).collect();
                }
            }
        }
    }
}

/// A PDF with these songs, each starting on a new page; with `cover`, a
/// first page with the list (the set overview).
pub fn songs_pdf(title: &str, songs: &[PrintSong], cover: Option<&str>, pref: Enharmonic) -> Vec<u8> {
    songs_pdf_up_to(MOST_SHEETS, title, songs, cover, pref).0
}

/// The same with room for so many pages of sheet music, and what was left out.
pub fn songs_pdf_up_to(mut room: usize, title: &str, songs: &[PrintSong], cover: Option<&str>, pref: Enharmonic) -> (Vec<u8>, LeftOut) {
    let mut left = LeftOut::default();
    let mut doc = Doc::new(title);
    let mut first = true;
    if let Some(c) = cover {
        for (i, line) in c.lines().enumerate() {
            if i == 0 {
                doc.lines_at(2, 22.0, line, (0.0, 0.0, 0.0));
                doc.y -= 10.0;
            } else {
                doc.lines_at(1, 13.0, line, (0.0, 0.0, 0.0));
            }
        }
        first = false;
    }
    for s in songs {
        if !first {
            doc.new_page();
        }
        first = false;
        if !sheets_into(&mut doc, s, &mut room, &mut left) {
            song_into(&mut doc, s, pref);
        }
    }
    doc.finish_page();
    (assemble(&doc.pages, &doc.pictures), left)
}

fn assemble(pages: &[String], pictures: &[Picture]) -> Vec<u8> {
    let fonts = ["Helvetica", "Helvetica-Bold", "Courier", "Courier-Bold", "Helvetica-Oblique"];
    let mut objs: Vec<Vec<u8>> = Vec::new();
    // 1 catalog, 2 pages, 3..=7 fonts, then page/content pairs, then the pictures
    let n = pages.len();
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 8 + i * 2)).collect();
    objs.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    objs.push(format!("<< /Type /Pages /Kids [{}] /Count {n} >>", kids.join(" ")).into_bytes());
    for f in fonts {
        objs.push(format!("<< /Type /Font /Subtype /Type1 /BaseFont /{f} /Encoding /WinAnsiEncoding >>").into_bytes());
    }
    for (i, c) in pages.iter().enumerate() {
        let im = pictures.iter().position(|p| p.page == i).map(|k| format!(" /XObject << /Im {} 0 R >>", 8 + n * 2 + k)).unwrap_or_default();
        let res = format!("/Resources << /Font << /F1 3 0 R /F2 4 0 R /F3 5 0 R /F4 6 0 R /F5 7 0 R >>{im} >>");
        objs.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {W} {H}] {res} /Contents {} 0 R >>", 9 + i * 2).into_bytes());
        let mut s = format!("<< /Length {} >>\nstream\n", c.len()).into_bytes();
        s.extend_from_slice(c.as_bytes());
        s.extend_from_slice(b"\nendstream");
        objs.push(s);
    }
    for p in pictures {
        let head = format!("<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n", p.size[0], p.size[1], p.jpeg.len());
        objs.push([head.as_bytes(), &p.jpeg, b"\nendstream"].concat());
    }
    let mut out: Vec<u8> = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(o);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SONG: &str = "Canção da Manhã\nBanda\nKey: G\nTempo: 90\n\nVerso 1:\n[G]Olá, coração [D]de verão\n[Em]Ação e emoção [C]sem fim\n\n{c: Repetir 2x}\n";

    #[test]
    fn makes_a_pdf_that_reads_back() {
        crate::i18n::set_language(crate::i18n::PORTUGUESE);
        let pdf = songs_pdf("Teste", &[PrintSong { text: SONG.into(), shift: 2, number: Some(1), ..Default::default() }], Some("Concerto\n1. Canção da Manhã (A)"), Enharmonic::Auto);
        assert!(pdf.starts_with(b"%PDF-1.4"));
        let text = String::from_utf8_lossy(&pdf);
        // WinAnsi: ç = \347, ã = \343
        assert!(text.contains("Can\\347\\343o da Manh\\343"), "accents");
        // transposed two semitones: G -> A, D -> E
        assert!(text.contains("(1. Can"), "number");
        assert!(text.contains("Tom: A"), "key transposed");
        // PALCO_KEEP_PDF=<file> keeps a copy for trying on a device
        if let Ok(keep) = std::env::var("PALCO_KEEP_PDF") {
            std::fs::write(keep, &pdf).unwrap();
        }
        // the PDF renderer can read it: 2 pages (cover + song)
        let dir = std::env::temp_dir().join(format!("palco-pdf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.pdf");
        std::fs::write(&path, &pdf).unwrap();
        assert_eq!(crate::sheet::page_count(&path), 2);
        let img = crate::sheet::render(&path, 1, 400, false, false).unwrap();
        assert_eq!(img.size[0], 400);
        // some dark ink was drawn
        assert!(img.pixels.iter().filter(|p| p.r() < 100).count() > 200);
        let cropped = crate::sheet::render(&path, 1, 400, true, true).unwrap();
        assert!(cropped.size[1] < img.size[1]);
        // as one picture: both pages stacked
        let png = dir.join("t.png");
        crate::sheet::pdf_to_png(&path, &png, 300).unwrap();
        let pic = image::open(&png).unwrap();
        assert_eq!(pic.width(), 300);
        assert!(pic.height() > 2 * 400, "{}", pic.height());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn sheet_music_left_out_is_counted() {
        let dir = std::env::temp_dir().join(format!("palco-left-{}", crate::sync::new_uid()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = |name: &str, data: &[u8]| {
            std::fs::write(dir.join(name), data).unwrap();
            dir.join(name)
        };
        let page = || PrintSong { text: SONG.into(), ..Default::default() };
        let three = file("three.pdf", &songs_pdf("x", &[page(), page(), page()], None, Enharmonic::Auto));
        let scan = |sheets| PrintSong { sheets, ..page() };
        let songs = [scan(vec![three.clone(), dir.join("gone.png"), file("bad.pdf", b"no")]), scan(vec![three]), page()];
        let (pdf, left) = songs_pdf_up_to(4, "x", &songs, None, Enharmonic::Auto);
        assert_eq!(left, LeftOut { files: 2, pages: 0, over: 2 });
        assert_eq!(crate::sheet::page_count(&file("out.pdf", &pdf)), 5);
        assert_eq!(songs_pdf_up_to(6, "x", &songs, None, Enharmonic::Auto).1.over, 0);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn repeat_counts_sit_beside_the_chords() {
        let marks = |l: &str| song::parse_line(l).only_marks();
        assert!(marks("[Am] [F] [G] x2 [Am]") && marks("| [C] | [G] |") && marks("[C] (3x)"));
        assert!(!marks("[Am] [F]") && !marks("[Am]Olá x2") && !marks("x2"));
        let song = PrintSong { text: "{title: T}\n[Am] [F] [G] x2 [Am]\n".into(), shift: 0, number: None, ..Default::default() };
        let pdf = String::from_utf8_lossy(&songs_pdf("T", &[song], None, Enharmonic::Auto)).into_owned();
        assert!(pdf.contains("(Am  F  G  x2  Am)"));
    }

    #[test]
    fn long_lines_wrap() {
        let long = format!("T\n\n[C]{}\n", "palavra ".repeat(40));
        let pdf = songs_pdf("x", &[PrintSong { text: long, shift: 0, number: None, ..Default::default() }], None, Enharmonic::Auto);
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.matches("/F3 11.0 Tf").count() >= 3);
    }
}
