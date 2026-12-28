//! Sheet music and other files attached to a song (MobileSheets' core,
//! SongbookPro "PDF Songs"): PDF pages drawn with the pure-Rust `hayro`
//! renderer, images with `image`; white margins can be cut off ("Auto crop")
//! and colours turned around for dark stages ("Invert pdf colors").

use crate::i18n::tr;
use eframe::egui::ColorImage;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum FileKind {
    Pdf,
    Image,
    Audio,
    Other,
}

pub fn kind_of(path: &Path) -> FileKind {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    match ext.as_str() {
        "pdf" => FileKind::Pdf,
        "png" | "jpg" | "jpeg" | "webp" => FileKind::Image,
        "mp3" | "wav" | "ogg" | "oga" | "flac" | "m4a" | "aac" | "mp4" => FileKind::Audio,
        _ => FileKind::Other,
    }
}

/// File endings offered by a computer's window for opening files.
pub const EXT_SHEETS: [&str; 5] = ["pdf", "png", "jpg", "jpeg", "webp"];
pub const EXT_AUDIO: [&str; 8] = ["mp3", "wav", "ogg", "oga", "flac", "m4a", "aac", "mp4"];

/// MIME types offered in the file picker for each use.
pub const MIME_SHEETS: &str = "application/pdf,image/png,image/jpeg,image/webp";
pub const MIME_AUDIO: &str = "audio/*,audio/mpeg,audio/wav,audio/x-wav,audio/ogg,audio/flac,audio/mp4,audio/aac";
pub const MIME_SONGS: &str = "text/*,application/octet-stream,application/json,application/pdf,application/zip,application/x-zip-compressed,text/xml,application/xml,image/png,image/jpeg,image/webp";

/// Number of pages (1 for an image, 0 if it can't be read).
pub fn page_count(path: &Path) -> usize {
    match kind_of(path) {
        FileKind::Image => 1,
        FileKind::Pdf => std::fs::read(path).ok().and_then(|b| hayro::hayro_syntax::Pdf::new(b).ok()).map(|p| p.pages().len()).unwrap_or(0),
        _ => 0,
    }
}

/// Size of a page in points (width, height), for laying out before it is drawn.
pub fn page_size(path: &Path, page: usize) -> Option<(f32, f32)> {
    match kind_of(path) {
        FileKind::Image => image::image_dimensions(path).ok().map(|(w, h)| (w as f32, h as f32)),
        FileKind::Pdf => {
            let pdf = hayro::hayro_syntax::Pdf::new(std::fs::read(path).ok()?).ok()?;
            let p = pdf.pages().get(page)?;
            Some(p.render_dimensions())
        }
        _ => None,
    }
}

const MOST_IN_PICTURE: usize = 60;

/// All pages of a PDF, one under the other, as one PNG file (OpenSong "Export image").
pub fn pdf_to_png(pdf: &Path, png: &Path, width: u32) -> Result<(), String> {
    let sheet = Sheet::open(pdf)?;
    if sheet.pages() == 0 {
        return Err(tr("PDF sem páginas").into());
    }
    // all of them are in memory at once
    if sheet.pages() > MOST_IN_PICTURE {
        return Err(crate::tf!("são {n} páginas e uma imagem leva até {most}: use o PDF", n = sheet.pages(), most = MOST_IN_PICTURE));
    }
    let pages: Vec<ColorImage> = (0..sheet.pages()).map(|i| sheet.draw(i, width)).collect::<Result<_, _>>()?;
    let w = pages.iter().map(|p| p.size[0]).max().unwrap_or(width as usize);
    let h: usize = pages.iter().map(|p| p.size[1]).sum();
    let mut out = image::RgbaImage::from_pixel(w as u32, h as u32, image::Rgba([255, 255, 255, 255]));
    let mut y0 = 0;
    for p in &pages {
        for y in 0..p.size[1] {
            for x in 0..p.size[0] {
                let c = p.pixels[y * p.size[0] + x];
                out.put_pixel(x as u32, (y0 + y) as u32, image::Rgba([c.r(), c.g(), c.b(), 255]));
            }
        }
        y0 += p.size[1];
    }
    if let Some(d) = png.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    out.save_with_format(png, image::ImageFormat::Png).map_err(|e| e.to_string())
}

/// A file of sheet music, read once however many of its pages are drawn.
pub enum Sheet {
    Pdf(hayro::hayro_syntax::Pdf),
    Image(image::DynamicImage),
}

/// The tallest picture that every graphics card takes.
const MOST_SIDE: u32 = 8192;

impl Sheet {
    pub fn open(path: &Path) -> Result<Self, String> {
        match kind_of(path) {
            FileKind::Pdf => {
                let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
                Ok(Sheet::Pdf(hayro::hayro_syntax::Pdf::new(bytes).map_err(|_| tr("PDF ilegível").to_string())?))
            }
            FileKind::Image => Ok(Sheet::Image(image::open(path).map_err(|e| e.to_string())?)),
            _ => Err(tr("não é uma partitura").into()),
        }
    }

    pub fn pages(&self) -> usize {
        match self {
            Sheet::Pdf(pdf) => pdf.pages().len(),
            Sheet::Image(_) => 1,
        }
    }

    /// Draw one page about `width` pixels wide.
    pub fn draw(&self, page: usize, width: u32) -> Result<ColorImage, String> {
        match self {
            Sheet::Pdf(pdf) => draw_pdf(pdf, page, width),
            Sheet::Image(im) => {
                let most = width.max(64) * 2;
                // (a long screenshot is taller than a graphics card takes)
                let rgba = if im.width() > most || im.height() > MOST_SIDE { im.resize(most, MOST_SIDE, image::imageops::FilterType::Triangle).to_rgba8() } else { im.to_rgba8() };
                Ok(ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw()))
            }
        }
    }
}

pub fn render(path: &Path, page: usize, width: u32, crop: bool, invert: bool) -> Result<ColorImage, String> {
    let mut img = Sheet::open(path)?.draw(page, width)?;
    if crop {
        img = auto_crop(&img);
    }
    if invert {
        for p in img.pixels.iter_mut() {
            let [r, g, b, a] = p.to_srgba_unmultiplied();
            *p = eframe::egui::Color32::from_rgba_unmultiplied(255 - r, 255 - g, 255 - b, a);
        }
    }
    Ok(img)
}

fn draw_pdf(pdf: &hayro::hayro_syntax::Pdf, page: usize, width: u32) -> Result<ColorImage, String> {
    use hayro::hayro_interpret::InterpreterSettings;
    use hayro::vello_cpu::color::palette::css::WHITE;
    use hayro::{PixmapSettings, RenderCache, RenderSettings};
    let pages = pdf.pages();
    let p = pages.get(page).ok_or(tr("página inexistente"))?;
    let (pw, ph) = p.render_dimensions();
    // keep the bitmap under ~4000 px either way
    let scale = (width as f32 / pw.max(1.0)).clamp(0.2, 6.0).min(4000.0 / ph.max(1.0)).min(4000.0 / pw.max(1.0));
    // a page like a thread has no picture, and a graphics card stops the app on an empty one
    if !(pw * scale >= 1.0 && ph * scale >= 1.0) {
        return Err(tr("PDF ilegível").into());
    }
    let cache = RenderCache::new();
    let pix = hayro::render(
        p,
        &cache,
        &InterpreterSettings::default(),
        &RenderSettings::default(),
        &PixmapSettings { x_scale: scale, y_scale: scale, bg_color: WHITE },
    );
    let (w, h) = (pix.width() as usize, pix.height() as usize);
    let rgba = pix.take_rgba8(hayro::vello_cpu::peniko::ImageAlphaType::Alpha);
    Ok(ColorImage::from_rgba_unmultiplied([w, h], &rgba))
}

/// Cut white margins, keeping a little border (MobileSheets/SongbookPro "Auto crop").
pub fn auto_crop(img: &ColorImage) -> ColorImage {
    let [w, h] = img.size;
    let ink = |x: usize, y: usize| {
        let c = img.pixels[y * w + x];
        let l = (c.r() as u32 * 3 + c.g() as u32 * 6 + c.b() as u32) / 10;
        c.a() > 40 && l < 200
    };
    let row_has = |y: usize| (0..w).step_by(2).any(|x| ink(x, y));
    let col_has = |x: usize| (0..h).step_by(2).any(|y| ink(x, y));
    let top = (0..h).find(|y| row_has(*y));
    let Some(top) = top else { return img.clone() };
    let bottom = (0..h).rev().find(|y| row_has(*y)).unwrap_or(h - 1);
    let left = (0..w).find(|x| col_has(*x)).unwrap_or(0);
    let right = (0..w).rev().find(|x| col_has(*x)).unwrap_or(w - 1);
    let pad = (w.min(h) / 50).max(4);
    // trim margins only: never more than 12% from any side, so a page that is
    // mostly empty keeps its shape instead of becoming a thin strip
    let (mx, my) = (w * 12 / 100, h * 12 / 100);
    let (x0, y0) = (left.saturating_sub(pad).min(mx), top.saturating_sub(pad).min(my));
    let (x1, y1) = ((right + pad).min(w - 1).max(w - 1 - mx), (bottom + pad).min(h - 1).max(h - 1 - my));
    if x1 <= x0 || y1 <= y0 || ((x1 - x0) * (y1 - y0)) as f32 > 0.97 * (w * h) as f32 {
        return img.clone();
    }
    let (cw, ch) = (x1 - x0 + 1, y1 - y0 + 1);
    let mut pixels = Vec::with_capacity(cw * ch);
    for y in y0..=y1 {
        pixels.extend_from_slice(&img.pixels[y * w + x0..=y * w + x1]);
    }
    ColorImage { size: [cw, ch], pixels }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Color32;

    #[test]
    fn crop_cuts_white_margins() {
        let (w, h) = (200, 100);
        let mut img = ColorImage::new([w, h], Color32::WHITE);
        for y in 40..60 {
            for x in 50..150 {
                img.pixels[y * w + x] = Color32::BLACK;
            }
        }
        let c = auto_crop(&img);
        // at most 12% comes off each side
        assert_eq!(c.size, [200 - 2 * 24, 100 - 2 * 12], "{:?}", c.size);
        // a page with ink near the edges loses only the white border
        let mut img = ColorImage::new([w, h], Color32::WHITE);
        for y in 10..92 {
            for x in 12..190 {
                img.pixels[y * w + x] = Color32::BLACK;
            }
        }
        let c = auto_crop(&img);
        assert!(c.size[0] >= 178 && c.size[0] < 190 && c.size[1] >= 82 && c.size[1] < 92, "{:?}", c.size);
    }

    #[test]
    fn kinds() {
        assert_eq!(kind_of(Path::new("a/B.PDF")), FileKind::Pdf);
        assert_eq!(kind_of(Path::new("x.jpeg")), FileKind::Image);
        assert_eq!(kind_of(Path::new("x.m4a")), FileKind::Audio);
        assert_eq!(kind_of(Path::new("x.doc")), FileKind::Other);
    }

    /// Android's graphics stop the app on an empty picture, or on one too big.
    #[test]
    fn every_page_drawn_is_one_a_graphics_card_takes() {
        let dir = std::env::temp_dir().join(format!("palco-sides-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let pdf = dir.join("a.pdf");
        for (w, h, drawn) in [(600, 800, true), (3000, 100, true), (1_000_000, 100, false), (200, 1_000_000, false), (1_000_000, 1_000_000, true)] {
            let text = format!("%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj 2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj 3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 {w} {h}]>>endobj\ntrailer<</Root 1 0 R>>");
            std::fs::write(&pdf, text).unwrap();
            let page = render(&pdf, 0, 900, true, false);
            assert_eq!(page.is_ok(), drawn, "{w}×{h}");
            assert!(page.map_or(true, |p| p.size.iter().all(|n| (1..=4001).contains(n))), "{w}×{h}");
        }
        let png = dir.join("a.png");
        for (w, h) in [(300, 20_000), (20_000, 1), (1, 20_000)] {
            image::RgbaImage::new(w, h).save(&png).unwrap();
            let size = render(&png, 0, 900, true, false).unwrap().size;
            assert!(size.iter().all(|n| (1..=8192).contains(n)), "{w}×{h}: {size:?}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
