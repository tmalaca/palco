//! Library tools from OpenSong: find and replace in every song ("Find and
//! replace") and the usage report ("CCLI log", "Popularity").

use super::panels::primary_button;
use super::*;

#[derive(Default)]
pub(crate) struct ToolsState {
    pub find: String,
    pub with: String,
    pub case: bool,
    /// 0 every song, 1 only the open song
    pub scope: usize,
    /// texts before the last replace, to undo it
    pub undo: Option<Vec<(String, String, String)>>,
    /// report period: 0 last month, 1 three months, 2 a year, 3 everything
    pub period: usize,
    pub profile_name: String,
}

const PERIODS: [(&str, u64); 4] = [("1 mês", 31), ("3 meses", 92), ("1 ano", 366), ("Tudo", 0)];

impl PalcoApp {
    /// Send a song to the recycle bin. The set in use goes on from the same place.
    pub(super) fn remove_song(&mut self, id: u64, now: f64) {
        let before: Vec<Vec<u64>> = self.lib.sets.iter().map(|s| s.songs.clone()).collect();
        self.lib.delete_song(id);
        for (si, old) in before.iter().enumerate() {
            self.follow_set_pos(si, old);
        }
        if self.active_set.is_some_and(|i| self.lib.sets.get(i).is_none_or(|s| s.songs.is_empty())) {
            self.active_set = None;
        }
        if self.current == Some(id) {
            self.current = None;
            let next = self.active_set.and_then(|i| {
                let songs = &self.lib.sets[i].songs;
                self.set_pos = self.set_pos.min(songs.len().saturating_sub(1)); // the last one deleted: the one before
                songs.get(self.set_pos).copied()
            });
            if let Some(next) = next.or_else(|| self.sorted_ids().first().map(|a| a.0)) {
                let mode = self.desk.mode;
                self.open_song(next, now);
                self.desk.mode = mode;
            }
        }
    }

    pub(super) fn replace_panel(&mut self, ui: &mut Ui, now: f64) {
        let w = ui.available_width();
        ui.label(RichText::new(tr("Troca uma palavra ou frase em todas as músicas de uma vez (por exemplo um erro repetido, ou um nome).")).color(DARK_LABEL));
        ui.add(egui::TextEdit::singleline(&mut self.tools.find).margin(FIELD_MARGIN).hint_text(tr("Procurar")).desired_width(f32::INFINITY));
        ui.add(egui::TextEdit::singleline(&mut self.tools.with).margin(FIELD_MARGIN).hint_text(tr("Substituir por")).desired_width(f32::INFINITY));
        ui.checkbox(&mut self.tools.case, tr("Maiúsculas e minúsculas têm de ser iguais"));
        segmented(ui, &[tr("Todas as músicas"), tr("Só a música aberta")], &mut self.tools.scope, w);
        let only = if self.tools.scope == 1 { self.current } else { None };
        let find = self.tools.find.clone();
        let mut hits: Vec<(u64, String, usize)> = Vec::new();
        if !find.is_empty() {
            for s in &self.lib.songs {
                if only.is_some_and(|o| o != s.id) {
                    continue;
                }
                let (_, n) = crate::formats::replace_text(&s.text, &find, "", self.tools.case);
                if n > 0 {
                    hits.push((s.id, library::song_title(s), n));
                }
            }
        }
        let total: usize = hits.iter().map(|h| h.2).sum();
        if !find.is_empty() {
            group_label(ui, &crate::tf!("{total} vez(es) em {} música(s)", hits.len()));
            for (_, t, n) in hits.iter().take(30) {
                ui.label(format!("{t}  ({n})"));
            }
            if hits.len() > 30 {
                ui.label(RichText::new(crate::tf!("… e mais {}", hits.len() - 30)).color(DARK_LABEL));
            }
        }
        if total > 0 && primary_button(ui, &crate::tf!("Substituir {total} vez(es)"), APP_COLOR) {
            let mut undo = Vec::new();
            for (id, _, _) in &hits {
                if let Some(s) = self.lib.song_mut(*id) {
                    let (t, _) = crate::formats::replace_text(&s.text, &find, &self.tools.with, self.tools.case);
                    undo.push((s.uid.clone(), std::mem::replace(&mut s.text, t.clone()), t));
                }
            }
            self.tools.undo = Some(undo);
            self.dirty = true;
            self.toast(crate::tf!("{total} substituição(ões) feitas"), now);
        }
        if let Some(u) = &self.tools.undo {
            if ui.button(crate::tf!("Desfazer a última substituição ({} música(s))", u.len())).clicked() {
                self.lib.undo_replace(self.tools.undo.take().unwrap_or_default());
                self.dirty = true;
            }
        }
    }

    pub(super) fn profiles_panel(&mut self, ui: &mut Ui, now: f64) {
        ui.label(
            RichText::new(tr("Guarde as definições (tamanho da letra, acordes, cores, metrónomo…) com um nome, para trocar depressa, por exemplo quando o tablet passa do cantor para o guitarrista."))
                .color(DARK_LABEL),
        );
        ui.horizontal_wrapped(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.tools.profile_name).margin(FIELD_MARGIN).hint_text(tr("Nome (ex.: Voz, Guitarra)")).desired_width(220.0));
            if ui.button(tr("Guardar as definições atuais")).clicked() && !self.tools.profile_name.trim().is_empty() {
                let n = self.tools.profile_name.trim().to_string();
                self.lib.save_profile(&n);
                self.tools.profile_name.clear();
                self.dirty = true;
                self.toast(crate::tf!("Perfil \"{n}\" guardado"), now);
            }
        });
        if self.lib.profiles.is_empty() {
            ui.label(RichText::new(tr("Ainda não há perfis.")).color(EMPTY_TEXT));
        }
        let (mut use_i, mut del) = (None, None);
        for (i, (name, _)) in self.lib.profiles.iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(name).size(18.0));
                if ui.button(tr("Usar")).clicked() {
                    use_i = Some(i);
                }
                if ui.small_button(tr("Apagar")).clicked() {
                    del = Some(i);
                }
            });
        }
        if let Some(i) = use_i {
            let n = self.lib.profiles[i].0.clone();
            self.lib.use_profile(i);
            self.dirty = true;
            self.toast(crate::tf!("A usar o perfil \"{n}\""), now);
        }
        if let Some(i) = del {
            self.lib.profiles.remove(i);
            self.dirty = true;
        }
        ui.label(RichText::new(tr("A conta da nuvem, o nome na banda e os pedais MIDI não mudam com o perfil.")).size(12.0).color(DARK_LABEL));
    }

    pub(super) fn report_text(&self, rows: &[(u64, String, String, usize, u64)], csv: bool) -> String {
        let mut out = String::new();
        if csv {
            // the mark at the start makes Excel read the accents right
            out.push('\u{feff}');
            out += tr("Título;CCLI;Vezes (dias);Última vez\n");
        }
        for (_, t, c, n, last) in rows {
            if csv {
                // in quotes when it has what separates the columns
                let cell = |s: &str| if s.contains([';', '"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() };
                out += &format!("{};{};{};{}\n", cell(t), cell(c), n, library::format_date(*last));
            } else {
                out += t;
                if !c.is_empty() {
                    out += &format!(" (CCLI {c})");
                }
                out += &crate::tf!(" — {n}× (última {})\n", library::format_date(*last));
            }
        }
        out
    }

    pub(super) fn usage_panel(&mut self, ui: &mut Ui, now: f64) {
        let w = ui.available_width();
        ui.label(
            RichText::new(tr("Que músicas foram tocadas e quantas vezes (cada música conta uma vez por dia). Útil para o relatório da licença CCLI das igrejas e para ver as mais tocadas."))
                .color(DARK_LABEL),
        );
        let names: Vec<&str> = PERIODS.iter().map(|p| tr(p.0)).collect();
        segmented(ui, &names, &mut self.tools.period, w);
        let days = PERIODS[self.tools.period.min(3)].1;
        let since = if days == 0 { 0 } else { library::unix_now().saturating_sub(days * 86_400) };
        let rows = self.lib.usage_report(since);
        let (mut copy, mut save) = (false, false);
        ui.horizontal(|ui| {
            copy = ui.button(tr("Copiar")).clicked();
            save = ui.button(tr("Guardar (.csv)")).clicked();
        });
        if rows.is_empty() {
            ui.label(RichText::new(tr("Nenhuma música tocada neste período.")).color(EMPTY_TEXT));
        }
        let mut open = None;
        for (id, t, c, n, last) in &rows {
            let right = format!("{n}×  ·  {}", library::format_date(*last));
            let label = if c.is_empty() { t.clone() } else { format!("{t}  (CCLI {c})") };
            if menu_row(ui, &label, &right).clicked() {
                open = Some(*id);
            }
        }
        if copy {
            ui.ctx().copy_text(self.report_text(&rows, false));
            self.toast(tr("Relatório copiado"), now);
        }
        if save {
            let text = self.report_text(&rows, true);
            let name = crate::tf!("Utilização {}.csv", tr(PERIODS[self.tools.period.min(3)].0));
            self.save_text_as(&name, &text, "text/csv", now);
        }
        if let Some(id) = open {
            if self.lib.song(id).is_some() {
                self.panel = None;
                self.pause_set();
                self.open_song(id, now);
            } else {
                self.toast(tr("Esta música já não está na biblioteca"), now);
            }
        }
    }
}
