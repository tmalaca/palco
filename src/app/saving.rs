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

    pub(super) fn save_before_leaving(&mut self) {
        if self.dirty || self.conn.login_pending {
            if let Err(e) = self.save_now() {
                eprintln!("could not save the library: {e}");
            }
        }
    }

    pub(super) fn save_now(&mut self) -> std::io::Result<()> {
        if let Some(p) = &self.data_file {
            match &self.login_file {
                Some(login) => {
                    let problem = crate::storage::save_apart(&self.lib, p, login)?;
                    self.conn.login_pending = problem.is_some();
                    if let Some(e) = problem {
                        let msg = crate::tf!("Não consegui guardar a palavra-passe da nuvem: {e}");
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
}
