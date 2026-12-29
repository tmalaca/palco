//! After an import: what came in, and which of the file's sets to keep.

use super::panels::primary_button;
use super::*;

impl PalcoApp {
    /// Open the first imported song, say what came in, and when several songs came in
    /// (from any format, or several files at once) ask whether to make a set of them in
    /// that order, named after the file (`one`: the only file imported). A file that brought
    /// its own sets is not offered another; with several, ask which to keep. `sets_from`:
    /// where they begin in the library's list.
    pub(super) fn after_import(&mut self, songs: &[u64], sets_from: usize, one: Option<&Path>, errs: Vec<String>, info: Vec<String>, now: f64) {
        let sets = self.lib.sets.len().saturating_sub(sets_from);
        let came: Vec<(String, bool)> = self.lib.sets.iter().skip(sets_from).filter(|s| !s.folder).map(|s| (s.uid.clone(), true)).collect();
        self.pdf_set = (songs.len() > 1 && came.is_empty()).then(|| (songs.to_vec(), Self::set_name_for(one)));
        if let Some(&id) = songs.first() {
            self.pause_set();
            self.open_song(id, now);
            // show the first imported song
            if matches!(self.panel, Some(Panel::Import) | Some(Panel::FilePick)) {
                self.panel = None;
                self.songs_open = false;
            }
        }
        // several songs: ask whether to make a set of them
        if self.pdf_set.as_ref().map(|(ids, _)| ids.len() > 1).unwrap_or(false) {
            self.panel = Some(Panel::PdfSet);
            self.songs_open = false;
        }
        self.import_sets = if came.len() > 1 { came } else { Vec::new() };
        if !self.import_sets.is_empty() {
            self.panel = Some(Panel::ImportSets);
            self.songs_open = false;
        }
        let mut summary = if songs.is_empty() { String::new() } else { crate::tf!("{} música(s) nova(s)", songs.len()) };
        if sets > 0 {
            summary += &crate::tf!(" · {n} alinhamento(s) ou pasta(s)", n = sets);
            // (sets alone: songs that were here already)
            summary = summary.trim_start_matches(" · ").to_string();
        }
        // a problem first, else what was found ("3 song(s) found in the PDF"), else the count
        let msg = errs.into_iter().next().or_else(|| info.into_iter().next()).or_else(|| (!summary.is_empty()).then_some(summary));
        if let Some(m) = msg {
            self.toast(m, now);
        }
    }

    /// "This file has 5 sets: import them all?", each with a tick to keep it. They are in the
    /// library already: "OK" goes by the ticks, and Escape keeps them all.
    pub(super) fn import_sets_panel(&mut self, ui: &mut Ui, now: f64) {
        // by identity: a sync may move or remove sets while this is open
        let lib = &self.lib;
        self.import_sets.retain(|(uid, _)| lib.sets.iter().any(|s| &s.uid == uid));
        if self.import_sets.is_empty() {
            self.panel = None;
            return;
        }
        let n = self.import_sets.len();
        ui.label(RichText::new(crate::tf!("Este ficheiro tem {n} alinhamentos. Quer importá-los todos?")).size(17.0));
        ui.label(RichText::new(tr("Cada um fica com as músicas pela ordem que tinha. As músicas ficam todas na biblioteca, mesmo as dos alinhamentos que não quiser.")).size(13.0).color(DARK_LABEL));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            for (label, keep) in [(tr("Marcar todos"), true), (tr("Desmarcar todos"), false)] {
                if ui.button(label).clicked() {
                    self.import_sets.iter_mut().for_each(|x| x.1 = keep);
                }
            }
        });
        egui::ScrollArea::vertical().max_height((ui.ctx().screen_rect().height() - 380.0).max(120.0)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            for (uid, keep) in self.import_sets.iter_mut() {
                let Some(s) = self.lib.sets.iter().find(|s| &s.uid == uid) else { continue };
                ui.checkbox(keep, RichText::new(crate::tf!("{name} · {n} música(s)", name = s.name, n = s.songs.len())).size(16.0));
                let first: Vec<String> = s.songs.iter().take(3).filter_map(|id| self.lib.song(*id)).map(library::song_title).collect();
                if !first.is_empty() {
                    let more = if s.songs.len() > 3 { ", …" } else { "" };
                    ui.indent(("first songs", uid.as_str()), |ui| ui.label(RichText::new(first.join(", ") + more).size(12.0).color(DARK_LABEL)));
                }
            }
        });
        ui.add_space(8.0);
        let kept = self.import_sets.iter().filter(|x| x.1).count();
        let mut done = false;
        ui.horizontal_wrapped(|ui| {
            if primary_button(ui, tr("Importar todos"), APP_COLOR) {
                self.import_sets.iter_mut().for_each(|x| x.1 = true);
                done = true;
            }
            if kept < n && kept > 0 && ui.button(crate::tf!("Só os {k} escolhidos", k = kept)).clicked() {
                done = true;
            }
            if ui.button(tr("Nenhum alinhamento")).clicked() {
                self.import_sets.iter_mut().for_each(|x| x.1 = false);
                done = true;
            }
        });
        if done {
            self.keep_ticked_sets(now);
        }
    }

    /// Take out the sets just imported that are not ticked. Their songs stay.
    pub(super) fn keep_ticked_sets(&mut self, now: f64) {
        let mut left = 0;
        for (uid, keep) in std::mem::take(&mut self.import_sets) {
            let Some(si) = self.lib.sets.iter().position(|s| s.uid == uid) else { continue };
            if keep {
                left += 1;
                continue;
            }
            self.lib.remove_set(si);
            // the sets after it move one place up
            let moved = |x: usize| if x == si { None } else { Some(x - usize::from(x > si)) };
            self.active_set = self.active_set.and_then(moved);
            self.set_view = self.set_view.and_then(moved);
            self.paused_set = self.paused_set.and_then(|(x, p)| moved(x).map(|x| (x, p)));
            self.set_undo = self.set_undo.take().and_then(|(x, o)| moved(x).map(|x| (x, o)));
        }
        self.dirty = true;
        self.panel = None;
        if left > 0 {
            self.songs_open = true;
            self.songs_tab = 1;
            self.set_view = None;
        }
        self.toast(crate::tf!("{k} alinhamento(s) importado(s)", k = left), now);
    }
}
