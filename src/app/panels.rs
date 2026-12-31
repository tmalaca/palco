//! The panels opened from the menubar.

use super::*;
use crate::song::ChordStyle;

const INSTRUMENTS: [(&str, i32); 5] = [("Desligado", 0), ("Bb", 2), ("Eb", -3), ("F", 7), ("G", 5)];

const AUTO_START: [(&str, f32); 12] = [
    ("Desligado", 0.0),
    ("Imediatamente", 0.3),
    ("Após 1 s", 1.0),
    ("Após 2 s", 2.0),
    ("Após 3 s", 3.0),
    ("Após 4 s", 4.0),
    ("Após 5 s", 5.0),
    ("Após 10 s", 10.0),
    ("Após 15 s", 15.0),
    ("Após 20 s", 20.0),
    ("Após 25 s", 25.0),
    ("Após 30 s", 30.0),
];

pub(super) fn primary_button(ui: &mut Ui, label: &str, fill: Color32) -> bool {
    ui.add(egui::Button::new(RichText::new(label).font(bold(16.0)).color(Color32::BLACK)).fill(fill).corner_radius(CornerRadius::same(12)).min_size(vec2(120.0, 44.0))).clicked()
}

impl PalcoApp {
    pub(super) fn panels(&mut self, ctx: &egui::Context, now: f64) {
        let Some(panel) = self.panel else { return };
        let title = match panel {
            Panel::Share => tr("Partilhar"),
            Panel::Video => tr("Projetor"),
            Panel::Playback => tr("Reprodução"),
            Panel::Pedals => tr("Pedais"),
            Panel::Utilities => tr("Utilitários"),
            Panel::Style => tr("Preferências de estilo"),
            Panel::Annotations => tr("Anotações"),
            Panel::Attachments => tr("Anexos"),
            Panel::Organizer => tr("Organizador"),
            Panel::Messages => tr("Mensagens"),
            Panel::Editor => tr("Editar música"),
            Panel::Import => tr("Adicionar músicas"),
            Panel::ConfirmDelete(_) => tr("Apagar música"),
            Panel::About => tr("Acerca"),
            Panel::Manual => tr("Manual"),
            Panel::Tuner => tr("Afinador"),
            Panel::Diagrams => tr("Diagramas de acordes"),
            Panel::Tones => tr("Gerador de notas"),
            Panel::Trash => tr("Reciclagem"),
            Panel::History => tr("Histórico de atuações"),
            Panel::Flow => tr("Ordem das secções"),
            Panel::Restore => tr("Restaurar e importar"),
            Panel::WebImport => tr("Importar da internet"),
            Panel::FilePick => tr("Escolher ficheiro"),
            Panel::Band => tr("Ligar à banda"),
            Panel::Midi => "MIDI",
            Panel::Cloud => tr("Nuvem (WebDAV)"),
            Panel::Sync => tr("Computador e tablet"),
            Panel::Replace => tr("Procurar e substituir"),
            Panel::Usage => tr("Mais tocadas"),
            Panel::Profiles => tr("Perfis"),
            Panel::PdfSet => tr("Criar alinhamento"),
            Panel::ImportSets => tr("Alinhamentos do ficheiro"),
            Panel::LyricsOnly => tr("Só a letra"),
        };
        let done = modal_frame(ctx, title, |ui| match panel {
            Panel::Share => self.share_panel(ui, now),
            Panel::Video => self.present_panel(ui),
            Panel::Attachments => self.attachments_panel(ui, now),
            Panel::FilePick => self.file_pick_panel(ui, now),
            Panel::Band => self.band_panel(ui, now),
            Panel::Midi => self.midi_panel(ui, now),
            Panel::Cloud => self.cloud_panel(ui, now),
            Panel::Sync => self.sync_panel(ui, now),
            Panel::Replace => self.replace_panel(ui, now),
            Panel::Usage => self.usage_panel(ui, now),
            Panel::Profiles => self.profiles_panel(ui, now),
            Panel::Playback => self.playback_panel(ui, now),
            Panel::Pedals => self.pedals_panel(ui, now),
            Panel::Utilities => self.utilities_panel(ui, now),
            Panel::Style => self.style_panel(ui),
            Panel::Annotations => self.annotations_panel(ui),
            Panel::Organizer => self.organizer_panel(ui, now),
            Panel::Messages => self.messages_panel(ui, now),
            Panel::Editor => self.editor_panel(ui, now),
            Panel::Import => self.import_panel(ui, now),
            Panel::LyricsOnly => self.lyrics_only_panel(ui, now),
            Panel::PdfSet => self.pdf_set_panel(ui, now),
            Panel::ImportSets => self.import_sets_panel(ui, now),
            Panel::ConfirmDelete(id) => self.confirm_delete(ui, id, now),
            Panel::Tuner => self.tuner_panel(ui),
            Panel::Diagrams => self.diagrams_panel(ui),
            Panel::Tones => self.tones_panel(ui, now),
            Panel::Trash => self.trash_panel(ui, now),
            Panel::History => self.history_panel(ui, now),
            Panel::Flow => self.flow_panel(ui, now),
            Panel::Restore => self.restore_panel(ui, now),
            Panel::Manual => self.manual_panel(ui),
            Panel::WebImport => self.web_panel(ui, now),
            Panel::About => {
                ui.label(RichText::new("Palco").size(26.0).strong());
                ui.label(RichText::new(crate::tf!("Versão {v}", v = env!("CARGO_PKG_VERSION"))).size(15.0).color(DARK_LABEL));
                ui.add_space(4.0);
                ui.label(tr("Caderno de músicas para músicos: cifras, alinhamentos, transposição, capo, metrónomo e rolagem automática."));
                ui.add_space(8.0);
                ui.label(RichText::new(tr("As músicas ficam guardadas neste aparelho.")).color(DARK_LABEL));
                if let Some(p) = &self.data_file {
                    ui.label(RichText::new(p.display().to_string()).size(12.0).color(DARK_LABEL));
                }
            }
        });
        if done {
            if panel == Panel::Editor && !self.keep_draft(now) {
                return;
            }
            if panel == Panel::ImportSets && self.panel == Some(panel) {
                self.keep_ticked_sets(now);
            }
            if self.panel == Some(panel) {
                self.panel = None;
            }
        }
    }

    fn share_panel(&mut self, ui: &mut Ui, now: f64) {
        let Some(song) = self.current_song() else {
            ui.label(RichText::new(tr("Abra uma música para a partilhar.")).color(EMPTY_TEXT));
            return;
        };
        let title = song::parse(&song.text).meta.title;
        // in the key it is on the screen
        let text = self.shared_text(&song);
        group_label(ui, &title);
        let mut copied = None;
        if menu_row(ui, tr("Copiar como ChordPro"), "").clicked() {
            ui.ctx().copy_text(song::to_chordpro(&text));
            copied = Some(tr("ChordPro copiado"));
        }
        if menu_row(ui, tr("Copiar como texto com acordes"), "").clicked() {
            ui.ctx().copy_text(text.clone());
            copied = Some(tr("Texto copiado"));
        }
        if menu_row(ui, tr("Copiar só a letra"), "").clicked() {
            ui.ctx().copy_text(song::to_plain_lyrics(&text));
            copied = Some(tr("Letra copiada"));
        }
        if menu_row(ui, tr("Enviar para o Cifra Club"), "›").on_hover_text(tr("Copia a cifra com os acordes por cima da letra e abre a página do Cifra Club onde se enviam cifras: cole-a lá.")).clicked() {
            // chord sites take charts only through their own page: to paste it there
            ui.ctx().copy_text(crate::formats::to_chords_over_lyrics(&text));
            let url = "https://www.cifraclub.com.br/enviar/";
            if !self.shot_mode && !crate::ime::open_url(url) {
                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
            }
            copied = Some(tr("Cifra copiada. No Cifra Club, entre na sua conta e cole-a no campo da cifra."));
        }
        if let Some(c) = copied {
            self.toast(c, now);
        }
        group_label(ui, tr("Exportar ficheiro"));
        for (label, ext, body) in [
            (tr("Guardar .onsong"), "onsong", text.clone()),
            (tr("Guardar .chordpro"), "chordpro", song::to_chordpro(&text)),
            (tr("Guardar .txt (só letra)"), "txt", song::to_plain_lyrics(&text)),
        ] {
            if menu_row(ui, label, "").clicked() {
                let mime = if ext == "txt" { "text/plain" } else { "application/octet-stream" };
                self.save_text_as(&format!("{}.{ext}", library::safe_file_name(&title)), &body, mime, now);
            }
        }
        self.share_extras(ui, now);
        group_label(ui, tr("Alinhamento"));
        if let Some(si) = self.active_set.filter(|i| *i < self.lib.sets.len()) {
            if menu_row(ui, tr("Copiar lista do alinhamento"), "").clicked() {
                // (with the keys the set plays them in)
                ui.ctx().copy_text(self.lib.set_overview(si));
                self.toast(tr("Lista copiada"), now);
            }
        } else {
            ui.label(RichText::new(tr("Nenhum alinhamento em uso.")).color(DARK_LABEL));
        }
    }

    fn playback_panel(&mut self, ui: &mut Ui, now: f64) {
        group_label(ui, tr("Metrónomo"));
        card(ui, |ui| {
            let (lo, hi) = (self.lib.settings.min_bpm, self.lib.settings.max_bpm);
            ui.horizontal_wrapped(|ui| {
                if ui.add(egui::Button::new(RichText::new("−").size(24.0)).min_size(vec2(52.0, 44.0))).clicked() {
                    self.metro.bpm = (self.metro.bpm - 1.0).max(lo);
                }
                ui.add_sized(vec2(100.0, 44.0), egui::Label::new(RichText::new(format!("{:.0}", self.metro.bpm)).size(34.0).strong()));
                if ui.add(egui::Button::new(RichText::new("+").size(24.0)).min_size(vec2(52.0, 44.0))).clicked() {
                    self.metro.bpm = (self.metro.bpm + 1.0).min(hi);
                }
                ui.label(RichText::new("BPM").color(DARK_LABEL));
            });
            // (a song may be slower or faster than the slider goes: only a touch changes it)
            let near = self.metro.bpm.round().clamp(lo, hi);
            let mut bpm = near;
            ui.add(egui::Slider::new(&mut bpm, lo..=hi).step_by(1.0).show_value(false));
            if bpm != near {
                self.metro.bpm = bpm;
            }
            ui.horizontal_wrapped(|ui| {
                if ui.add(egui::Button::new(tr("Marcar o ritmo")).min_size(vec2(130.0, 40.0))).clicked() {
                    self.tap_tempo(now);
                }
                let running = self.metro.running;
                if primary_button(ui, if running { tr("■ Parar") } else { tr("▶ Iniciar") }, if running { SECONDARY } else { APP_COLOR }) {
                    self.toggle_metronome(now);
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Compasso"));
                for n in [2u32, 3, 4, 6] {
                    let label = if n == 6 { "6/8".to_string() } else { format!("{n}/4") };
                    if ui.selectable_label(self.metro.beats_per_bar == n, label).clicked() {
                        self.metro.beats_per_bar = n;
                    }
                }
            });
            if toggle_row(ui, tr("Contagem de entrada (1 compasso)"), &mut self.lib.settings.count_in) {
                self.dirty = true;
            }
            ui.label(RichText::new(tr("Um compasso de click antes de a faixa ou a rolagem arrancarem.")).size(12.0).color(DARK_LABEL));
            let (beat, on) = self.metro_state(now).unwrap_or((u32::MAX, false));
            ui.horizontal_wrapped(|ui| {
                for b in 0..self.metro.beats_per_bar {
                    let (r, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                    let lit = on && b == beat;
                    let c = if lit {
                        if b == 0 {
                            APP_COLOR
                        } else {
                            GRAY
                        }
                    } else {
                        Color32::from_gray(50)
                    };
                    ui.painter().circle_filled(r.center(), 8.0, c);
                }
            });
            self.metronome_levels(ui);
            let mut snd = self.lib.settings.metronome_sound;
            segmented(ui, &crate::audio::METRO_SOUNDS.map(tr), &mut snd, ui.available_width());
            if snd != self.lib.settings.metronome_sound {
                self.lib.settings.metronome_sound = snd;
                self.dirty = true;
            }
            if self.current.is_some() && ui.button(tr("Guardar BPM e compasso na música")).clicked() {
                let bpm = self.metro.bpm.to_string();
                let own = self.current_song().and_then(|s| self.meta_of(&s).time);
                let time = metronome::time_text(self.metro.beats_per_bar, own);
                self.edit_meta("Tempo", &bpm);
                self.edit_meta("Time", &time);
                self.toast(tr("Guardado na música"), now);
            }
            ui.label(
                RichText::new(tr("O metrónomo pisca na barra de menus e na barra inferior: mais forte no 1.º tempo."))
                    .size(12.0)
                    .color(DARK_LABEL),
            );
        });

        group_label(ui, tr("Rolagem automática"));
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Duração"));
                if ui.button("−5 s").clicked() {
                    self.auto.duration = self.auto.duration.saturating_sub(5).max(5);
                }
                ui.label(RichText::new(song::format_duration(self.auto.duration)).size(22.0).strong());
                if ui.button("+5 s").clicked() {
                    self.auto.duration += 5;
                }
            });
            ui.horizontal_wrapped(|ui| {
                let running = self.auto.running;
                if primary_button(ui, if running { tr("■ Parar") } else { tr("▶ Iniciar") }, if running { SECONDARY } else { APP_COLOR }) {
                    if running {
                        self.auto.running = false;
                    } else {
                        self.start_autoscroll(now, 0.0);
                        self.panel = None;
                    }
                }
                if ui.button(tr("Voltar ao início")).clicked() {
                    self.set_scroll = Some(0.0);
                    self.page = 0;
                    self.sheet.half = false;
                    self.auto.running = false;
                }
            });
            if self.current.is_some() && ui.button(tr("Guardar duração na música")).clicked() {
                let d = song::format_duration(self.auto.duration);
                self.edit_meta("Duration", &d);
                self.toast(tr("Guardado na música"), now);
            }
            let mut v = self.lib.settings.autoscroll_auto_start;
            let label = AUTO_START.iter().find(|a| a.1 == v).map(|a| tr(a.0)).unwrap_or(tr("Desligado"));
            ui.vertical(|ui| {
                ui.label(tr("Rolar sempre ao abrir"));
                egui::ComboBox::from_id_salt("auto_start").selected_text(label).show_ui(ui, |ui| {
                    for (l, val) in AUTO_START {
                        ui.selectable_value(&mut v, val, tr(l));
                    }
                });
            });
            if v != self.lib.settings.autoscroll_auto_start {
                self.lib.settings.autoscroll_auto_start = v;
                self.dirty = true;
            }
            ui.label(
                RichText::new(crate::tf!(
                    "A página desce de forma contínua ao longo da duração da música (padrão {} quando a música não tem duração nem faixa).",
                    song::format_duration(self.lib.settings.default_duration)
                ))
                .size(12.0)
                .color(DARK_LABEL),
            );
            ui.label(
                RichText::new(tr("Nos modos Páginas e Palco, as páginas viram sozinhas nesse mesmo tempo."))
                    .size(12.0)
                    .color(DARK_LABEL),
            );
        });
        if toggle_row(ui, tr("Sem duração: usar a duração da faixa de acompanhamento"), &mut self.lib.settings.autoscroll_track) {
            self.dirty = true;
        }
        self.audio_controls(ui, now);
    }

    /// Replace, insert or (with an empty value) remove a "Name: value" line in the current song.
    pub(super) fn edit_meta(&mut self, name: &str, value: &str) {
        let Some(song) = self.current.and_then(|id| self.lib.song_mut(id)) else { return };
        let text = crate::header::set(&song.text, name, value);
        if text != song.text {
            song.text = text;
            self.dirty = true;
        }
    }

    fn pedals_panel(&mut self, ui: &mut Ui, now: f64) {
        self.pedal_drawing(ui, now);
        group_label(ui, tr("Teclas"));
        ui.label(tr("Pedais Bluetooth e teclados funcionam como teclas. As que não mudou acima fazem isto:"));
        ui.add_space(6.0);
        let paged = self.page_mode_on();
        for (k, a) in [
            (tr("Page Down · Espaço · ↓"), tr("Avançar página")),
            (tr("Page Up · ↑"), tr("Recuar página")),
            ("→", if paged { tr("Avançar página") } else { tr("Música seguinte") }),
            ("←", if paged { tr("Recuar página") } else { tr("Música anterior") }),
            ("Home / End", tr("Início / fim")),
            ("M", tr("Metrónomo")),
            ("A", tr("Rolagem automática")),
        ] {
            menu_row(ui, k, a);
        }
        if cfg!(not(any(target_os = "android", target_os = "ios"))) {
            menu_row(ui, "F11", tr("Ecrã inteiro"));
        }
        group_label(ui, tr("Deslocamento por toque"));
        let mut p = self.lib.settings.scroll_percentage;
        ui.add_enabled(!paged, egui::Slider::new(&mut p, 0.25..=1.0).text(tr("do ecrã")).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)));
        if p != self.lib.settings.scroll_percentage {
            self.lib.settings.scroll_percentage = p;
            self.dirty = true;
        }
        ui.label(
            RichText::new(if paged {
                tr("Também pode tocar no lado esquerdo ou direito da página para recuar ou avançar, e no meio para ecrã inteiro.")
            } else {
                tr("Também pode tocar no quarto de cima ou de baixo da página para recuar ou avançar, e no meio para ecrã inteiro.")
            })
                .size(12.0)
                .color(DARK_LABEL),
        );
    }

    fn utilities_panel(&mut self, ui: &mut Ui, now: f64) {
        // language first, with each name in its own language
        group_label(ui, &format!("{} · Language", tr("Idioma")).replace("Language · Language", "Language"));
        let w = ui.available_width();
        let mut lang = self.lib.settings.language.min(crate::i18n::LANGUAGES.len() - 1);
        segmented(ui, &crate::i18n::LANGUAGES, &mut lang, w);
        if lang != self.lib.settings.language {
            self.lib.settings.language = lang;
            crate::i18n::set_language(lang);
            self.dirty = true;
        }
        ui.add_space(8.0);
        if menu_row(ui, tr("Manual"), "›").clicked() {
            self.open_manual();
        }
        group_label(ui, tr("Música"));
        if menu_row(ui, tr("Nova música"), "›").clicked() {
            self.begin_edit(None);
        }
        if menu_row(ui, tr("Nova música só com a letra (sem acordes)"), "›").clicked() {
            self.panel = Some(Panel::LyricsOnly);
        }
        if menu_row(ui, tr("Editar música atual"), "›").clicked() && self.current.is_some() {
            self.begin_edit(self.current);
        }
        if menu_row(ui, tr("Importar da internet"), "›").clicked() {
            self.panel = Some(Panel::WebImport);
        }
        if menu_row(ui, tr("Importar ficheiros (PDF, SongbookPro, ChordPro, OpenSong, OnSong)"), "›").clicked() {
            self.start_pick(super::files::PickFor::NewSongs);
        }
        #[cfg(feature = "studio")]
        self.studio_row(ui);
        if menu_row(ui, tr("Ficheiros desta música (partitura, áudio)"), "›").clicked() {
            self.panel = Some(Panel::Attachments);
        }
        if menu_row(ui, tr("Importar texto"), "›").clicked() {
            self.import_text.clear();
            self.panel = Some(Panel::Import);
        }
        if menu_row(ui, tr("Duplicar música atual"), "").clicked() {
            if let Some(id) = self.current.and_then(|c| self.lib.duplicate_song(c)) {
                self.dirty = true;
                self.pause_set();
                self.open_song(id, now);
                self.toast(tr("Música duplicada"), now);
            }
        }
        if menu_row(ui, tr("Apagar música atual"), "").clicked() {
            if let Some(c) = self.current {
                self.panel = Some(Panel::ConfirmDelete(c));
            }
        }
        group_label(ui, tr("Ferramentas"));
        if toggle_row(ui, tr("Modo de pouca luz"), &mut self.lib.settings.low_light) {
            self.dirty = true;
        }
        if toggle_row(ui, tr("Barra de baixo (secções e posição)"), &mut self.lib.settings.show_live_bar) {
            self.dirty = true;
        }
        // Android's own keyboard has the accents, and the bar never shows there.
        if !crate::ime::available() && toggle_row(ui, tr("Barra de acentos ao escrever (ç, ã, é…)"), &mut self.lib.settings.accent_bar) {
            self.dirty = true;
        }
        if toggle_row(ui, tr("Mostrar a música seguinte na barra de baixo"), &mut self.lib.settings.show_next_song) {
            self.dirty = true;
        }
        if safe_rect(ui.ctx()).width() < bars::NEXT_SONG_W {
            ui.label(RichText::new(tr("Precisa de um ecrã mais largo do que este. No modo Palco, a seguinte aparece sempre em baixo.")).size(12.0).color(DARK_LABEL));
        }
        if toggle_row(ui, tr("Reabrir o alinhamento ao iniciar"), &mut self.lib.settings.resume_set) {
            self.dirty = true;
        }
        if toggle_row(ui, tr("Diagramas de acordes para canhotos"), &mut self.lib.settings.left_handed) {
            self.dirty = true;
        }
        let mut t = self.lib.settings.metronome_timeout;
        let opts = [(tr("Nunca"), 0u32), ("1 min", 60), ("2 min", 120), ("5 min", 300), ("10 min", 600)];
        ui.vertical(|ui| {
            ui.label(tr("O metrónomo pára sozinho"));
            let cur = opts.iter().find(|o| o.1 == t).map(|o| o.0).unwrap_or(tr("Nunca"));
            egui::ComboBox::from_id_salt("metro_timeout").selected_text(cur).show_ui(ui, |ui| {
                for (l, v) in opts {
                    ui.selectable_value(&mut t, v, l);
                }
            });
        });
        if t != self.lib.settings.metronome_timeout {
            self.lib.settings.metronome_timeout = t;
            self.dirty = true;
        }
        for (label, p) in [
            (tr("Computador e tablet (sincronizar e controlar)"), Panel::Sync),
            (tr("Ligar à banda (líder e seguidores)"), Panel::Band),
            ("MIDI", Panel::Midi),
            (tr("Nuvem (WebDAV / Nextcloud)"), Panel::Cloud),
            (tr("Procurar e substituir em todas as músicas"), Panel::Replace),
            (tr("Mais tocadas / relatório CCLI"), Panel::Usage),
            (tr("Perfis de definições (voz, guitarra…)"), Panel::Profiles),
        ] {
            if menu_row(ui, label, "›").clicked() {
                self.panel = Some(p);
            }
        }
        if menu_row(ui, tr("Desenhar na música"), "›").clicked() && self.current.is_some() {
            self.start_drawing(now);
        }
        for (label, p) in [
            (tr("Preferências de estilo"), Panel::Style),
            (tr("Organizador"), Panel::Organizer),
            (tr("Partilhar"), Panel::Share),
            (tr("Reprodução"), Panel::Playback),
            (tr("Afinador"), Panel::Tuner),
            (tr("Gerador de notas"), Panel::Tones),
            (tr("Diagramas de acordes"), Panel::Diagrams),
            (tr("Ordem das secções (Flow)"), Panel::Flow),
            (tr("Pedais"), Panel::Pedals), (tr("Anotações"), Panel::Annotations), (tr("Anexos"), Panel::Attachments), (tr("Projetor (letra num ecrã ou TV)"), Panel::Video)] {
            if menu_row(ui, label, "›").clicked() {
                self.panel = Some(p);
            }
        }
        group_label(ui, tr("Biblioteca"));
        if toggle_row(ui, tr("Ignorar \"The\" ao ordenar"), &mut self.lib.settings.strip_the) {
            self.dirty = true;
        }
        if toggle_row(ui, tr("Numerar músicas nos alinhamentos"), &mut self.lib.settings.set_show_numbers) {
            self.dirty = true;
        }
        if toggle_row(ui, tr("Cópia de segurança automática semanal"), &mut self.lib.settings.auto_backup) {
            self.dirty = true;
        }
        self.auto_copy_rows(ui);
        self.backup_row(ui, now);
        if menu_row(ui, tr("Fazer cópia de segurança"), "").clicked() {
            let msg = match &self.export_dir {
                Some(dir) => {
                    let path = dir.join(BACKUP_FILE);
                    match self.keep_copy(BACKUP_FILE) {
                        Ok(_) => crate::tf!("Cópia guardada em {}", path.display()),
                        Err(e) => crate::tf!("Erro: {e}"),
                    }
                }
                None => tr("Sem pasta para guardar").into(),
            };
            self.toast(msg, now);
        }
        if menu_row(ui, tr("Restaurar cópia / importar ficheiros"), "›").clicked() {
            self.panel = Some(Panel::Restore);
        }
        if menu_row(ui, tr("Histórico de atuações"), "›").clicked() {
            self.panel = Some(Panel::History);
        }
        let bin = format!("{}", self.lib.trash.len());
        if menu_row(ui, tr("Reciclagem"), if self.lib.trash.is_empty() { "›" } else { &bin }).clicked() {
            self.panel = Some(Panel::Trash);
        }
        if menu_row(ui, tr("Acerca"), "›").clicked() {
            self.panel = Some(Panel::About);
        }
        ui.label(RichText::new(crate::tf!("{} músicas · {} alinhamentos", self.lib.songs.len(), self.lib.sets.len())).size(12.0).color(DARK_LABEL));
    }

    fn style_panel(&mut self, ui: &mut Ui) {
        let w = ui.available_width();
        segmented(ui, &[tr("Tom"), tr("Acordes"), tr("Texto"), tr("Ecrã")], &mut self.style_tab, w);
        ui.add_space(8.0);
        let before = serde_json::to_string(&self.lib.settings).unwrap_or_default();
        match self.style_tab {
            0 => self.key_tab(ui),
            1 => {
                let st = &mut self.lib.settings;
                group_label(ui, tr("Mostrar"));
                segmented(ui, &[tr("Letra e acordes"), tr("Só a letra"), tr("Só os acordes")], &mut st.show_mode, w);
                toggle_row(ui, tr("Cor de fundo no refrão, ponte e pré-refrão"), &mut st.section_colors);
                toggle_row(ui, tr("Mostrar tablaturas"), &mut st.show_tabs);
                group_label(ui, tr("Posição dos acordes"));
                let mut p = if st.chord_position == ChordPosition::Above { 0 } else { 1 };
                segmented(ui, &[tr("Por cima"), tr("Na linha")], &mut p, w);
                st.chord_position = if p == 0 { ChordPosition::Above } else { ChordPosition::Inline };
                group_label(ui, tr("Estilo dos acordes"));
                let mut c = match st.chord_style {
                    ChordStyle::Alpha => 0,
                    ChordStyle::Numeric => 1,
                    ChordStyle::Roman => 2,
                    ChordStyle::Solfege => 3,
                };
                segmented(ui, &[tr("Letras"), tr("Números"), tr("Romanos"), tr("Dó Ré Mi")], &mut c, w);
                st.chord_style = [ChordStyle::Alpha, ChordStyle::Numeric, ChordStyle::Roman, ChordStyle::Solfege][c];
                accidentals::sharps_flats(ui, &mut st.enharmonic, w);
                group_label(ui, tr("Decoração"));
                segmented(ui, &[tr("Nenhuma"), "[ ]", "( )", "< >", "{ }"], &mut st.decoration, w);
                group_label(ui, tr("Acordes menores em minúsculas"));
                let mut lm = st.lowercase_minor as usize;
                segmented(ui, &[tr("Não"), tr("Só a nota"), tr("Acorde todo")], &mut lm, w);
                st.lowercase_minor = lm as u8;
                group_label(ui, tr("Cor dos acordes"));
                ui.horizontal_wrapped(|ui| {
                    for (i, (name, col)) in CHORD_COLORS.iter().enumerate() {
                        let (r, resp) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::click());
                        ui.painter().circle_filled(r.center(), 16.0, if i > 0 && st.low_light { viewer::on_dark(*col) } else { *col });
                        if st.chord_color == i {
                            ui.painter().circle_stroke(r.center(), 20.0, Stroke::new(2.5_f32, Color32::WHITE));
                        }
                        if resp.on_hover_text(tr(name)).clicked() {
                            st.chord_color = i;
                        }
                    }
                });
            }
            2 => {
                let own_size = self.current_song().and_then(|s| s.zoom).map(|z| (z * 100.0).round());
                let st = &mut self.lib.settings;
                group_label(ui, tr("Tamanho do texto"));
                ui.horizontal_wrapped(|ui| {
                    if ui.add(egui::Button::new(RichText::new("A−").size(15.0)).min_size(vec2(48.0, 40.0))).clicked() {
                        st.font_scale = (st.font_scale - 0.1).max(0.6);
                    }
                    ui.add(egui::Slider::new(&mut st.font_scale, 0.6..=2.0).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)));
                    if ui.add(egui::Button::new(RichText::new("A+").size(19.0)).min_size(vec2(48.0, 40.0))).clicked() {
                        st.font_scale = (st.font_scale + 0.1).min(2.0);
                    }
                });
                if let Some(own) = own_size {
                    ui.label(RichText::new(crate::tf!("Esta música tem o seu próprio tamanho ({own}%): mude-o na lupa da barra de cima.")).size(12.5).color(DARK_LABEL));
                }
                group_label(ui, tr("Tipo de letra"));
                let mut f = if st.monospace { 2 } else if st.classic_font { 1 } else { 0 };
                segmented(ui, &[tr("Moderna"), tr("Clássica"), tr("Monoespaçada")], &mut f, w);
                st.monospace = f == 2;
                if f != 2 {
                    st.classic_font = f == 1;
                }
                group_label(ui, tr("Espaçamento entre linhas"));
                ui.add(egui::Slider::new(&mut st.line_spacing, 0.8..=1.8).custom_formatter(|v, _| format!("{v:.1}×")));
                group_label(ui, tr("Modo palco"));
                toggle_row(ui, tr("Uma secção de cada vez, em grande"), &mut st.stage_mode);
                if st.stage_mode {
                    ui.label(RichText::new(tr("A secção enche o ecrã dentro de uma caixa e a seguinte aparece em baixo; toque nos lados, deslize ou use o pedal para mudar. Com o projetor ligado, ele acompanha a secção.")).size(12.5).color(DARK_LABEL));
                }
                group_label(ui, tr("Páginas"));
                if toggle_row(ui, tr("Dividir a música em páginas pelas secções"), &mut st.page_mode) {
                    st.stage_mode = false; // or it would change nothing on the screen
                }
                if st.page_mode {
                    ui.label(RichText::new(tr("Cada secção (intro, verso, refrão…) fica inteira numa página; deslize ou toque nos lados para mudar de página.")).size(12.5).color(DARK_LABEL));
                    group_label(ui, tr("Colunas por página"));
                    segmented(ui, &[tr("Auto"), "1", "2", "3"], &mut st.page_columns, w);
                    toggle_row(ui, tr("Ajustar a música a uma só página"), &mut st.fit_page);
                }
                toggle_row(ui, tr("Setas suaves para virar a página"), &mut st.page_arrows);
                group_label(ui, tr("Partituras (PDF e imagens)"));
                toggle_row(ui, tr("Duas páginas lado a lado no ecrã deitado"), &mut st.sheet_two_pages);
                toggle_row(ui, tr("Virar meia página de cada vez"), &mut st.half_page);
                toggle_row(ui, tr("Cortar as margens brancas"), &mut st.sheet_crop);
                toggle_row(ui, tr("Inverter as cores com pouca luz"), &mut st.sheet_invert);
            }
            _ => {
                let st = &mut self.lib.settings;
                toggle_row(ui, tr("Modo de pouca luz (página escura)"), &mut st.low_light);
                toggle_row(ui, tr("Reduzir o movimento"), &mut st.reduce_motion);
                toggle_row(ui, tr("Mostrar tom, tempo e compasso"), &mut st.show_metadata);
                toggle_row(ui, tr("Mostrar notas autocolantes"), &mut st.show_notes);
                toggle_row(ui, tr("Relógio e bateria na barra de cima"), &mut st.show_clock);
                group_label(ui, tr("Ordenar biblioteca por"));
                let mut s = match st.sort_by {
                    SortBy::Title => 0,
                    SortBy::Artist => 1,
                    SortBy::Key => 2,
                };
                segmented(ui, &[tr("Título"), tr("Artista"), tr("Tom")], &mut s, w);
                st.sort_by = [SortBy::Title, SortBy::Artist, SortBy::Key][s];
            }
        }
        if serde_json::to_string(&self.lib.settings).unwrap_or_default() != before {
            self.dirty = true;
        }
    }

    /// The key now (big), − / + a half step, and the twelve keys to pick
    /// from (the song's own key first); used in Style › Key and when the key
    /// in the song's header is touched.
    pub(super) fn key_choice(&mut self, ui: &mut Ui) {
        let Some(song) = self.current_song() else { return };
        let meta = song::parse(&song.text).meta;
        let pref = self.lib.settings.enharmonic;
        let semis = self.song_transpose(&song);
        let orig = meta.tone().unwrap_or("?").to_string();
        let now_key = meta.tone().map(|k| song::transpose_key(k, semis, pref)).unwrap_or_else(|| "?".into());
        ui.horizontal(|ui| {
            if ui.add(egui::Button::new(RichText::new("−").size(20.0)).min_size(vec2(56.0, 46.0))).clicked() {
                self.change_transpose(-1);
            }
            ui.vertical(|ui| {
                ui.label(RichText::new(now_key).size(30.0).strong().color(APP_COLOR));
                ui.label(RichText::new(crate::tf!("original {orig} · {:+} meios-tons", semis)).size(12.0).color(DARK_LABEL));
            });
            if ui.add(egui::Button::new(RichText::new("+").size(20.0)).min_size(vec2(56.0, 46.0))).clicked() {
                self.change_transpose(1);
            }
        });
        if meta.guess.is_some() {
            ui.label(RichText::new(tr("A música não diz o tom: este foi deduzido dos acordes.")).size(12.0).color(DARK_LABEL));
        }
        if let Some((root, minor)) = meta.tone().and_then(song::key_root) {
            ui.horizontal_wrapped(|ui| {
                for i in 0..12 {
                    let target = (root + i).rem_euclid(12);
                    let name = accidentals::key_name(self.lib.settings.enharmonic, target, minor);
                    let sel = semis.rem_euclid(12) == i;
                    let b = egui::Button::new(RichText::new(name).color(if sel { Color32::BLACK } else { Color32::WHITE }))
                        .fill(if sel { APP_COLOR } else { SEGMENTED_TRACK })
                        .min_size(vec2(40.0, 34.0));
                    if ui.add(b).clicked() {
                        let t = if i > 6 { i - 12 } else { i };
                        self.choose_transpose(t);
                    }
                }
            });
        }
    }

    fn key_tab(&mut self, ui: &mut Ui) {
        let w = ui.available_width();
        let Some(song) = self.current_song() else {
            ui.label(RichText::new(tr("Abra uma música para mudar o tom.")).color(EMPTY_TEXT));
            return;
        };
        let meta = song::parse(&song.text).meta;
        let pref = self.lib.settings.enharmonic;
        group_label(ui, tr("Transpor"));
        // SongbookPro: a song can have its own key inside a set
        let in_set = self.active_set.filter(|si| self.lib.sets.get(*si).map(|s| s.songs.contains(&song.id)).unwrap_or(false));
        if let Some(si) = in_set {
            let mut own = self.set_key_override().is_some();
            let name = self.lib.sets[si].name.clone();
            if ui.checkbox(&mut own, crate::tf!("Tom só neste alinhamento ({name})")).changed() {
                if own {
                    self.lib.sets[si].keys.insert(song.id, song.transpose);
                } else {
                    self.lib.sets[si].keys.remove(&song.id);
                }
                self.dirty = true;
            }
        }
        card(ui, |ui| {
            self.key_choice(ui);
            ui.horizontal(|ui| {
                if ui.button(tr("Repor")).clicked() {
                    self.set_current_transpose(0);
                }
                if ui.button(tr("Gravar na música")).on_hover_text(tr("Reescreve os acordes e o tom no texto")).clicked() {
                    // the key in use: the set's own, when it has one
                    let t = in_set.and_then(|si| self.lib.sets[si].keys.get(&song.id).copied()).unwrap_or(song.transpose);
                    self.lib.write_transpose(song.id, t, pref);
                    self.dirty = true;
                }
            });
        });
        toggle_row(ui, tr("Transposição ativa"), &mut self.lib.settings.perform_transposition);
        group_label(ui, tr("Capo"));
        card(ui, |ui| {
            let capo = meta.capo.unwrap_or(0);
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new(RichText::new("−").size(20.0)).min_size(vec2(48.0, 40.0))).clicked() && capo > 0 {
                    let v = if capo - 1 == 0 { String::new() } else { (capo - 1).to_string() };
                    self.edit_meta("Capo", &v);
                }
                ui.label(RichText::new(if capo == 0 { tr("Sem capo").to_string() } else { crate::tf!("Capo {capo}") }).size(20.0));
                if ui.add(egui::Button::new(RichText::new("+").size(20.0)).min_size(vec2(48.0, 40.0))).clicked() && capo < 11 {
                    self.edit_meta("Capo", &(capo + 1).to_string());
                    self.lib.settings.capo_enabled = true;
                }
            });
            toggle_row(ui, tr("Mostrar acordes para o capo"), &mut self.lib.settings.capo_enabled);
            ui.label(RichText::new(tr("O capo modula")).color(DARK_LABEL));
            let mut d = if self.lib.settings.capo_modulates_down { 1 } else { 0 };
            segmented(ui, &[tr("Para cima"), tr("Para baixo")], &mut d, w - 30.0);
            self.lib.settings.capo_modulates_down = d == 1;
        });
        group_label(ui, tr("Instrumento transpositor"));
        let mut idx = INSTRUMENTS.iter().position(|i| i.1 == self.lib.settings.instrument).unwrap_or(0);
        let names: Vec<&str> = INSTRUMENTS.iter().map(|i| tr(i.0)).collect();
        segmented(ui, &names, &mut idx, w);
        self.lib.settings.instrument = INSTRUMENTS[idx].1;
        accidentals::sharps_flats(ui, &mut self.lib.settings.enharmonic, w);
    }

    fn change_transpose(&mut self, d: i32) {
        let Some(song) = self.current_song() else { return };
        self.choose_transpose(self.song_transpose(&song) + d);
    }

    /// A key chosen by hand is shown, so it turns transposition on.
    fn choose_transpose(&mut self, t: i32) {
        self.lib.settings.perform_transposition = true;
        self.set_current_transpose(t);
    }

}
include!("panels_part2.rs");
