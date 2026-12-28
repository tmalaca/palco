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
    /// After a set changed, keep the place in it: the same song, the second time if it was
    /// that one. When it is gone, the place of the one after it: past the end, if it was the last.
    pub(super) fn follow_set_pos(&mut self, si: usize, old: &[u64]) {
        let Some(new) = self.lib.sets.get(si).map(|s| &s.songs) else { return };
        let new = new.clone();
        self.move_set_pos(si, |pos| {
            let before = old.get(..pos).unwrap_or(old);
            let nth = old.get(pos).map_or(0, |id| before.iter().filter(|x| *x == id).count());
            let at = |id: &u64| (0..new.len()).filter(|i| new[*i] == *id).take(nth + 1).last();
            old.get(pos).and_then(at).unwrap_or_else(|| before.iter().filter(|id| new.contains(id)).count())
        });
    }

    /// One place of the set was taken out (`to` is `None`) or went to another place.
    pub(super) fn follow_set_move(&mut self, si: usize, from: usize, to: Option<usize>) {
        self.move_set_pos(si, |pos| match to {
            Some(to) if pos == from => to,
            // where the open one was is now the one after it
            None if pos == from => pos,
            _ => {
                let pos = pos - (pos > from) as usize;
                pos + to.is_some_and(|to| pos >= to) as usize
            }
        });
    }

    fn move_set_pos(&mut self, si: usize, place: impl Fn(usize) -> usize) {
        if self.active_set == Some(si) {
            self.set_pos = place(self.set_pos);
        }
        if let Some((_, pos)) = self.paused_set.as_mut().filter(|p| p.0 == si) {
            *pos = place(*pos);
        }
    }

    /// The place of the song after (or before, `dir` < 0) the open one in the set playing;
    /// `None` after the last (or before the first). Also what the screen says comes next.
    pub(super) fn place_in_set(&self, dir: i32) -> Option<usize> {
        let songs = &self.lib.sets.get(self.active_set?)?.songs;
        let place = if dir < 0 {
            self.set_pos.min(songs.len()).checked_sub(1)?
        } else {
            // the open song was taken out of the set: the next one is already in its place
            self.set_pos + songs.get(self.set_pos).is_some_and(|id| Some(*id) == self.current) as usize
        };
        (place < songs.len()).then_some(place)
    }

    /// The next song of the set playing, if there is one.
    pub(super) fn next_in_set(&self) -> Option<&Song> {
        let place = self.place_in_set(1)?;
        self.lib.song(self.lib.sets[self.active_set?].songs[place])
    }

    /// The name of a set or folder. Its sets find a folder by its name, so while the name
    /// typed is another one's (or empty) the old one stays; left like that, it gets a number.
    pub(super) fn set_name(&mut self, ui: &mut Ui, si: usize) {
        let id = Id::new(("set-name", &self.lib.sets[si].uid));
        let typed = ui.data(|d| d.get_temp::<String>(id));
        let mut name = typed.clone().unwrap_or_else(|| self.lib.sets[si].name.clone());
        let field = egui::TextEdit::singleline(&mut name).id(id.with("field")).margin(FIELD_MARGIN).font(FontId::proportional(18.0)).desired_width(f32::INFINITY);
        let field = ui.add(field);
        if field.changed() {
            ui.data_mut(|d| d.insert_temp(id, name.clone()));
        } else if typed.is_none() || field.has_focus() {
            return;
        } else {
            ui.data_mut(|d| d.remove::<String>(id));
        }
        let free = self.lib.free_set_name(name.trim(), Some(si));
        if !name.trim().is_empty() && free != self.lib.sets[si].name && (free == name.trim() || !field.has_focus()) {
            self.lib.rename_set(si, free);
            self.dirty = true;
        }
    }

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
                // a set can have a song twice, a folder cannot
                if set.folder && set.songs.contains(&id) {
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
