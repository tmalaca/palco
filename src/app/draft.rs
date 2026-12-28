//! What is being written in the editor, kept on the disk every second beside the library, so
//! that it survives the app being killed (Android ends the ones left behind without a word).

use super::*;

#[derive(serde::Serialize, serde::Deserialize)]
struct Draft {
    /// the song's id, uid and text when editing began; none for a new song
    song: Option<(u64, String, String)>,
    text: String,
    /// the library had this text, but not yet on the disk
    #[serde(default)]
    handed: bool,
}

/// What of the editor's text is on the disk.
#[derive(Default)]
pub(crate) struct Kept {
    text: Option<String>,
    at: f64,
    failed: bool,
    /// the library in memory has the editor's text; `save_now` puts it on the disk
    handed: bool,
    /// the file cannot be removed, and that was said
    stuck: bool,
}

impl PalcoApp {
    fn draft_file(&self) -> Option<PathBuf> {
        self.data_file.as_ref().map(|p| p.with_file_name("rascunho.json"))
    }

    /// Do not reuse the one recovery file before the previous edit is on disk, even if that
    /// file could not be written either.
    pub(super) fn ready_for_editor(&mut self) -> bool {
        if self.dirty && (self.draft_kept.text.is_some() || self.draft_kept.handed) {
            if let Err(e) = self.save_now() {
                self.notice = Some(crate::tf!("Não consegui guardar a biblioteca: {e}"));
                return false;
            }
        }
        true
    }

    /// The text went to the library in memory: until that is saved, the draft is the only
    /// copy on the disk.
    pub(super) fn hand_draft(&mut self) {
        self.draft_kept.handed = true;
    }

    /// The library is on the disk.
    pub(super) fn draft_saved(&mut self) {
        let handed = std::mem::take(&mut self.draft_kept.handed);
        if self.panel != Some(Panel::Editor) {
            self.retire_draft();
        } else if let Some(file) = self.draft_file().filter(|_| handed && self.draft_kept.text.is_some()) {
            self.persist_draft(&file, self.saved_at); // the file must not say it is the only copy
        }
    }

    fn only_copy(&self) -> bool {
        self.draft_kept.handed && self.dirty
    }

    /// "Cancelar" gives up what was written since the last save, and nothing before it.
    pub(super) fn give_up_draft(&mut self, now: f64) {
        if !self.only_copy() {
            return self.retire_draft();
        }
        if let Some((_, _, handed)) = &self.editor_song {
            self.editor_text.clone_from(handed);
        }
        if let Some(file) = self.draft_file().filter(|_| self.draft_kept.text.as_ref() != Some(&self.editor_text)) {
            self.persist_draft(&file, now);
        }
    }

    fn retire_draft(&mut self) {
        if self.draft_kept.text.is_none() { return; }
        let Some(file) = self.draft_file() else { return };
        match std::fs::remove_file(file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                // tried again at every frame, said once
                if !self.draft_kept.stuck && self.notice.is_none() {
                    self.draft_kept.stuck = true;
                    self.notice = Some(crate::tf!("Não consegui remover o rascunho: {e}"));
                }
            }
            _ => self.draft_kept = Kept::default(),
        }
    }

    /// Every frame, and after the last save: keep what is being written, and take the draft
    /// away once the library has it or it was given up.
    pub(super) fn keep_draft_file(&mut self, ctx: &egui::Context, now: f64) {
        let Some(file) = self.draft_file() else { return };
        if self.panel != Some(Panel::Editor) {
            if !self.dirty {
                self.retire_draft();
            }
            return;
        }
        if !self.draft_written() && !self.only_copy() {
            self.retire_draft();
            return;
        }
        if self.draft_kept.text.as_ref() == Some(&self.editor_text) {
            return;
        }
        let wait = self.draft_kept.at + 1.0 - now;
        if (self.draft_kept.text.is_some() || self.draft_kept.failed) && wait > 0.0 {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
            return;
        }
        self.persist_draft(&file, now);
        if self.draft_kept.failed {
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
    }

    /// The Save button must not leave the previous second's text as the recovery copy.
    pub(super) fn flush_editor(&mut self, now: f64) -> bool {
        if let Some(file) = self.draft_file() {
            if (self.draft_written() || self.only_copy()) && self.draft_kept.text.as_ref() != Some(&self.editor_text) {
                self.persist_draft(&file, now);
                return !self.draft_kept.failed;
            }
        }
        true
    }

    fn persist_draft(&mut self, file: &std::path::Path, now: f64) {
        let draft = Draft { song: self.editor_song.clone(), text: self.editor_text.clone(), handed: self.draft_kept.handed };
        if let Err(e) = crate::storage::write_beside(&draft, file).and_then(|tmp| std::fs::rename(tmp, file)) {
            if !self.draft_kept.failed {
                self.toast(crate::tf!("Não consegui guardar o rascunho: {e}"), now);
            }
            self.draft_kept.failed = true;
            self.draft_kept.at = now;
            return;
        }
        self.draft_kept = Kept { text: Some(draft.text), at: now, failed: false, handed: draft.handed, stuck: false };
    }

    /// The app was killed with the editor open: what was being written goes to the library.
    pub(super) fn recover_draft(&mut self) {
        let Some(bytes) = self.draft_file().and_then(|f| std::fs::read(f).ok()) else { return };
        let Ok(Draft { song, mut text, handed }) = serde_json::from_slice(&bytes) else { return };
        self.draft_kept.text = Some(text.clone()); // taken away after the next save
        if let Some((_, _, before)) = song.as_ref().filter(|_| handed && text.trim().is_empty()) {
            text.clone_from(before); // the box was emptied, and an empty song is never saved
        }
        let untouched = !handed && song.as_ref().is_some_and(|s| s.2 == text);
        let saved = match &song {
            Some((_, uid, _)) => {
                let current = crate::names::current(&self.lib.renamed, uid);
                self.lib.songs.iter().any(|s| s.uid == current && s.text == text)
            }
            None => self.lib.songs.iter().any(|s| s.text == text),
        };
        if text.trim().is_empty() || untouched || saved {
            return;
        }
        let id = match song {
            Some((id, uid, base)) => self.lib.save_edit(id, &uid, &base, text),
            None => self.lib.add_song(text),
        };
        self.lib.last_song = Some(id);
        self.dirty = true;
        crate::i18n::set_language(self.lib.settings.language);
        let title = self.lib.song(id).map(library::song_title).unwrap_or_default();
        let msg = crate::tf!("A app fechou enquanto escrevia \"{title}\". O que estava escrito foi guardado.");
        self.notice = Some(self.notice.take().map_or(msg.clone(), |n| format!("{n}\n\n{msg}")));
    }
}
