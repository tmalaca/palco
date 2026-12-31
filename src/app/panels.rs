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
    ui.add(egui::Button::new(RichText::new(label).color(Color32::BLACK).size(17.0)).fill(fill).min_size(vec2(120.0, 40.0))).clicked()
}

impl PalcoApp {
    pub(super) fn begin_edit(&mut self, id: Option<u64>) {
        self.editor_song = id;
        self.editor_text = id
            .and_then(|i| self.lib.song(i))
            .map(|s| s.text.clone())
            .unwrap_or_else(|| tr(library::NEW_SONG_TEMPLATE).to_string());
        self.editor_drag = false;
        self.editor_hist.clear();
        self.panel = Some(Panel::Editor);
    }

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
            Panel::Manual => self.manual_title(),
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
            Panel::WebImport => self.web_panel(ui, now),
            Panel::Manual => self.manual_panel(ui),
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
            if panel == Panel::Editor {
                self.save_editor(now);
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
        group_label(ui, &title);
        let mut copied = None;
        if menu_row(ui, tr("Copiar como ChordPro"), "").clicked() {
            ui.ctx().copy_text(song::to_chordpro(&song.text));
            copied = Some(tr("ChordPro copiado"));
        }
        if menu_row(ui, tr("Copiar como texto com acordes"), "").clicked() {
            ui.ctx().copy_text(song.text.clone());
            copied = Some(tr("Texto copiado"));
        }
        if menu_row(ui, tr("Copiar só a letra"), "").clicked() {
            ui.ctx().copy_text(song::to_plain_lyrics(&song.text));
            copied = Some(tr("Letra copiada"));
        }
        // chord sites take charts only through their own page: copy it in
        // their layout and open that page, to paste it there
        let mut cifra_club = false;
        if menu_row(ui, tr("Enviar para o Cifra Club"), "›").on_hover_text(tr("Copia a cifra com os acordes por cima da letra e abre a página do Cifra Club onde se enviam cifras: cole-a lá.")).clicked() {
            ui.ctx().copy_text(song::to_chords_over_lyrics(&song.text));
            cifra_club = true;
        }
        if let Some(c) = copied {
            self.toast(c, now);
        }
        if cifra_club {
            let url = "https://www.cifraclub.com.br/enviar/";
            if !crate::ime::open_url(url) && !self.shot_mode {
                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
            }
            self.toast(tr("Cifra copiada. No Cifra Club, entre na sua conta e cole-a no campo da cifra."), now);
        }
        group_label(ui, tr("Exportar ficheiro"));
        for (label, ext, body) in [
            (tr("Guardar .onsong"), "onsong", song.text.clone()),
            (tr("Guardar .chordpro"), "chordpro", song::to_chordpro(&song.text)),
            (tr("Guardar .txt (só letra)"), "txt", song::to_plain_lyrics(&song.text)),
        ] {
            if menu_row(ui, label, "").clicked() {
                let mime = if ext == "txt" { "text/plain" } else { "application/octet-stream" };
                self.save_text_as(&format!("{}.{ext}", library::safe_file_name(&title)), &body, mime, now);
            }
        }
        self.share_extras(ui, now);
        group_label(ui, tr("Alinhamento"));
        if let Some(set) = self.active_set.and_then(|i| self.lib.sets.get(i)) {
            if menu_row(ui, tr("Copiar lista do alinhamento"), "").clicked() {
                let mut t = format!("{}\n\n", set.name);
                for (i, id) in set.songs.iter().enumerate() {
                    if let Some(s) = self.lib.song(*id) {
                        let m = song::parse(&s.text).meta;
                        t += &format!("{}. {} ({})\n", i + 1, m.title, m.tone().unwrap_or_default());
                    }
                }
                ui.ctx().copy_text(t);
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
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new(RichText::new("−").size(24.0)).min_size(vec2(52.0, 44.0))).clicked() {
                    self.metro.bpm = (self.metro.bpm - 1.0).max(lo);
                }
                ui.add_sized(vec2(100.0, 44.0), egui::Label::new(RichText::new(format!("{:.0}", self.metro.bpm)).size(34.0).strong()));
                if ui.add(egui::Button::new(RichText::new("+").size(24.0)).min_size(vec2(52.0, 44.0))).clicked() {
                    self.metro.bpm = (self.metro.bpm + 1.0).min(hi);
                }
                ui.label(RichText::new("BPM").color(DARK_LABEL));
            });
            ui.add(egui::Slider::new(&mut self.metro.bpm, lo..=hi).step_by(1.0).show_value(false));
            ui.horizontal(|ui| {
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
                for n in [2u32, 3, 4, 5, 6, 7, 9, 12] {
                    if ui.selectable_label(self.metro.beats_per_bar == n, bar_label(n)).clicked() {
                        self.metro.beats_per_bar = n;
                    }
                }
            });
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
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.sound_on, tr("Som"));
                ui.add(egui::Slider::new(&mut self.metro_gain, 0.0..=crate::audio::MIX_MAX_GAIN).text(tr("Volume")).show_value(false));
            });
            ui.add(egui::Slider::new(&mut self.metro_pan, -1.0..=1.0).text(tr("Esquerda / direita")).show_value(false));
            let mut snd = self.lib.settings.metronome_sound;
            segmented(ui, &crate::audio::METRO_SOUNDS.map(tr), &mut snd, ui.available_width());
            if snd != self.lib.settings.metronome_sound {
                self.lib.settings.metronome_sound = snd;
                self.dirty = true;
            }
            if self.current.is_some() && ui.button(tr("Guardar BPM e compasso na música")).clicked() {
                let bpm = format!("{:.0}", self.metro.bpm);
                // a song in 6/4 stays in 6/4: only a different count is written
                let had = self.current_song().and_then(|s| song::parse(&s.text).meta.time);
                self.edit_meta("Tempo", &bpm);
                if had.is_none_or(|t| t.0 != self.metro.beats_per_bar) {
                    self.edit_meta("Time", &bar_label(self.metro.beats_per_bar));
                }
                self.toast(tr("Guardado na música"), now);
            }
            ui.label(
                RichText::new(tr("O metrónomo pisca no botão em baixo: âmbar no 1.º tempo, cinzento nos outros."))
                    .size(12.0)
                    .color(DARK_LABEL),
            );
        });

        group_label(ui, tr("Rolagem automática"));
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(tr("Duração"));
                if ui.button("−5 s").clicked() {
                    self.auto.duration = self.auto.duration.saturating_sub(5).max(5);
                }
                ui.label(RichText::new(song::format_duration(self.auto.duration)).size(22.0).strong());
                if ui.button("+5 s").clicked() {
                    self.auto.duration += 5;
                }
            });
            ui.horizontal(|ui| {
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
            ui.horizontal(|ui| {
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
        let Some(id) = self.current else { return };
        let Some(song) = self.lib.song_mut(id) else { return };
        song.text = song::with_meta(&song.text, name, value);
        self.dirty = true;
    }

    fn pedals_panel(&mut self, ui: &mut Ui, now: f64) {
        self.pedal_section(ui, now);
        group_label(ui, tr("Teclas"));
        for (k, a) in [
            (tr("Page Down · Espaço · ↓"), tr("Avançar página")),
            (tr("Page Up · ↑"), tr("Recuar página")),
            ("→", tr("Música seguinte")),
            ("←", tr("Música anterior")),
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
        ui.add(egui::Slider::new(&mut p, 0.25..=1.0).text(tr("do ecrã")).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)));
        if p != self.lib.settings.scroll_percentage {
            self.lib.settings.scroll_percentage = p;
            self.dirty = true;
        }
        ui.label(
            RichText::new(tr("Também pode tocar no quarto de cima ou de baixo da página para recuar ou avançar, e no meio para ecrã inteiro."))
                .size(12.0)
                .color(DARK_LABEL),
        );
    }

    /// The utilities: six sections to choose from at the top, and only the
    /// chosen one below, in cards of related choices.
    fn utilities_panel(&mut self, ui: &mut Ui, now: f64) {
        let mut tab = self.util_tab.unwrap_or(if self.current.is_some() { 0 } else { 1 });
        ui.add_space(4.0);
        section_tiles(
            ui,
            &[
                (Icon::Songs, tr("Esta música")),
                (Icon::Plus, tr("Adicionar")),
                (Icon::Metronome, tr("Ferramentas")),
                (Icon::Link, tr("Ligações")),
                (Icon::Books, tr("Biblioteca")),
                (Icon::Settings, tr("Definições")),
            ],
            &mut tab,
        );
        self.util_tab = Some(tab);
        ui.add_space(4.0);
        match tab {
            0 => self.utilities_song(ui, now),
            1 => self.utilities_add(ui, now),
            2 => self.utilities_tools(ui),
            3 => self.utilities_links(ui),
            4 => self.utilities_library(ui, now),
            _ => self.utilities_settings(ui),
        }
        ui.add_space(12.0);
    }

    /// A row that opens another panel.
    fn opens(&mut self, ui: &mut Ui, icon: Icon, name: &str, about: &str, panel: Panel) {
        if option_row(ui, icon, SECONDARY, name, about, "›").clicked() {
            self.panel = Some(panel);
        }
    }

    fn utilities_song(&mut self, ui: &mut Ui, now: f64) {
        let Some((id, title)) = self.current.and_then(|c| self.lib.song(c).map(|s| (c, crate::library::song_title(s)))) else {
            ui.add_space(10.0);
            card(ui, |ui| {
                ui.label(RichText::new(tr("Abra uma música para ver aqui o que pode fazer com ela.")).size(15.0).color(EMPTY_TEXT));
            });
            return;
        };
        group_label(ui, &title);
        card(ui, |ui| {
            if option_row(ui, Icon::Edit, SECONDARY, tr("Editar"), tr("Mudar a letra, os acordes, o tom e os dados"), "›").clicked() {
                self.begin_edit(Some(id));
            }
            self.opens(ui, Icon::Order, tr("Ordem das secções"), tr("Escolher por que ordem se tocam as partes (Flow)"), Panel::Flow);
            self.opens(ui, Icon::Attach, tr("Ficheiros da música"), tr("Juntar a partitura (PDF ou imagem) e o áudio"), Panel::Attachments);
        });
        group_label(ui, tr("Notas"));
        card(ui, |ui| {
            if option_row(ui, Icon::Annotate, SECONDARY, tr("Desenhar"), tr("Riscar e sublinhar à mão por cima da página"), "›").clicked() {
                self.drawing = true;
                self.panel = None;
            }
            self.opens(ui, Icon::Message, tr("Anotações"), tr("Escrever um lembrete preso a esta música"), Panel::Annotations);
        });
        group_label(ui, tr("Copiar ou apagar"));
        card(ui, |ui| {
            if option_row(ui, Icon::Copy, SECONDARY, tr("Duplicar"), tr("Fazer uma cópia para mudar à vontade"), "").clicked() {
                if let Some(id) = self.lib.duplicate_song(id) {
                    self.dirty = true;
                    self.open_song(id, now);
                    self.toast(tr("Música duplicada"), now);
                }
            }
            if option_row(ui, Icon::Bin, DANGER, tr("Apagar"), tr("Pergunta primeiro; depois fica na Reciclagem"), "›").clicked() {
                self.panel = Some(Panel::ConfirmDelete(id));
            }
        });
    }

    fn utilities_add(&mut self, ui: &mut Ui, _now: f64) {
        group_label(ui, tr("Já feitas"));
        card(ui, |ui| {
            self.opens(ui, Icon::Globe, tr("Importar da internet"), tr("Procurar a cifra pelo nome e guardá-la com um toque"), Panel::WebImport);
            if option_row(ui, Icon::Import, SECONDARY, tr("Importar ficheiros"), "PDF, SongbookPro, ChordPro, OpenSong, OnSong", "›").clicked() {
                self.start_pick(super::media::PickFor::NewSongs);
            }
            if option_row(ui, Icon::Paste, SECONDARY, tr("Importar texto"), tr("Colar uma cifra que já copiou de outro lado"), "›").clicked() {
                self.import_text.clear();
                self.panel = Some(Panel::Import);
            }
        });
        group_label(ui, tr("Criar de raiz"));
        card(ui, |ui| {
            if option_row(ui, Icon::Plus, SECONDARY, tr("Nova música"), tr("Escrever a letra e os acordes"), "›").clicked() {
                self.begin_edit(None);
            }
            self.opens(ui, Icon::Lines, tr("Só a letra"), tr("Uma música sem acordes"), Panel::LyricsOnly);
            // the model runs on a desktop computer only
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            if option_row(ui, Icon::Wave, SECONDARY, tr("Estúdio IA"), tr("Tirar a letra e os acordes de uma gravação (MP3, WAV)"), "›").clicked() {
                self.open_studio(None);
            }
        });
    }

    fn utilities_tools(&mut self, ui: &mut Ui) {
        group_label(ui, tr("Afinação"));
        card(ui, |ui| {
            self.opens(ui, Icon::Fork, tr("Afinador"), tr("Ouve o instrumento e diz se está afinado"), Panel::Tuner);
            self.opens(ui, Icon::Speaker, tr("Gerador de notas"), tr("Toca uma nota para afinar ou dar o tom"), Panel::Tones);
        });
        group_label(ui, tr("Acordes"));
        card(ui, |ui| {
            self.opens(ui, Icon::Fretboard, tr("Diagramas de acordes"), tr("Ver onde pôr os dedos em cada acorde"), Panel::Diagrams);
            if switch_row(ui, tr("Diagramas de acordes para canhotos"), "", &mut self.lib.settings.left_handed) {
                self.dirty = true;
            }
        });
        group_label(ui, tr("Metrónomo"));
        card(ui, |ui| {
            let mut t = self.lib.settings.metronome_timeout;
            let opts = [(tr("Nunca"), 0u32), ("1 min", 60), ("2 min", 120), ("5 min", 300), ("10 min", 600)];
            ui.horizontal(|ui| {
                ui.set_min_height(34.0);
                ui.label(RichText::new(tr("O metrónomo pára sozinho")).size(16.0).color(LIST_TEXT));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let cur = opts.iter().find(|o| o.1 == t).map(|o| o.0).unwrap_or(tr("Nunca"));
                    egui::ComboBox::from_id_salt("metro_timeout").width(84.0).selected_text(cur).show_ui(ui, |ui| {
                        for (l, v) in opts {
                            ui.selectable_value(&mut t, v, l);
                        }
                    });
                });
            });
            if t != self.lib.settings.metronome_timeout {
                self.lib.settings.metronome_timeout = t;
                self.dirty = true;
            }
        });
    }

    fn utilities_links(&mut self, ui: &mut Ui) {
        group_label(ui, tr("Outros aparelhos"));
        card(ui, |ui| {
            self.opens(ui, Icon::Devices, tr("Computador e tablet"), tr("Passar as músicas de um para o outro e controlar à distância"), Panel::Sync);
            self.opens(ui, Icon::People, tr("Ligar à banda"), tr("Um lidera e todos veem a mesma música"), Panel::Band);
        });
        group_label(ui, tr("No palco"));
        card(ui, |ui| {
            self.opens(ui, Icon::Video, tr("Projetor"), tr("Mostrar a letra num ecrã ou TV"), Panel::Video);
            self.opens(ui, Icon::Pedals, tr("Pedais"), tr("Virar a página com o pé"), Panel::Pedals);
            self.opens(ui, Icon::Keys, "MIDI", tr("Virar páginas e falar com teclados e outros aparelhos MIDI"), Panel::Midi);
        });
    }

    fn utilities_library(&mut self, ui: &mut Ui, now: f64) {
        group_label(ui, tr("Cópias de segurança"));
        card(ui, |ui| {
            if switch_row(ui, tr("Cópia de segurança automática semanal"), "", &mut self.lib.settings.auto_backup) {
                self.dirty = true;
            }
            if option_row(ui, Icon::Save, SECONDARY, tr("Fazer cópia de segurança"), tr("Guarda já uma cópia das músicas neste aparelho"), "").clicked() {
                let msg = match &self.export_dir {
                    Some(dir) => {
                        let path = dir.join("palco-copia-de-seguranca.json");
                        match std::fs::create_dir_all(dir).and_then(|_| std::fs::write(&path, serde_json::to_string_pretty(&self.lib).unwrap_or_default())) {
                            Ok(_) => crate::tf!("Cópia guardada em {}", path.display()),
                            Err(e) => crate::tf!("Erro: {e}"),
                        }
                    }
                    None => tr("Sem pasta para guardar").into(),
                };
                self.toast(msg, now);
            }
            if option_row(
                ui,
                Icon::Share,
                SECONDARY,
                tr("Guardar cópia no Google Drive, Dropbox…"),
                tr("Tudo num só ficheiro: músicas, alinhamentos, partituras e faixas"),
                "›",
            )
            .clicked()
            {
                self.save_backup_to(now);
            }
            self.opens(ui, Icon::Import, tr("Restaurar e importar"), tr("Trazer de volta uma cópia guardada"), Panel::Restore);
            self.opens(ui, Icon::Cloud, tr("Nuvem (WebDAV / Nextcloud)"), tr("Guardar e ir buscar as músicas ao seu servidor"), Panel::Cloud);
        });
        self.auto_copy_card(ui, now);
        group_label(ui, tr("Organizar"));
        card(ui, |ui| {
            self.opens(ui, Icon::Zoom, tr("Procurar e substituir"), tr("Mudar uma palavra em todas as músicas de uma vez"), Panel::Replace);
            let bin = self.lib.trash.len();
            let count = if bin > 0 { format!("{bin}  ›") } else { "›".into() };
            if option_row(ui, Icon::Bin, SECONDARY, tr("Reciclagem"), tr("Recuperar músicas apagadas"), &count).clicked() {
                self.panel = Some(Panel::Trash);
            }
            if switch_row(ui, tr("Ignorar \"The\" ao ordenar"), "", &mut self.lib.settings.strip_the) {
                self.dirty = true;
            }
            if switch_row(ui, tr("Numerar músicas nos alinhamentos"), "", &mut self.lib.settings.set_show_numbers) {
                self.dirty = true;
            }
        });
        group_label(ui, tr("Atuações"));
        card(ui, |ui| {
            self.opens(ui, Icon::Clock, tr("Histórico de atuações"), tr("O que tocou e em que dia"), Panel::History);
            self.opens(ui, Icon::Chart, tr("Mais tocadas"), tr("Quantas vezes tocou cada música, e o relatório CCLI"), Panel::Usage);
        });
        ui.add_space(10.0);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new(crate::tf!("{} músicas · {} alinhamentos", self.lib.songs.len(), self.lib.sets.iter().filter(|s| !s.folder).count()))
                    .size(12.0)
                    .color(DARK_LABEL),
            );
        });
    }

    fn utilities_settings(&mut self, ui: &mut Ui) {
        // each language with its name in its own language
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
        card(ui, |ui| {
            if option_row(ui, Icon::Info, APP_COLOR, tr("Manual"), tr("Tudo o que o Palco faz, explicado por capítulos"), "›").clicked() {
                self.open_manual();
            }
        });
        group_label(ui, tr("Ecrã"));
        card(ui, |ui| {
            let s = &mut self.lib.settings;
            let mut changed = switch_row(ui, tr("Modo de pouca luz"), "", &mut s.low_light);
            changed |= switch_row(ui, tr("Barra de baixo (secções e posição)"), "", &mut s.show_live_bar);
            changed |= switch_row(ui, tr("Mostrar a música seguinte na barra de baixo"), "", &mut s.show_next_song);
            // with the system keyboard the accents are already there
            if !crate::ime::available() {
                changed |= switch_row(ui, tr("Barra de acentos ao escrever (ç, ã, é…)"), "", &mut s.accent_bar);
            }
            self.dirty |= changed;
        });
        group_label(ui, tr("Arranque e perfis"));
        card(ui, |ui| {
            if switch_row(ui, tr("Reabrir o alinhamento ao iniciar"), "", &mut self.lib.settings.resume_set) {
                self.dirty = true;
            }
            self.opens(ui, Icon::Person, tr("Perfis"), tr("Guardar definições diferentes para voz, guitarra…"), Panel::Profiles);
        });
        group_label(ui, tr("Sobre a app"));
        card(ui, |ui| {
            self.opens(ui, Icon::Info, tr("Acerca"), tr("A versão instalada e o que é o Palco"), Panel::About);
        });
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
                sharps_flats(ui, &mut st.enharmonic, w);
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
                        ui.painter().circle_filled(r.center(), 16.0, *col);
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
                let st = &mut self.lib.settings;
                group_label(ui, tr("Tamanho do texto"));
                size_row(ui, &mut st.font_scale, 0.6, 2.0);
                group_label(ui, tr("Nome da música"));
                size_row(ui, &mut st.title_scale, 0.7, 1.8);
                group_label(ui, tr("Nome do artista"));
                size_row(ui, &mut st.artist_scale, 0.7, 1.8);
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
                toggle_row(ui, tr("Dividir a música em páginas pelas secções"), &mut st.page_mode);
                if st.page_mode {
                    ui.label(RichText::new(tr("Cada secção (intro, verso, refrão…) fica inteira numa página; deslize ou toque nos lados para mudar de página.")).size(12.5).color(DARK_LABEL));
                    group_label(ui, tr("Colunas por página"));
                    segmented(ui, &[tr("Auto"), "1", "2", "3"], &mut st.page_columns, w);
                    toggle_row(ui, tr("Ajustar a música a uma só página"), &mut st.fit_page);
                    toggle_row(ui, tr("Setas suaves para virar a página"), &mut st.page_arrows);
                    group_label(ui, tr("Partituras (PDF e imagens)"));
                    toggle_row(ui, tr("Duas páginas lado a lado no ecrã deitado"), &mut st.sheet_two_pages);
                    toggle_row(ui, tr("Virar meia página de cada vez"), &mut st.half_page);
                    toggle_row(ui, tr("Cortar as margens brancas"), &mut st.sheet_crop);
                    toggle_row(ui, tr("Inverter as cores com pouca luz"), &mut st.sheet_invert);
                }
            }
            _ => {
                let st = &mut self.lib.settings;
                toggle_row(ui, tr("Modo de pouca luz (página escura)"), &mut st.low_light);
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
            // A row as tall as the key and its line, so − and + sit level.
            ui.allocate_ui_with_layout(vec2(ui.available_width(), if meta.guess.is_some() { 74.0 } else { 58.0 }), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                if ui.add(egui::Button::new(RichText::new("−").size(20.0)).min_size(vec2(64.0, 46.0))).clicked() {
                    self.change_transpose(-1);
                }
                ui.vertical(|ui| {
                    ui.label(RichText::new(now_key).size(30.0).strong().color(APP_COLOR));
                    ui.label(RichText::new(crate::tf!("original {orig} · {:+} meios-tons", semis)).size(12.0).color(DARK_LABEL));
                    if meta.guess.is_some() {
                        ui.label(RichText::new(tr("detetado pelos acordes")).size(12.0).color(DARK_LABEL));
                    }
                });
                if ui.add(egui::Button::new(RichText::new("+").size(20.0)).min_size(vec2(64.0, 46.0))).clicked() {
                    self.change_transpose(1);
                }
            });
            if let Some((root, minor)) = meta.tone().and_then(song::key_root) {
                ui.horizontal_wrapped(|ui| {
                    for i in 0..12 {
                        let target = (root + i).rem_euclid(12);
                        let flats = match self.lib.settings.enharmonic {
                            Enharmonic::Flat => true,
                            Enharmonic::Sharp => false,
                            Enharmonic::Auto => song::key_uses_flats(target, minor),
                        };
                        let name = if flats { song::FLATS[target as usize] } else { song::SHARPS[target as usize] };
                        let sel = semis.rem_euclid(12) == i;
                        let b = egui::Button::new(RichText::new(name).color(if sel { Color32::BLACK } else { Color32::WHITE }))
                            .fill(if sel { APP_COLOR } else { SEGMENTED_TRACK })
                            .min_size(vec2(40.0, 34.0));
                        if ui.add(b).clicked() {
                            let t = if i > 6 { i - 12 } else { i };
                            self.set_current_transpose(t);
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
                if ui.button(tr("Gravar na música")).on_hover_text(tr("Reescreve os acordes e o tom no texto")).clicked() && song.transpose != 0 {
                    if let Some(id) = self.current {
                        self.lib.write_transpose(id, pref);
                    }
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
        sharps_flats(ui, &mut self.lib.settings.enharmonic, w);
    }

    fn change_transpose(&mut self, d: i32) {
        let Some(song) = self.current_song() else { return };
        let t = self.song_transpose(&song) + d;
        self.set_current_transpose(t);
    }

    fn annotations_panel(&mut self, ui: &mut Ui) {
        let Some(id) = self.current else {
            ui.label(RichText::new(tr("Abra uma música para lhe juntar notas.")).color(EMPTY_TEXT));
            return;
        };
        group_label(ui, tr("Nota autocolante desta música"));
        let mut changed = false;
        if let Some(s) = self.lib.song_mut(id) {
            changed = ui
                .add(
                    egui::TextEdit::multiline(&mut s.notes)
                        .desired_rows(6)
                        .desired_width(f32::INFINITY)
                        .hint_text(tr("Ex.: entrada só com piano, baixar no 2.º refrão…")),
                )
                .changed();
        }
        if changed {
            self.dirty = true;
        }
        if toggle_row(ui, tr("Mostrar notas na página"), &mut self.lib.settings.show_notes) {
            self.dirty = true;
        }
        group_label(ui, tr("Desenho à mão"));
        let n = self.lib.song(id).map(|s| s.drawings.len()).unwrap_or(0);
        if primary_button(ui, tr("Desenhar sobre a página"), APP_COLOR) {
            self.drawing = true;
            self.panel = None;
        }
        ui.label(RichText::new(crate::tf!("{n} traço(s) nesta música. Os desenhos acompanham a página quando ela rola.")).size(12.0).color(DARK_LABEL));
    }

    fn organizer_panel(&mut self, ui: &mut Ui, now: f64) {
        if let Some(song) = self.current_song() {
            let m = song::parse(&song.text).meta;
            let mut toggle = false;
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    let (r, resp) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::click());
                    draw_star(ui.painter(), r.center(), 16.0, if song.favorite { STAR_ON } else { STAR_OFF }, song.favorite);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&m.title).size(18.0).strong());
                        ui.label(
                            RichText::new(if song.favorite { tr("Nos favoritos") } else { tr("Toque na estrela para marcar como favorita") })
                                .size(12.0)
                                .color(DARK_LABEL),
                        );
                    });
                    toggle = resp.clicked();
                });
            });
            if toggle {
                if let Some(s) = self.lib.song_mut(song.id) {
                    s.favorite = !s.favorite;
                }
                self.dirty = true;
            }
            // MobileSheets "Rating"
            group_label(ui, tr("Classificação"));
            let mut stars = song.rating;
            ui.horizontal(|ui| {
                for n in 1..=5u8 {
                    let (r, resp) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::click());
                    let on = n <= stars;
                    draw_star(ui.painter(), r.center(), 14.0, if on { STAR_ON } else { STAR_OFF }, on);
                    if resp.clicked() {
                        stars = if stars == n { n - 1 } else { n };
                    }
                }
                ui.label(RichText::new(if stars == 0 { tr("Sem estrelas").to_string() } else { crate::tf!("{stars} de 5") }).color(DARK_LABEL));
            });
            if stars != song.rating {
                if let Some(s) = self.lib.song_mut(song.id) {
                    s.rating = stars;
                }
                self.dirty = true;
            }
            // SongbookPro "Edit Tags" (kept in the song's Keywords line)
            group_label(ui, tr("Etiquetas"));
            let mut tags = m.tags.clone();
            let mut changed = false;
            ui.horizontal_wrapped(|ui| {
                let mut remove = None;
                for (i, t) in tags.iter().enumerate() {
                    let b = egui::Button::new(RichText::new(format!("{t}  ×")).color(Color32::BLACK)).fill(APP_COLOR);
                    if ui.add(b).on_hover_text(tr("Tirar esta etiqueta")).clicked() {
                        remove = Some(i);
                    }
                }
                if let Some(i) = remove {
                    tags.remove(i);
                    changed = true;
                }
                let r = ui.add(crate::theme::field(&mut self.tag_input).hint_text(tr("Nova etiqueta")).desired_width(140.0));
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (ui.button("+").clicked() || enter) && !self.tag_input.trim().is_empty() {
                    for t in self.tag_input.split(',').map(str::trim).filter(|t| !t.is_empty()) {
                        if !tags.iter().any(|x| x.eq_ignore_ascii_case(t)) {
                            tags.push(t.to_string());
                        }
                    }
                    self.tag_input.clear();
                    changed = true;
                }
            });
            // other tags already used in the library, one tap to add
            let others: Vec<String> = self.lib.groups().tags.into_iter().map(|t| t.0).filter(|t| !tags.iter().any(|x| x.eq_ignore_ascii_case(t))).collect();
            if !others.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(tr("Usadas:")).size(12.0).color(DARK_LABEL));
                    for t in others {
                        if ui.small_button(format!("+ {t}")).clicked() {
                            tags.push(t);
                            changed = true;
                        }
                    }
                });
            }
            if changed {
                // one line only: drop "Tags:"/"Etiquetas:" lines, keep "Keywords:" (OnSong's name)
                self.edit_meta("Tags", "");
                self.edit_meta("Etiquetas", "");
                self.edit_meta("Keywords", &tags.join(", "));
            }
            ui.horizontal(|ui| {
                if ui.button(tr("Duplicar esta música")).clicked() {
                    if let Some(nid) = self.lib.duplicate_song(song.id) {
                        self.dirty = true;
                        self.open_song(nid, now);
                        self.toast(tr("Cópia criada e aberta"), now);
                    }
                }
            });
        }
        group_label(ui, tr("Favoritos"));
        let favs: Vec<(u64, Meta)> = self.sorted_ids().into_iter().filter(|a| a.2).map(|a| (a.0, a.1)).collect();
        let mut open = None;
        for (id, m) in &favs {
            if song_row(ui, &m.title, &m.artist, m.tone(), true, self.current == Some(*id), None).clicked() {
                open = Some(*id);
            }
        }
        if favs.is_empty() {
            ui.label(RichText::new(tr("Ainda não há favoritos.")).color(EMPTY_TEXT));
        }
        if let Some(id) = open {
            self.pause_set();
            self.open_song(id, now);
            self.panel = None;
        }
        group_label(ui, tr("Músicas por tom"));
        let mut by_key: std::collections::BTreeMap<String, Vec<(u64, String)>> = Default::default();
        for s in &self.lib.songs {
            let m = song::parse(&s.text).meta;
            by_key.entry(m.tone().unwrap_or("—").to_string()).or_default().push((s.id, m.title));
        }
        let mut open = None;
        for (k, list) in by_key {
            ui.collapsing(format!("{k}  ({})", list.len()), |ui| {
                for (id, t) in list {
                    if menu_row(ui, &t, "").clicked() {
                        open = Some(id);
                    }
                }
            });
        }
        if let Some(id) = open {
            self.pause_set();
            self.open_song(id, now);
            self.panel = None;
        }
    }

    fn messages_panel(&mut self, ui: &mut Ui, now: f64) {
        ui.label(tr("Escreva uma mensagem para aparecer em grande por cima da música (por exemplo, para a banda)."));
        if self.conn.role == 1 {
            ui.label(RichText::new(tr("Este aparelho é o líder da banda: a mensagem aparece também nos aparelhos que o seguem.")).size(12.0).color(APP_COLOR));
        } else {
            ui.label(RichText::new(tr("Para a mensagem aparecer nos aparelhos da banda, ligue este como líder em \"Ligar à banda\".")).size(12.0).color(DARK_LABEL));
        }
        ui.add_space(4.0);
        let resp = ui.add(
            crate::theme::field(&mut self.message_text)
                .hint_text(tr("Ex.: Repetir o refrão"))
                .desired_width(f32::INFINITY)
                .font(FontId::proportional(18.0)),
        );
        let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let send = primary_button(ui, tr("Enviar"), APP_COLOR);
        if (send || enter) && !self.message_text.trim().is_empty() {
            let m = self.message_text.trim().to_string();
            self.show_flash(m.clone(), now);
            self.recent_messages.retain(|x| x != &m);
            self.recent_messages.insert(0, m);
            self.recent_messages.truncate(8);
            self.message_text.clear();
            self.panel = None;
        }
        group_label(ui, tr("Rápidas"));
        let mut pick = None;
        ui.horizontal_wrapped(|ui| {
            for q in [tr("Repetir o refrão"), tr("Mais uma vez"), tr("Final"), tr("Mais devagar"), tr("Mais rápido"), tr("Só voz")] {
                if ui.button(q).clicked() {
                    pick = Some(q.to_string());
                }
            }
        });
        if !self.recent_messages.is_empty() {
            group_label(ui, tr("Recentes"));
            for m in self.recent_messages.clone() {
                if menu_row(ui, &m, "").clicked() {
                    pick = Some(m);
                }
            }
        }
        if let Some(m) = pick {
            self.show_flash(m, now);
            self.panel = None;
        }
    }

    pub(super) fn show_flash(&mut self, msg: String, now: f64) {
        if self.conn.role == 1 {
            // leader of the band: the followers show it too
            self.conn.out_msg = Some((library::unix_now(), msg.clone()));
        }
        let words = msg.split_whitespace().count().max(1) as f32;
        let dur = (words * self.lib.settings.flash_per_word).max(2.5);
        self.flash = Some((msg, now + dur as f64));
    }

    fn editor_panel(&mut self, ui: &mut Ui, now: f64) {
        // for undo: the text as the frame began
        let start = self.editor_text.clone();
        let mut undone = false;
        let mut by_button = false;
        let above = self.lib.settings.editor_chords_above;
        ui.horizontal_wrapped(|ui| {
            // (first, so the text box does not take Ctrl+Z itself)
            undone = self.editor_hist.buttons(ui, &mut self.editor_text);
            ui.add_space(8.0);
            for (label, ins) in [("[ ]", "[]"), (tr("Verso:"), tr("\nVerso:\n")), (tr("Refrão:"), tr("\nRefrão:\n")), (tr("Ponte:"), tr("\nPonte:\n")), ("Key:", "\nKey: "), ("( )", "()")] {
                if above && ins == "[]" {
                    continue;
                }
                if ui.button(label).clicked() {
                    self.editor_text.push_str(ins);
                    by_button = true;
                }
            }
            if !above && ui.button(tr("Converter acordes por cima")).on_hover_text(tr("Passa acordes escritos na linha de cima para dentro da letra")).clicked() {
                self.editor_text = song::convert_chords_over_lyrics(&self.editor_text);
                by_button = true;
            }
            if !self.editor_drag {
                let (label, tip) = if above {
                    (tr("Acordes entre [ ]"), tr("Escrever os acordes dentro da letra, entre parênteses retos"))
                } else {
                    (tr("Acordes por cima"), tr("Escrever os acordes na linha de cima, como numa cifra"))
                };
                if ui.button(label).on_hover_text(tip).clicked() {
                    self.lib.settings.editor_chords_above = !above;
                    self.editor_above_src = None;
                    self.dirty = true;
                }
            }
            let label = if self.editor_drag { tr("Escrever o texto") } else if cfg!(any(target_os = "android", target_os = "ios")) { tr("Mover acordes com o dedo") } else { tr("Mover acordes com o rato") };
            if ui.button(label).on_hover_text(tr("Arraste cada acorde para a sílaba certa")).clicked() {
                self.editor_drag = !self.editor_drag;
            }
        });
        if self.editor_drag {
            egui::ScrollArea::both().id_salt("editor_drag").max_height(ui.available_height() - 110.0).show(ui, |ui| {
                Frame::default().fill(Color32::from_rgb(0xFB, 0xF7, 0xEF)).corner_radius(CornerRadius::same(5)).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    super::chordmove::editor(ui, "editor", &mut self.editor_text, false);
                });
            });
        } else if self.lib.settings.editor_chords_above {
            // the text as a usual chart; the song keeps its [chords] underneath
            if self.editor_above_src.as_deref() != Some(self.editor_text.as_str()) {
                self.editor_units = song::above_units(&self.editor_text);
                self.editor_above = song::above_text(&self.editor_units);
                self.editor_above_src = Some(self.editor_text.clone());
            }
            let text_color = ui.visuals().text_color();
            // long lines scroll sideways instead of wrapping, so each chord stays over its letter
            let mut layouter = |ui: &Ui, s: &str, _wrap: f32| {
                let mut job = egui::text::LayoutJob::default();
                for line in s.split_inclusive('\n') {
                    let chords = song::is_editor_chord_line(line);
                    let format = egui::TextFormat {
                        font_id: FontId::monospace(15.0),
                        color: if chords { APP_COLOR } else { text_color },
                        ..Default::default()
                    };
                    job.append(line, 0.0, format);
                }
                job.wrap.max_width = f32::INFINITY;
                ui.fonts(|f| f.layout_job(job))
            };
            let before = self.editor_above.clone();
            egui::ScrollArea::horizontal().id_salt("editor_above").show(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut self.editor_above)
                        .font(FontId::monospace(15.0))
                        .desired_width(ui.available_width().max(600.0))
                        .desired_rows(22)
                        .code_editor()
                        .layouter(&mut layouter),
                );
            });
            if self.editor_above != before {
                song::keep_chords_in_place(&before, &mut self.editor_above);
                // only the lines around the change are read again
                song::edit_above_units(&mut self.editor_units, &self.editor_above);
                self.editor_text = song::inline_text(&self.editor_units);
                self.editor_above_src = Some(self.editor_text.clone());
            }
        } else {
            ui.add(egui::TextEdit::multiline(&mut self.editor_text).font(FontId::monospace(15.0)).desired_width(f32::INFINITY).desired_rows(22).code_editor());
        }
        if !undone {
            // typing in one go is one step; buttons and moved chords are steps of their own
            let group = if by_button || self.editor_drag { None } else { Some("typing") };
            self.editor_hist.watch(&start, &self.editor_text, now, group);
        }
        let help = if self.lib.settings.editor_chords_above && !self.editor_drag {
            tr("1.ª linha: título · 2.ª linha: artista · \"Key: G\", \"Tempo: 90\", \"Time: 4/4\", \"Capo: 2\", \"Duration: 3:30\" · secções terminam com \":\" · acordes na linha de cima, cada um por cima da sua sílaba · * negrito, / itálico, &red: cor, >yellow: realce")
        } else {
            tr("1.ª linha: título · 2.ª linha: artista · \"Key: G\", \"Tempo: 90\", \"Time: 4/4\", \"Capo: 2\", \"Duration: 3:30\" · secções terminam com \":\" · acordes entre [ ] · * negrito, / itálico, &red: cor, >yellow: realce")
        };
        ui.label(
            RichText::new(help)
                .size(12.0)
                .color(DARK_LABEL),
        );
        ui.horizontal(|ui| {
            if primary_button(ui, tr("Guardar"), APP_COLOR) {
                self.save_editor(now);
                self.panel = None;
            }
            if ui.button(tr("Cancelar")).clicked() {
                self.panel = None;
            }
        });
    }

    pub(super) fn save_editor(&mut self, now: f64) {
        let text = self.editor_text.clone();
        if text.trim().is_empty() {
            return;
        }
        match self.editor_song.and_then(|id| self.lib.song_mut(id)) {
            Some(s) => s.text = text,
            None => {
                let id = self.lib.add_song(text);
                self.editor_song = Some(id);
                self.active_set = None;
                self.open_song(id, now);
            }
        }
        self.dirty = true;
        self.toast(tr("Música guardada"), now);
    }

    fn import_panel(&mut self, ui: &mut Ui, now: f64) {
        if menu_row(ui, tr("Nova música em branco"), "›").clicked() {
            self.begin_edit(None);
            return;
        }
        if menu_row(ui, tr("Só a letra (sem acordes)"), "›").clicked() {
            self.panel = Some(Panel::LyricsOnly);
            return;
        }
        if menu_row(ui, tr("Importar da internet"), "›").clicked() {
            self.panel = Some(Panel::WebImport);
            return;
        }
        if menu_row(ui, tr("Importar ficheiros (PDF, SongbookPro, ChordPro, OpenSong, OnSong)"), "›").clicked() {
            self.start_pick(super::media::PickFor::NewSongs);
            return;
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if menu_row(ui, tr("Estúdio IA: criar a partir de uma gravação (MP3, WAV)"), "›").clicked() {
            self.open_studio(None);
            return;
        }
        group_label(ui, tr("Colar texto"));
        ui.label(
            RichText::new(tr("Cole uma cifra (formato OnSong, ChordPro ou acordes por cima da letra). Várias músicas podem ser separadas por uma linha com ---."))
                .size(13.0)
                .color(DARK_LABEL),
        );
        ui.add(egui::TextEdit::multiline(&mut self.import_text).font(FontId::monospace(14.0)).desired_rows(14).desired_width(f32::INFINITY));
        ui.checkbox(&mut self.import_convert, tr("Converter acordes escritos por cima da letra"));
        if primary_button(ui, tr("Adicionar à biblioteca"), APP_COLOR) {
            let mut last = None;
            let mut n = 0;
            for chunk in self.import_text.split("\n---") {
                let t = chunk.trim_matches(|c| c == '-' || c == '\n' || c == '\r' || c == ' ');
                if t.is_empty() {
                    continue;
                }
                let t = if self.import_convert { song::convert_chords_over_lyrics(t) } else { t.to_string() };
                last = Some(self.lib.add_song(t + "\n"));
                n += 1;
            }
            if let Some(id) = last {
                self.dirty = true;
                self.active_set = None;
                self.open_song(id, now);
                self.import_text.clear();
                self.panel = None;
                self.toast(crate::tf!("{n} música(s) adicionada(s)"), now);
            }
        }
    }

    fn confirm_delete(&mut self, ui: &mut Ui, id: u64, now: f64) {
        let title = self.lib.song(id).map(library::song_title).unwrap_or_default();
        ui.label(RichText::new(crate::tf!("Apagar \"{title}\"?")).size(18.0));
        ui.label(RichText::new(tr("A música sai de todos os alinhamentos e vai para a reciclagem, de onde pode ser restaurada.")).color(DARK_LABEL));
        ui.horizontal(|ui| {
            if ui
                .add(egui::Button::new(RichText::new(tr("Apagar")).color(Color32::WHITE)).fill(Color32::from_rgb(0xD0, 0x30, 0x30)).min_size(vec2(110.0, 38.0)))
                .clicked()
            {
                self.lib.delete_song(id);
                if self.current == Some(id) {
                    self.current = None;
                    if let Some(first) = self.sorted_ids().first().map(|a| a.0) {
                        self.open_song(first, now);
                    }
                }
                self.dirty = true;
                self.panel = None;
                self.toast(tr("Música enviada para a reciclagem"), now);
            }
            if ui.button(tr("Cancelar")).clicked() {
                self.panel = None;
            }
        });
    }

    /// Start the tuner while its panel is open, stop it when closed, and poll it every 33 ms
    /// (TunerController.start / stop / invokeSuspend).
    pub(super) fn tuner_tick(&mut self, ctx: &egui::Context, now: f64) {
        use crate::audio::{TunerIn, TUNER_POLL_MS};
        if self.panel != Some(Panel::Tuner) {
            if self.tuner.is_some() {
                self.tuner = None;
                self.tuner_smooth = Default::default();
            }
            self.tuner_error = None;
            return;
        }
        if self.tuner.is_none() && self.tuner_error.is_none() {
            if self.shot_mode {
                // Screenshots run without a microphone: feed a slightly flat G string.
                self.tuner = Some(TunerIn::demo(195.2));
            } else if !crate::ime::ask_mic() {
                self.tuner_error = Some(tr("Autorize o microfone (pedido no ecrã) e volte a abrir o afinador.").into());
            } else {
                match TunerIn::open() {
                    Ok(t) => self.tuner = Some(t),
                    Err(e) => self.tuner_error = Some(e),
                }
            }
        }
        if let Some(t) = &self.tuner {
            if now - self.tuner_last_poll >= TUNER_POLL_MS as f64 / 1000.0 {
                self.tuner_last_poll = now;
                let p = t.poll();
                self.tuner_smooth.push(p);
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(TUNER_POLL_MS));
        }
    }

    fn tuner_panel(&mut self, ui: &mut Ui) {
        use crate::audio::{note_info, TUNER_CENTS_LIMIT};
        if let Some(e) = &self.tuner_error {
            ui.label(RichText::new(crate::tf!("Não foi possível usar o microfone: {e}")).color(SECONDARY));
            if ui.button(tr("Tentar outra vez")).clicked() {
                self.tuner_error = None;
            }
            return;
        }
        let shown = self.tuner_smooth.shown;
        let w = ui.available_width();
        let inst = self.lib.settings.tuner_instrument.min(crate::audio::TUNINGS.len() - 1);
        ui.horizontal(|ui| {
            ui.label(tr("Instrumento"));
            let mut v = inst;
            egui::ComboBox::from_id_salt("tuner_inst").selected_text(tr(crate::audio::TUNINGS[inst].0)).show_ui(ui, |ui| {
                for (i, (name, _)) in crate::audio::TUNINGS.iter().enumerate() {
                    ui.selectable_value(&mut v, i, tr(name));
                }
            });
            if v != inst {
                self.lib.settings.tuner_instrument = v;
                self.dirty = true;
            }
        });
        let strings = crate::audio::TUNINGS[inst].1;
        let reference = self.lib.settings.reference_hz;
        let target = shown.and_then(|(hz, _)| crate::audio::nearest_string(hz, reference, strings));
        if !strings.is_empty() {
            // string buttons, the nearest one lit
            ui.horizontal_wrapped(|ui| {
                let n = strings.len();
                for (i, m) in strings.iter().enumerate() {
                    let ni = note_info(crate::audio::note_hz(*m, reference), reference, self.tuner_flats);
                    let lit = target.map(|t| t.0) == Some(i);
                    let txt = RichText::new(format!("{}  {}{}", n - i, ni.name, ni.octave)).size(16.0).color(if lit { Color32::BLACK } else { Color32::WHITE });
                    let _ = ui.selectable_label(lit, txt);
                }
            });
        }
        let (rect, _) = ui.allocate_exact_size(vec2(w, 330.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(5), Color32::from_gray(24));
        let center = pos2(rect.center().x, rect.top() + 250.0);
        let radius = (w * 0.42).min(150.0);
        // scale: -50..+50 cents across a 120° arc
        for c in (-TUNER_CENTS_LIMIT..=TUNER_CENTS_LIMIT).step_by(10) {
            let a = (c as f32 / TUNER_CENTS_LIMIT as f32) * 60f32.to_radians();
            let dir = vec2(a.sin(), -a.cos());
            let len = if c == 0 { 22.0 } else { 12.0 };
            let col = if c == 0 { APP_COLOR } else { Color32::from_gray(110) };
            p.line_segment([center + dir * (radius - len), center + dir * radius], Stroke::new(if c == 0 { 3.0_f32 } else { 1.5_f32 }, col));
        }
        match shown {
            Some((hz, clarity)) => {
                let mut n = note_info(hz, self.lib.settings.reference_hz, self.tuner_flats);
                let mut hint = "";
                if let Some((i, c)) = target {
                    // the needle shows the distance to the nearest string
                    let goal = note_info(crate::audio::note_hz(strings[i], reference), reference, self.tuner_flats);
                    n = crate::audio::NoteInfo { name: goal.name, octave: goal.octave, cents: (c.round() as i32).clamp(-TUNER_CENTS_LIMIT, TUNER_CENTS_LIMIT) };
                    hint = if c < -5.0 { tr("Apertar (subir)") } else if c > 5.0 { tr("Desapertar (descer)") } else { tr("Afinada") };
                }
                let in_tune = n.cents.abs() <= 5;
                let col = if in_tune { APP_COLOR } else { SECONDARY };
                let a = (n.cents as f32 / TUNER_CENTS_LIMIT as f32) * 60f32.to_radians();
                let dir = vec2(a.sin(), -a.cos());
                p.line_segment([center, center + dir * (radius - 6.0)], Stroke::new(3.0_f32, col));
                p.circle_filled(center, 7.0, col);
                p.text(pos2(center.x, rect.top() + 8.0), Align2::CENTER_TOP, n.name, FontId::proportional(64.0), Color32::WHITE);
                p.text(pos2(center.x + 44.0, rect.top() + 60.0), Align2::LEFT_BOTTOM, n.octave.to_string(), FontId::proportional(20.0), DARK_LABEL);
                let label = if n.cents == 0 { "0 cents".to_string() } else { format!("{:+} cents", n.cents) };
                p.text(pos2(center.x, center.y + 16.0), Align2::CENTER_TOP, label, FontId::proportional(18.0), col);
                p.text(pos2(center.x, center.y + 42.0), Align2::CENTER_TOP, crate::tf!("{hz:.1} Hz · clareza {:.0}%", clarity * 100.0), FontId::proportional(14.0), DARK_LABEL);
                if !hint.is_empty() {
                    p.text(pos2(rect.left() + 14.0, rect.top() + 14.0), Align2::LEFT_TOP, hint, FontId::proportional(16.0), col);
                }
            }
            None => {
                p.text(pos2(center.x, rect.top() + 8.0), Align2::CENTER_TOP, "—", FontId::proportional(64.0), Color32::from_gray(90));
                p.text(pos2(center.x, center.y + 20.0), Align2::CENTER_TOP, tr("Toque uma nota"), FontId::proportional(18.0), DARK_LABEL);
            }
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(tr("Nomes"));
            if ui.selectable_label(!self.tuner_flats, tr("Sustenidos (#)")).clicked() {
                self.tuner_flats = false;
            }
            if ui.selectable_label(self.tuner_flats, tr("Bemóis (b)")).clicked() {
                self.tuner_flats = true;
            }
        });
        ui.horizontal(|ui| {
            ui.label(tr("Lá de referência"));
            if ui.button("−").clicked() {
                self.lib.settings.reference_hz = (self.lib.settings.reference_hz - 1.0).max(415.0);
                self.dirty = true;
            }
            ui.label(RichText::new(format!("{:.0} Hz", self.lib.settings.reference_hz)).strong());
            if ui.button("+").clicked() {
                self.lib.settings.reference_hz = (self.lib.settings.reference_hz + 1.0).min(466.0);
                self.dirty = true;
            }
        });
        ui.label(
            RichText::new(tr("Deteta notas entre 30 e 1500 Hz. A agulha mostra a distância à nota mais próxima, até 50 cents."))
                .size(12.0)
                .color(DARK_LABEL),
        );
    }
}

/// Sharps or flats: as written in the chart, only flats (D# -> Eb, D#m -> Ebm) or only
/// sharps (Eb -> D#), for every chord, bass note and key shown.
fn sharps_flats(ui: &mut Ui, e: &mut Enharmonic, w: f32) {
    group_label(ui, tr("Sustenidos e bemóis"));
    let mut i = match *e {
        Enharmonic::Auto => 0,
        Enharmonic::Flat => 1,
        Enharmonic::Sharp => 2,
    };
    segmented(ui, &[tr("Como na cifra"), tr("Só bemóis (b)"), tr("Só sustenidos (#)")], &mut i, w);
    *e = [Enharmonic::Auto, Enharmonic::Flat, Enharmonic::Sharp][i];
    let hint = match *e {
        Enharmonic::Auto => tr("Os acordes ficam como foram escritos; ao transpor, seguem o tom da música."),
        Enharmonic::Flat => tr("D# (Ré#) passa a Eb (Mib), C#m a Dbm, F#/A# a Gb/Bb."),
        Enharmonic::Sharp => tr("Eb (Mib) passa a D# (Ré#), Bbm a A#m, Gb/Bb a F#/A#."),
    };
    ui.label(RichText::new(hint).size(12.0).color(DARK_LABEL));
}

/// A size in percent: smaller, a slider, larger.
fn size_row(ui: &mut Ui, scale: &mut f32, min: f32, max: f32) {
    ui.horizontal(|ui| {
        if ui.add(egui::Button::new(RichText::new("A−").size(15.0)).min_size(vec2(48.0, 40.0))).clicked() {
            *scale = (*scale - 0.1).max(min);
        }
        ui.add(egui::Slider::new(scale, min..=max).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)));
        if ui.add(egui::Button::new(RichText::new("A+").size(19.0)).min_size(vec2(48.0, 40.0))).clicked() {
            *scale = (*scale + 0.1).min(max);
        }
    });
}

/// How a bar of `n` beats is written: 3/4, but 6/8.
fn bar_label(n: u32) -> String {
    format!("{n}/{}", if matches!(n, 6 | 7 | 9 | 12) { 8 } else { 4 })
}