//! What comes into the library from files: another app's songs and sets, sheet music and
//! recordings. Attached files are written in the app's own folder, under names never used.

use crate::i18n::tr;
use crate::library::{safe_file_name, song_title, Library, SongSet};
use crate::sheet::{kind_of, FileKind};
use crate::song;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};

/// What an import changed.
#[derive(Default, Debug)]
pub struct Added {
    /// the new songs
    pub songs: Vec<u64>,
    /// how many new sets and folders
    pub sets: usize,
    /// how many songs already here got their notes
    pub notes: usize,
}

/// The file's own name, without the mark of our temporary copy ("palco-in-") and the
/// number a file picker put before it ("1798304788687-concerto.pdf" → "concerto.pdf").
pub fn own_name(name: &str) -> &str {
    let name = name.strip_prefix("palco-in-").unwrap_or(name);
    match name.split_once('-') {
        Some((n, rest)) if n.len() >= 12 && !rest.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => rest,
        _ => name,
    }
}

/// A new file of ours in `dir`, filled by `fill`. Nothing stays if that fails.
fn new_file(dir: &Path, fill: impl FnOnce(&mut std::fs::File) -> std::io::Result<()>) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let part = dir.join(format!(".{}.part", crate::sync::new_uid()));
    let mut f = std::fs::File::create_new(&part).map_err(|e| e.to_string())?;
    let done = fill(&mut f);
    drop(f);
    if let Err(e) = done {
        let _ = std::fs::remove_file(&part);
        return Err(e.to_string());
    }
    Ok(part)
}

impl Library {
    /// Songs, sets and folders read from another app's file: songs added in order, each
    /// as a new song; sets get a free name. Returns the new song ids and the number of sets.
    pub fn add_imported(&mut self, imp: crate::importer::Imported) -> (Vec<u64>, usize) {
        let added = self.take_in(imp, false);
        (added.songs, added.sets)
    }

    /// The same for a file that may have come in before: only what is not here yet. A song
    /// with the same text, or that had it when it came, is the one here, and gets the file's notes if it has none; a set
    /// with the same name and songs is not made again.
    pub fn add_missing(&mut self, imp: crate::importer::Imported) -> Added {
        self.take_in(imp, true)
    }

    fn take_in(&mut self, imp: crate::importer::Imported, reuse: bool) -> Added {
        let mut added = Added::default();
        let mut here: HashMap<String, u64> = HashMap::new();
        // changed here since they came
        let mut came: HashMap<u64, u64> = HashMap::new();
        if reuse {
            let ids: HashMap<&str, u64> = self.songs.iter().map(|s| (s.uid.as_str(), s.id)).collect();
            came = self.brought.iter().filter_map(|(text, uid)| Some((*text, *ids.get(crate::names::current(&self.renamed, uid))?))).collect();
            for s in &self.songs {
                here.entry(s.text.trim().to_string()).or_insert(s.id);
            }
        }
        let sets_here = if reuse { self.sets.len() } else { 0 };
        let ids: Vec<u64> = imp
            .songs
            .into_iter()
            .map(|t| {
                let print = crate::sync::fnv(t.trim());
                here.get(t.trim()).or_else(|| came.get(&print)).copied().unwrap_or_else(|| {
                    let id = self.add_song(t);
                    let uid = self.songs.last().map(|s| s.uid.clone()).unwrap_or_default();
                    self.brought.insert(print, uid);
                    added.songs.push(id);
                    id
                })
            })
            .collect();
        let fresh: std::collections::HashSet<u64> = added.songs.iter().copied().collect();
        let places: HashMap<u64, usize> = self.songs.iter().enumerate().map(|(i, s)| (s.id, i)).collect();
        for (i, k) in imp.shifts {
            if let Some(p) = ids.get(i).filter(|id| fresh.contains(id)).and_then(|id| places.get(id)) {
                self.songs[*p].transpose = k;
            }
        }
        for (i, n) in imp.notes {
            let Some(id) = ids.get(i) else { continue };
            let new = fresh.contains(id);
            if let Some(s) = places.get(id).map(|p| &mut self.songs[*p]).filter(|s| new || (s.notes.trim().is_empty() && !n.trim().is_empty())) {
                s.notes = n;
                added.notes += usize::from(!new);
            }
        }
        let mut add_set = |lib: &mut Library, name: String, folder: bool, songs: Vec<u64>| -> Option<usize> {
            if (songs.is_empty() && name.trim().is_empty()) || lib.sets[..sets_here].iter().any(|s| lib.is_set(s, &name, folder, &songs)) {
                return None;
            }
            added.sets += 1;
            Some(lib.push_set(&name, folder, songs))
        };
        let mut made: Vec<Option<usize>> = Vec::new();
        for (name, folder, members) in imp.sets {
            let songs = members.into_iter().filter_map(|i| ids.get(i).copied()).collect();
            made.push(add_set(self, name, folder, songs));
        }
        // a song played in another key in a set
        for (si, i, k) in imp.set_keys {
            if let (Some(Some(li)), Some(id)) = (made.get(si), ids.get(i)) {
                self.sets[*li].keys.insert(*id, k);
            }
        }
        let norm = |t: &str| t.trim().to_lowercase();
        // by the name of its file (OpenSong's way), then the songs just brought in, then any with that title
        let mut titled: HashMap<String, u64> = HashMap::new();
        if !imp.sets_by_title.is_empty() {
            let files = imp.files.iter().filter_map(|(i, f)| Some((norm(f), *ids.get(*i)?)));
            let brought = ids.iter().filter_map(|id| Some((norm(&song_title(&self.songs[*places.get(id)?])), *id)));
            let all = self.songs.iter().map(|s| (norm(&song_title(s)), s.id));
            for (t, id) in files.chain(brought).chain(all) {
                titled.entry(t).or_insert(id);
            }
        }
        for (name, titles) in imp.sets_by_title {
            let songs = titles.iter().filter_map(|t| titled.get(&norm(t)).copied()).collect();
            add_set(self, name, false, songs);
        }
        added
    }

    /// Is `set` the one a file calls `name` (here maybe "name (2)"), with these songs? A
    /// folder may have got more songs since.
    fn is_set(&self, set: &SongSet, name: &str, folder: bool, songs: &[u64]) -> bool {
        let name = if name.trim().is_empty() { tr("Alinhamento importado") } else { name.trim() };
        let named = set.name.strip_prefix(name).is_some_and(|rest| rest.is_empty() || rest.starts_with(" ("));
        let text = |id: &u64| self.song(*id).map(|s| s.text.trim());
        set.folder == folder
            && named
            && if folder {
                songs.iter().all(|id| set.songs.iter().any(|x| text(x) == text(id)))
            } else {
                set.songs.iter().filter_map(text).eq(songs.iter().filter_map(text))
            }
    }

    /// Is this very file attached to some song?
    pub fn has_file(&self, bytes: &[u8]) -> bool {
        let same = |p: &str| std::fs::metadata(p).is_ok_and(|m| m.len() == bytes.len() as u64) && std::fs::read(p).is_ok_and(|b| b == bytes);
        self.songs.iter().flat_map(|s| &s.files).any(|f| same(&f.path))
    }

    /// Attach a copy called `name`: `src` stays where the person has it.
    pub fn attach_copy(&mut self, id: u64, src: &Path, name: &str, dir: &Path) -> Result<FileKind, String> {
        let ext = src.extension().and_then(|e| e.to_str()).unwrap_or_default();
        let mut from = std::fs::File::open(src).map_err(|e| e.to_string())?;
        let part = new_file(dir, |f| std::io::copy(&mut from, f).map(|_| ()))?;
        self.attach_as(id, &part, format!("{}.{ext}", name.replace(['/', '\\'], "_")), dir)
    }

    /// Attach a file called `name` with these contents.
    pub fn attach_bytes(&mut self, id: u64, name: &str, bytes: &[u8], dir: &Path) -> Result<FileKind, String> {
        let part = new_file(dir, |f| f.write_all(bytes))?;
        self.attach_as(id, &part, name.to_string(), dir)
    }

    /// Move a file of ours into the app's folder and attach it to a song
    /// (MobileSheets/SongbookPro "Files", "Import backing tracks"). When that fails it stays
    /// where it was: it may be a recording.
    pub fn attach(&mut self, id: u64, src: &Path, dir: &Path) -> Result<FileKind, String> {
        let name = own_name(src.file_name().and_then(|n| n.to_str()).unwrap_or("ficheiro")).to_string();
        self.move_in(id, src, name, dir)
    }

    /// The same for a song in the Trash; `None` when it is not there either.
    pub fn attach_deleted(&mut self, uid: &str, src: &Path, dir: &Path) -> Option<Result<FileKind, String>> {
        let item = self.trash.iter_mut().find(|t| t.song.uid == uid)?;
        let mut one = Library { songs: vec![item.song.clone()], ..Default::default() };
        let done = one.attach(item.song.id, src, dir);
        item.song = one.songs.remove(0);
        Some(done)
    }

    /// `src`, a copy just made, becomes the attachment the person sees as `name`. It does not
    /// stay behind when it cannot be used.
    fn attach_as(&mut self, id: u64, src: &Path, name: String, dir: &Path) -> Result<FileKind, String> {
        let done = self.move_in(id, src, name, dir);
        if done.is_err() {
            let _ = std::fs::remove_file(src);
        }
        done
    }

    fn move_in(&mut self, id: u64, src: &Path, name: String, dir: &Path) -> Result<FileKind, String> {
        let p = Path::new(&name);
        let kind = kind_of(p);
        if kind == FileKind::Other {
            return Err(tr("tipo de ficheiro não suportado (PDF, imagem ou áudio)").into());
        }
        // before the file is moved: without the song it stays where it was
        let song = self.song_mut(id).ok_or(tr("música não encontrada"))?;
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        // keep the extension: it tells what the file is
        let stem: String = safe_file_name(p.file_stem().and_then(|s| s.to_str()).unwrap_or("ficheiro")).chars().take(60).collect();
        let ext = p.extension().and_then(|e| e.to_str()).map(|e| e.to_lowercase()).unwrap_or_default();
        // never used before on any device: the cloud keeps all files in one folder, and a
        // corrected file must not be taken for the old one
        let unique = crate::sync::new_uid();
        let dest = dir.join(crate::sync::file_name(&format!("{}-{stem}.{ext}", &unique[..16])));
        if std::fs::rename(src, &dest).is_err() {
            // on another disk
            if let Err(e) = std::fs::copy(src, &dest) {
                let _ = std::fs::remove_file(&dest);
                return Err(e.to_string());
            }
            let _ = std::fs::remove_file(src);
        }
        song.files.push(song::Attachment { name, path: dest.to_string_lossy().into_owned(), kind });
        if matches!(kind, FileKind::Pdf | FileKind::Image) {
            // first sheet on a song without a chart of its own: show it
            let p = song::parse(&song.text);
            if p.blocks.iter().all(|b| !matches!(b, song::Block::Line(_) | song::Block::Tab(_))) {
                song.sheet = true;
            }
        }
        Ok(kind)
    }

    /// New song named after a file, with the file attached (PDF/image shown as the song).
    pub fn song_from_file(&mut self, src: &Path, dir: &Path) -> Result<u64, String> {
        let name = own_name(src.file_name().and_then(|n| n.to_str()).unwrap_or("ficheiro")).to_string();
        self.song_called(&name, |lib, id| lib.attach(id, src, dir))
    }

    /// The same for a file called `name` with these contents.
    pub fn song_from_bytes(&mut self, name: &str, bytes: &[u8], dir: &Path) -> Result<u64, String> {
        self.song_called(name, |lib, id| lib.attach_bytes(id, name, bytes, dir))
    }

    fn song_called(&mut self, file: &str, attach: impl FnOnce(&mut Self, u64) -> Result<FileKind, String>) -> Result<u64, String> {
        let stem = Path::new(file).file_stem().and_then(|n| n.to_str()).unwrap_or_default();
        let title: String = stem.replace(['_', '-'], " ").split_whitespace().collect::<Vec<_>>().join(" ");
        let id = self.add_song(format!("{}\n", if title.is_empty() { tr("Partitura") } else { &title }));
        if let Err(e) = attach(self, id) {
            self.songs.retain(|s| s.id != id);
            return Err(e);
        }
        if let Some(s) = self.song_mut(id) {
            s.sheet = s.files.iter().any(|f| matches!(f.kind, FileKind::Pdf | FileKind::Image));
        }
        Ok(id)
    }
}
