//! Sets and folders: what a song's menu offers in them, and picking songs folder by folder.

use super::*;

/// What was chosen in a song's menu.
pub(super) enum Ask {
    Edit(u64),
    Favorite(u64),
    /// song, and the set or folder that gets it
    AddTo(u64, usize),
}

/// The small line above the song lists: where the other options are.
pub(super) fn more_options_hint() -> &'static str {
    if cfg!(any(target_os = "android", target_os = "ios")) {
        tr("Mantenha o dedo numa música para mais opções (editar, favorita, pasta, alinhamento…).")
    } else {
        tr("Clique com o botão direito numa música para mais opções (editar, favorita, pasta, alinhamento…).")
    }
}

/// The part of the menu that is the same for every song of the set `si`.
pub(super) fn song_menu(ui: &mut Ui, lib: &Library, si: usize, id: u64, ask: &mut Option<Ask>) {
    if ui.button(tr("Editar")).clicked() {
        *ask = Some(Ask::Edit(id));
        ui.close_menu();
    }
    let fav = lib.song(id).is_some_and(|s| s.favorite);
    if ui.button(if fav { tr("Remover dos favoritos") } else { tr("Adicionar aos favoritos") }).clicked() {
        *ask = Some(Ask::Favorite(id));
        ui.close_menu();
    }
    for (folder, title, none) in [(false, tr("Adicionar ao alinhamento"), tr("Ainda não há alinhamentos")), (true, tr("Adicionar à pasta"), tr("Ainda não há pastas"))] {
        ui.menu_button(title, |ui| {
            let mut any = false;
            for (j, s) in lib.sets.iter().enumerate().filter(|(j, s)| s.folder == folder && *j != si) {
                any = true;
                if ui.button(&s.name).clicked() {
                    *ask = Some(Ask::AddTo(id, j));
                    ui.close_menu();
                }
            }
            if !any {
                ui.label(none);
            }
        });
    }
}

impl PalcoApp {
    /// Returns true when the set's screen gives way to another.
    pub(super) fn song_asked(&mut self, ctx: &egui::Context, ask: Ask, now: f64) -> bool {
        match ask {
            Ask::Edit(id) => {
                self.begin_edit(Some(id));
                if safe_rect(ctx).width() < WIDE {
                    self.songs_open = false;
                }
                return true;
            }
            Ask::Favorite(id) => {
                if let Some(s) = self.lib.song_mut(id) {
                    s.favorite = !s.favorite;
                    self.dirty = true;
                }
            }
            Ask::AddTo(id, to) => {
                let Some(set) = self.lib.sets.get_mut(to) else { return false };
                let name = set.name.clone();
                if set.songs.contains(&id) {
                    self.toast(crate::tf!("Já está em \"{name}\""), now);
                } else {
                    set.songs.push(id);
                    let n = set.songs.len();
                    self.dirty = true;
                    self.toast(crate::tf!("Adicionada a \"{name}\" como n.º {n}"), now);
                }
            }
        }
        false
    }

    /// The songs to pick from for the set `si`; with folders, from one at a time.
    pub(super) fn pick_songs(&mut self, ui: &mut Ui, si: usize) -> Vec<u64> {
        let set = &self.lib.sets[si];
        let of_folder = set.parent.as_ref().is_some_and(|p| self.lib.sets.iter().any(|s| s.folder && &s.name == p));
        let folders: Vec<(String, Vec<u64>)> = if set.folder || of_folder {
            Vec::new()
        } else {
            self.lib.sets.iter().filter(|s| s.folder && !s.songs.is_empty()).map(|s| (s.name.clone(), s.songs.clone())).collect()
        };
        if self.pick_folder.as_ref().is_some_and(|f| !folders.iter().any(|(n, _)| n == f)) {
            self.pick_folder = None;
        }
        if !folders.is_empty() {
            Frame::NONE.inner_margin(Margin::symmetric(10, 4)).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(tr("Pasta:")).color(LIST_SUB));
                    if ui.selectable_label(self.pick_folder.is_none(), tr("Todas as músicas")).clicked() {
                        self.pick_folder = None;
                    }
                    for (name, _) in &folders {
                        if ui.selectable_label(self.pick_folder.as_ref() == Some(name), name).clicked() {
                            self.pick_folder = Some(name.clone());
                        }
                    }
                });
            });
        }
        match self.pick_folder.as_ref().and_then(|f| folders.into_iter().find(|(n, _)| n == f)) {
            Some((_, songs)) => songs,
            None => self.lib.pick_pool(si),
        }
    }
}
