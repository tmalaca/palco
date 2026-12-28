//! When the library is saved and copied (how: `storage.rs`).

use super::*;

impl PalcoApp {
    /// Save what changed: at once, then at most once a second while changes go on.
    pub(super) fn save_if_dirty(&mut self, ctx: &egui::Context, now: f64) {
        // remember the set playing, to reopen it next time
        let playing = self.active_set.and_then(|i| self.lib.sets.get(i)).map(|s| (s.name.clone(), self.set_pos));
        if playing != self.lib.last_set && !self.shot_mode {
            self.lib.last_set = playing;
            self.dirty = true;
        }
        self.hold_unsaved(ctx);
        self.keep_draft_file(ctx, now);
        if !self.dirty {
            return;
        }
        let wait = self.saved_at + if self.save_failed { 5.0 } else { 1.0 } - now;
        if wait > 0.0 {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
            return;
        }
        self.saved_at = now;
        if let Err(e) = self.save_now() {
            self.save_failed = true;
            self.toast(crate::tf!("Não consegui guardar a biblioteca: {e}"), now);
            return;
        }
        self.save_failed = false;
        self.weekly_backup(now);
    }

    /// The window is being closed: if the library cannot be saved, it stays open and says so.
    /// Closed again with that on the screen, it closes.
    fn hold_unsaved(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        if !self.keep_draft(self.saved_at) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            return;
        }
        if !self.dirty {
            return;
        }
        if let Err(e) = self.save_now() {
            self.save_failed = true;
            let msg = crate::tf!("Não consegui guardar a biblioteca: {e}. Se fechar agora, perde as últimas alterações. Para sair mesmo assim, feche outra vez.");
            if self.notice.as_ref() != Some(&msg) {
                self.notice = Some(msg);
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            }
        }
    }

    pub(super) fn save_before_leaving(&mut self) {
        // also what is in the editor
        let kept = self.keep_draft(self.saved_at);
        // a recording under way is kept too
        self.rec_stop(self.saved_at);
        if self.dirty || self.conn.login_pending {
            if let Err(e) = self.save_now() {
                eprintln!("could not save the library: {e}");
            }
        }
        if kept && !self.dirty {
            self.panel = self.panel.filter(|p| *p != Panel::Editor); // it is in the library
            self.keep_draft_file(&egui::Context::default(), 0.0);
        }
    }

    pub(super) fn save_now(&mut self) -> std::io::Result<()> {
        if let Some(p) = &self.data_file {
            match &self.login_file {
                Some(login) => {
                    let problem = crate::storage::save_apart(&self.lib, p, login)?;
                    self.conn.login_pending = problem.is_some();
                    if let Some(e) = problem {
                        let msg = crate::tf!("Não consegui guardar as permissões e o acesso à nuvem: {e}");
                        if !self.conn.cloud_note.contains(&msg) {
                            self.add_cloud_note(msg.clone());
                            self.toast(msg, self.saved_at);
                        }
                    }
                }
                None => crate::storage::save(&self.lib, p)?,
            }
        }
        self.dirty = false;
        if self.panel != Some(Panel::Editor) { self.retire_draft(); }
        Ok(())
    }

    /// Keep a copy of the library in the export folder before it is replaced.
    pub(crate) fn keep_copy(&self, name: &str) -> std::io::Result<()> {
        if self.data_file.is_none() {
            // these are the examples: they must not replace a good backup
            return Err(std::io::Error::other(tr("a biblioteca não foi aberta")));
        }
        match &self.export_dir {
            Some(d) => crate::storage::save_backup(&self.lib, &d.join(name)),
            None => Err(std::io::Error::other(tr("Sem pasta para guardar"))),
        }
    }

    /// SongbookPro "Automatically save a backup to your local device weekly":
    /// at most once every 7 days, after a change, refresh the backup file.
    pub(super) fn weekly_backup(&mut self, now: f64) {
        const WEEK: u64 = 7 * 24 * 3600;
        let time = library::unix_now();
        // nothing is being saved (the library could not be read): it must not replace a backup
        if self.data_file.is_none() || !self.lib.settings.auto_backup || self.shot_mode || time.saturating_sub(self.lib.last_backup) < WEEK {
            return;
        }
        match self.keep_copy(BACKUP_FILE) {
            Ok(()) => {
                self.lib.last_backup = time;
                self.dirty = true;
            }
            Err(e) => {
                if !self.backup_warned {
                    self.backup_warned = true;
                    self.toast(crate::tf!("Não consegui fazer a cópia de segurança: {e}"), now);
                }
            }
        }
    }

    /// Put a joined library in place: the song and the set on screen stay, if they still exist.
    pub(super) fn replace_joined(&mut self, joined: Library, now: f64) {
        let active = self.active_set.and_then(|i| self.lib.sets.get(i)).map(|s| s.uid.clone());
        self.lib = joined;
        self.sheet.forget(); // files may have come with it
        self.dirty = true;
        self.desk.inspection = None;
        // sets may have come, gone or changed places
        self.paused_set = None;
        self.set_view = None;
        self.active_set = active.and_then(|u| self.lib.sets.iter().position(|s| s.uid == u));
        if let Some(set) = self.active_set.and_then(|i| self.lib.sets.get(i)) {
            match set.songs.iter().position(|id| Some(*id) == self.current) {
                Some(p) if set.songs.get(self.set_pos).copied() != self.current => self.set_pos = p,
                Some(_) => {}
                None => self.active_set = None,
            }
        }
        if self.current_song().is_none() {
            self.current = None;
            if let Some(id) = self.lib.songs.first().map(|s| s.id) {
                // a sync does not take the person away from the home screen
                let mode = self.desk.mode;
                self.open_song(id, now);
                self.desk.mode = mode;
            }
        }
    }
}
