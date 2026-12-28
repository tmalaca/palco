//! Songs and sets as a PDF or a picture: made beside the screen, then saved or printed.

use super::*;
use crate::pdfout::{self, LeftOut, PrintSong};
use crate::sheet::{self, FileKind};
use std::sync::mpsc::{channel, Receiver, TryRecvError};

/// What a document is made for.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Use {
    Save,
    Print,
    /// one PNG picture, to send in a message
    Picture,
}

/// All that is needed to make a document, whatever changes in the library meanwhile.
struct Order {
    title: String,
    songs: Vec<PrintSong>,
    cover: Option<String>,
    enharmonic: Enharmonic,
    dir: PathBuf,
}

/// A document ready in the app's folder.
struct Made {
    title: String,
    path: PathBuf,
    left: LeftOut,
}

/// A document on its way.
pub(crate) struct Printing {
    what: Use,
    done: Receiver<Result<Made, String>>,
}

impl Order {
    fn make(self) -> Result<Made, String> {
        // sheet music that is one PDF goes as it is
        let as_it_is = match self.songs.as_slice() {
            [s] if self.cover.is_none() && s.sheets.len() == 1 && sheet::kind_of(&s.sheets[0]) == FileKind::Pdf => std::fs::read(&s.sheets[0]).ok(),
            _ => None,
        };
        let (bytes, left) = match as_it_is {
            Some(bytes) => (bytes, LeftOut::default()),
            None => pdfout::songs_pdf_up_to(pdfout::MOST_SHEETS, &self.title, &self.songs, self.cover.as_deref(), self.enharmonic),
        };
        let path = self.dir.join(format!("{}.pdf", library::safe_file_name(&self.title)));
        std::fs::create_dir_all(&self.dir).and_then(|_| std::fs::write(&path, bytes)).map_err(|e| crate::tf!("Não foi possível guardar: {e}"))?;
        Ok(Made { title: self.title, path, left })
    }
}

/// What the person should know about a document that is not whole.
fn missing(left: &LeftOut) -> Option<String> {
    let lines = [
        (left.files, crate::tf!("Ficheiros de partitura em falta ou ilegíveis: {}", left.files)),
        (left.pages, crate::tf!("Páginas que não foi possível desenhar: {}", left.pages)),
        (left.over, crate::tf!("Páginas a mais: {} (o máximo são {} páginas de partitura)", left.over, pdfout::MOST_SHEETS)),
    ];
    let lines: Vec<String> = lines.into_iter().filter(|l| l.0 > 0).map(|l| l.1).collect();
    (!lines.is_empty()).then(|| format!("{}\n{}", tr("O PDF ficou incompleto."), lines.join("\n")))
}

impl PalcoApp {
    /// Songs of the current song or a set, as printed.
    fn print_songs(&self, set: Option<usize>) -> (String, Vec<crate::pdfout::PrintSong>) {
        match set.and_then(|i| self.lib.sets.get(i)) {
            Some(s) => {
                let songs = s
                    .songs
                    .iter()
                    .enumerate()
                    .filter_map(|(i, id)| {
                        let song = self.lib.song(*id)?;
                        Some(crate::pdfout::PrintSong { text: song.text.clone(), shift: self.lib.set_shift(s, song), number: Some(i + 1), sheets: Self::sheets_of(song) })
                    })
                    .collect();
                (s.name.clone(), songs)
            }
            None => match self.current_song() {
                Some(s) => {
                    let title = song::parse(&s.text).meta.title;
                    let shift = self.shown_transpose(&s);
                    (title, vec![crate::pdfout::PrintSong { text: s.text.clone(), shift, number: None, sheets: Self::sheets_of(&s) }])
                }
                None => (String::new(), Vec::new()),
            },
        }
    }

    /// The files a song shows in place of its text.
    fn sheets_of(song: &Song) -> Vec<PathBuf> {
        let shown = song.files.iter().filter(|f| Self::has_sheet(song) && matches!(f.kind, FileKind::Pdf | FileKind::Image));
        shown.map(|f| PathBuf::from(&f.path)).collect()
    }

    fn order(&self, set: Option<usize>) -> Option<Order> {
        let (title, songs) = self.print_songs(set);
        let cover = set.map(|i| self.lib.set_overview(i));
        (!songs.is_empty()).then(|| Order { title, songs, cover, enharmonic: self.s().enharmonic, dir: self.files_dir().join("pdf") })
    }

    /// Make the PDF while the screen waits (tests and pictures); its path in the app's folder.
    pub(super) fn make_pdf(&self, set: Option<usize>) -> Option<(String, PathBuf)> {
        let made = self.order(set)?.make().ok()?;
        Some((made.title, made.path))
    }

    /// "Guardar PDF" (SongbookPro "Print or save this song as a pdf"), "Imprimir" and the
    /// picture: the document is made beside the screen, one at a time.
    pub(super) fn print(&mut self, set: Option<usize>, what: Use, now: f64) {
        if self.printing.is_some() {
            return; // (it says so already)
        }
        let Some(order) = self.order(set) else {
            return self.toast(tr("Não foi guardado"), now);
        };
        let (tx, done) = channel();
        let language = crate::i18n::language();
        std::thread::spawn(move || {
            crate::i18n::set_language(language);
            let made = order.make().and_then(|mut m| {
                if what == Use::Picture {
                    let png = m.path.with_extension("png");
                    sheet::pdf_to_png(&m.path, &png, 1240).map_err(|e| crate::tf!("Não foi possível criar a imagem: {e}"))?;
                    m.path = png;
                }
                Ok(m)
            });
            let _ = tx.send(made); // nobody waits when the app was closed
        });
        self.printing = Some(Printing { what, done });
        self.toast = Some((tr("A preparar…").into(), now + 1.0));
    }

    /// Each frame: is the document ready?
    pub(super) fn printing_tick(&mut self, ctx: &egui::Context, now: f64) {
        let Some(job) = self.printing.take() else { return };
        let preparing = tr("A preparar…");
        match job.done.try_recv() {
            Err(TryRecvError::Empty) => {
                if self.toast.as_ref().is_none_or(|t| t.0 == preparing) {
                    self.toast = Some((preparing.into(), now + 1.0));
                }
                self.printing = Some(job);
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
            Ok(Ok(made)) => {
                self.toast.take_if(|t| t.0 == preparing);
                if let Some(msg) = missing(&made.left) {
                    // to be read and dismissed: noticed only on the stage, it is too late
                    self.notice = Some(self.notice.take().map_or(msg.clone(), |n| format!("{n}\n\n{msg}")));
                }
                self.hand_over(made, job.what, now);
            }
            Ok(Err(e)) => self.toast(e, now),
            // a file that stops the reader itself
            Err(TryRecvError::Disconnected) => self.toast(tr("Não foi guardado"), now),
        }
    }

    /// The document goes where it was asked for. Printing is the system's print screen
    /// (Android); on a computer the PDF opens in the usual PDF program, ready to print. When
    /// that fails it is saved instead.
    fn hand_over(&mut self, made: Made, what: Use, now: f64) {
        let name = library::safe_file_name(&made.title);
        match what {
            Use::Picture => return self.save_as(made.path, &format!("{name}.png"), "image/png", now),
            Use::Print if !self.shot_mode => {
                // on a computer the PDF program may keep the file busy: a new copy each time
                let shown = if cfg!(target_os = "android") {
                    made.path.clone()
                } else {
                    self.next_token += 1;
                    let copy = made.path.with_file_name(format!("{name} ({}).pdf", self.next_token));
                    if std::fs::copy(&made.path, &copy).is_ok() { copy } else { made.path.clone() }
                };
                if crate::ime::print(&shown.to_string_lossy(), &made.title) {
                    if cfg!(not(target_os = "android")) {
                        self.toast(tr("O PDF abriu noutro programa: imprima a partir daí"), now);
                    }
                    return;
                }
            }
            _ => {}
        }
        self.save_as(made.path, &format!("{name}.pdf"), "application/pdf", now);
    }
}
