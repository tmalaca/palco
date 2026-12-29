//! Estúdio IA used through its screen, drawn nowhere. The recording is never played
//! (`studio_play` writes down what it was asked), nothing is downloaded.

use super::*;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{channel, Sender};

type H = Harness<'static, PalcoApp>;

fn app() -> H {
    let mut h = crate::app::tests::app();
    h.set_size(vec2(1280.0, 800.0));
    h.run_steps(2);
    h
}

fn press(h: &mut H, label: &str) {
    h.get_by_label(label).click();
    h.run_steps(3);
}

/// An analysis "running", with the engine's end of it.
fn running(h: &mut H, file: &str) -> (Sender<Msg>, Arc<AtomicBool>) {
    let (tx, rx) = channel();
    let stop = Arc::new(AtomicBool::new(false));
    let st = h.state_mut();
    st.open_studio(Some(PathBuf::from(file)));
    st.studio.job = Some(rx);
    st.studio.cancel = Some(stop.clone());
    st.studio.step = "A separar a voz…";
    h.run_steps(2);
    (tx, stop)
}

fn example() -> Analysis {
    let mut h = crate::app::tests::app();
    h.state_mut().studio_example(false);
    h.state_mut().studio.result.take().unwrap()
}

#[test]
fn cancelling_is_not_an_error_and_a_late_answer_is_not_shown() {
    let mut h = app();
    let (tx, stop) = running(&mut h, "/x/Banda - Tema.mp3");
    press(&mut h, tr("Cancelar"));
    assert!(stop.load(Ordering::Relaxed));
    // the engine may have been past the last place where it looks
    let _ = tx.send(Msg::Done(Box::new(Ok(example()))));
    h.run_steps(3);
    let st = &h.state().studio;
    assert!(st.job.is_none() && st.result.is_none() && st.error.is_none(), "{:?}", st.error);
    assert!(st.path.is_some() && st.title == "Tema", "ready to start again");
}

#[test]
fn leaving_in_the_middle_stops_the_work_for_good() {
    let mut h = app();
    let (tx, stop) = running(&mut h, "/x/a.mp3");
    press(&mut h, tr("Fechar"));
    assert!(stop.load(Ordering::Relaxed) && !h.state().studio.open);
    assert!(h.state().studio.job.is_none(), "or the screen would never sleep again");
    let _ = tx.send(Msg::Done(Box::new(Err(tr("Cancelado").into()))));
    h.state_mut().open_studio(None);
    h.run_steps(3);
    assert!(h.state().studio.error.is_none());
}

#[test]
fn a_file_cut_short_is_said_with_the_result() {
    let mut h = app();
    let (tx, _) = running(&mut h, "/x/a.wav");
    tx.send(Msg::Cut("cortado: 0:20 de 2:15".into())).unwrap();
    // also while it asks about the chorus
    tx.send(Msg::Done(Box::new(Ok(Analysis { chorus_found: true, ..example() })))).unwrap();
    h.run_steps(3);
    assert!(h.state().studio.result.is_some() && !h.state().studio.chorus_answered);
    h.get_by_label_contains("cortado: 0:20 de 2:15");
}

#[test]
fn a_link_that_arrives_late_does_not_change_the_recording_being_analysed() {
    let mut h = app();
    let (ltx, lrx) = channel();
    let stop = Arc::new(AtomicBool::new(false));
    h.state_mut().open_studio(Some("/x/first.mp3".into()));
    h.state_mut().studio.link_job = Some(lrx);
    h.state_mut().studio.link_cancel = Some(stop.clone());
    h.state_mut().studio_start(0.0);
    let _ = ltx.send(engine::LinkMsg::Done(Ok(("/x/second.m4a".into(), None))));
    h.run_steps(3);
    assert_eq!(h.state().studio.path, Some("/x/first.mp3".into()));
    assert!(stop.load(Ordering::Relaxed));
}

#[test]
fn a_recording_dropped_on_a_finished_analysis_does_not_wipe_it() {
    let mut h = app();
    h.state_mut().studio_example(false);
    h.run_steps(2);
    h.input_mut().dropped_files.push(egui::DroppedFile { path: Some("/x/outra.mp3".into()), ..Default::default() });
    h.run_steps(3);
    assert!(h.state().studio.result.is_some());
    assert_eq!(h.state().studio.title, "Exemplo");
}

#[test]
fn another_recording_does_not_get_the_last_ones_lyrics() {
    let mut h = app();
    h.state_mut().studio_example(false);
    let band = std::env::temp_dir().join(format!("palco-band-{}.wav", crate::sync::new_uid()));
    std::fs::write(&band, "x").unwrap();
    h.state_mut().studio.lyrics = "Uma letra que a pessoa escreveu".into();
    h.state_mut().studio.note = Some("de antes".into());
    h.state_mut().studio.band_file = Some(band.clone());
    h.run_steps(2);
    press(&mut h, tr("Analisar outra gravação"));
    let st = &h.state().studio;
    assert!(st.open && st.result.is_none() && st.path.is_none());
    assert!(st.lyrics.is_empty() && st.note.is_none(), "{:?}", st.lyrics);
    assert!(!band.exists(), "the recording without the voice is left in the temporary folder");
}

#[test]
fn chords_put_by_hand_survive_a_look_back_at_the_parts() {
    let mut h = app();
    h.state_mut().studio_example(false);
    h.run_steps(2);
    press(&mut h, tr("Criar a música"));
    let edited = h.state().studio.placing.clone().unwrap().replace("[G]", "[G7]");
    h.state_mut().studio.placing = Some(edited.clone());
    h.run_steps(2);
    press(&mut h, tr("Voltar"));
    press(&mut h, tr("Criar a música"));
    assert_eq!(h.state().studio.placing.as_ref(), Some(&edited));
    // a title put right meanwhile does not lose them
    press(&mut h, tr("Voltar"));
    h.state_mut().studio.title = "Outro nome".into();
    h.run_steps(2);
    press(&mut h, tr("Criar a música"));
    assert_eq!(h.state().studio.placing, Some(edited.replace("Exemplo", "Outro nome")));
    // the parts changed since: the chart is written again
    press(&mut h, tr("Voltar"));
    h.state_mut().studio.result.as_mut().unwrap().sections[1].part = Part::Bridge;
    h.run_steps(2);
    press(&mut h, tr("Criar a música"));
    assert!(h.state().studio.placing.as_ref().unwrap().contains(&format!("{}:", tr("Ponte"))));
}

#[test]
fn lyrics_pasted_from_a_chart_or_a_site_leave_no_marks() {
    let mut a = example();
    let heard = a.words.clone();
    use_lyrics(&mut a, &heard, "[Verse 1: Alguém & Outro]\nC        G\num dia eu vou cantar\n\n[Chorus]\n[Am]outra vez a [F]noite cai");
    let text = studio::chart(&a, "T", "", |p| format!("{p:?}"));
    assert_eq!(a.words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(), "um dia eu vou cantar outra vez a noite cai".split(' ').collect::<Vec<_>>(), "{text}");
    assert!(a.sections.iter().any(|s| s.part == Part::Chorus), "{text}");
}

#[test]
fn from_the_review_to_a_song_in_the_library() {
    let dir = std::env::temp_dir().join(format!("palco-studio-{}", crate::sync::new_uid()));
    std::fs::create_dir_all(&dir).unwrap();
    let wav = dir.join("Banda - Tema [Ao vivo].wav");
    engine::write_wav(&wav, &vec![0.1; 4410], &vec![0.1; 4410], 44_100).unwrap();
    let mut h = app();
    h.state_mut().files_dir = Some(dir.join("anexos"));
    let a = example();
    h.state_mut().open_studio(Some(wav.clone()));
    h.state_mut().studio_show(a);
    h.run_steps(2);
    press(&mut h, tr("Criar a música"));
    press(&mut h, tr("Está certo, criar a música"));
    let st = h.state();
    assert!(!st.studio.open);
    let s = st.current_song().unwrap();
    let p = crate::song::parse(&s.text);
    assert_eq!((p.meta.title.as_str(), p.meta.artist.as_str()), ("Tema [Ao vivo]", "Banda"), "{}", s.text);
    assert_eq!(p.sections(), [tr("Intro"), tr("Verso"), tr("Refrão")]);
    assert_eq!(s.files.len(), 1);
    assert!(wav.is_file(), "the person's own file stays");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_part_with_the_persons_own_name() {
    let mut h = app();
    h.state_mut().studio_example(false);
    h.run_steps(2);
    h.state_mut().studio.selection = Some((20.0, 40.0));
    h.state_mut().studio.new_part = "Rap [2]".into();
    h.run_steps(2);
    press(&mut h, tr("Marcar com este nome"));
    press(&mut h, tr("Criar a música"));
    let text = h.state().studio.placing.clone().unwrap();
    assert_eq!(crate::song::parse(&text).sections().last().map(String::as_str), Some("Rap (2)"), "{text}");
}

#[test]
fn the_space_bar_and_the_wave_play_the_recording() {
    let mut h = app();
    h.state_mut().studio_example(false);
    h.state_mut().studio.path = Some("/x/a.mp3".into());
    h.run_steps(2);
    let band = h.state().studio.band_at.unwrap();
    // 25 % along the wave of a 40 s song, below the parts and chords
    let p = pos2(band.left() + band.width() * 0.25, band.bottom() + 80.0);
    for pressed in [true, false] {
        h.input_mut().events.push(Event::PointerMoved(p));
        h.input_mut().events.push(Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        h.run_steps(1);
    }
    h.input_mut().events.push(Event::Key { key: Key::Space, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() });
    h.run_steps(2);
    let asked = &h.state().studio.asked_play;
    assert_eq!(asked.len(), 2, "{asked:?}");
    assert!((asked[0].unwrap() - 10.0).abs() < 0.2 && asked[1].is_none(), "{asked:?}");
}

#[test]
fn a_song_without_a_chorus_is_said_and_the_answers_about_one_are_followed() {
    let mut h = app();
    let mut a = example();
    a.sections[1].part = Part::Verse;
    a.sections[2].part = Part::Verse;
    h.state_mut().open_studio(None);
    h.state_mut().studio_show(a);
    h.run_steps(3);
    h.get_by_label_contains(tr("Não encontrei um refrão que se repita. Se houver, arraste com o rato sobre a onda nesse sítio e carregue em «Refrão»."));
    // one was found, and it is not the chorus
    h.state_mut().studio_show(Analysis { chorus_found: true, ..example() });
    h.run_steps(3);
    press(&mut h, tr("Não, vou marcá-lo eu"));
    assert!(h.state().studio.result.as_ref().unwrap().sections.iter().all(|s| s.part != Part::Chorus));
    h.get_by_label_contains(tr("Arraste com o rato sobre a onda, no sítio do refrão, e carregue em «Refrão»."));
    // it is
    h.state_mut().studio_show(Analysis { chorus_found: true, ..example() });
    h.run_steps(3);
    press(&mut h, tr("Sim, é o refrão"));
    assert!(h.state().studio.chorus_answered && h.state().studio.result.as_ref().unwrap().sections[2].part == Part::Chorus);
}

#[test]
fn the_recording_without_the_voice_goes_with_the_song() {
    let dir = std::env::temp_dir().join(format!("palco-studio-{}", crate::sync::new_uid()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = |n: &str| {
        engine::write_wav(&dir.join(n), &vec![0.1; 4410], &vec![0.1; 4410], 44_100).unwrap();
        dir.join(n)
    };
    let (wav, band) = (file("Tema.wav"), file("sem-voz.wav"));
    let mut h = app();
    h.state_mut().files_dir = Some(dir.join("anexos"));
    h.state_mut().open_studio(Some(wav));
    h.state_mut().studio_show(example());
    h.state_mut().studio.band_file = Some(band.clone());
    h.run_steps(2);
    press(&mut h, tr("Criar a música"));
    press(&mut h, tr("Está certo, criar a música"));
    let files = h.state().current_song().unwrap().files.clone();
    assert_eq!(files.len(), 2);
    assert!(!band.exists(), "the engine's temporary file is not left behind");
    std::fs::remove_dir_all(&dir).unwrap();
}

fn bottom(h: &H, label: &str) -> f32 {
    h.get_by_label(label).raw_bounds().map_or(f32::MAX, |b| b.y1 as f32)
}

/// A small window (the app goes down to 320 points): nothing is cut off at the
/// right, and what does not fit in height is reached by scrolling.
#[test]
fn every_screen_fits_a_small_window() {
    let mut h = app();
    let mut wrong = Vec::new();
    for (wide, high) in [(900.0, 600.0), (640.0, 480.0), (360.0, 780.0)] {
        h.set_size(vec2(wide, high));
        for screen in ["start", "file", "running", "review", "chords"] {
            let mut last = tr("Fechar");
            h.state_mut().studio = StudioState::default();
            let mut keep = None;
            match screen {
                "start" => h.state_mut().open_studio(None),
                "file" => h.state_mut().open_studio(Some("/x/Banda - Uma canção com um nome bastante comprido.mp3".into())),
                "running" => keep = Some(running(&mut h, "/x/a.mp3")),
                "review" => {
                    h.state_mut().studio_example(false);
                    h.state_mut().studio.selection = Some((8.0, 20.0));
                    last = tr("Criar a música");
                }
                _ => {
                    h.state_mut().studio_example(true);
                    last = tr("Está certo, criar a música");
                }
            }
            h.run_steps(3);
            let over = h.ctx.data(|d| d.get_temp::<f32>(Id::new("studio_over"))).unwrap();
            if over > 1.0 {
                wrong.push(format!("{screen} {wide}: {over:.0} points cut off"));
            }
            // the wheel, with the pointer below the wave (over it, the wheel zooms)
            h.input_mut().events.push(Event::PointerMoved(pos2(30.0, high - 22.0)));
            for _ in 0..12 {
                h.input_mut().events.push(Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, -60.0), modifiers: Default::default() });
                h.run_steps(4);
                if bottom(&h, last) <= high {
                    break;
                }
            }
            if bottom(&h, last) > high {
                wrong.push(format!("{screen} {wide}: \"{last}\" cannot be reached ({})", bottom(&h, last)));
            }
            drop(keep);
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// PALCO_SHOTS=folder: the Studio's screens as pictures, to look at.
#[test]
#[ignore]
fn pictures() {
    let dir = PathBuf::from(std::env::var("PALCO_SHOTS").unwrap());
    for (w, hgt) in [(1280.0, 800.0), (900.0, 600.0), (640.0, 480.0), (360.0, 780.0)] {
        let shot = |h: &mut H, n: &str| {
            h.run_steps(4);
            h.render().unwrap().save(dir.join(format!("studio-{w}-{n}.png"))).unwrap();
        };
        let launch = Launch { data_dir: None, export_dir: None, login_file: None, screenshot: Some("unused.png".into()), open: None, files: Vec::new(), unlocked: None };
        let mut h: H = Harness::builder().with_size(vec2(w, hgt)).wgpu().build_eframe(|cc| PalcoApp::new(cc, launch));
        h.state_mut().open_studio(None);
        shot(&mut h, "start");
        h.state_mut().open_studio(Some("/x/Banda - Uma canção com um nome bastante comprido.mp3".into()));
        h.state_mut().studio.error = Some("formato não reconhecido".into());
        shot(&mut h, "file");
        let keep = running(&mut h, "/x/a.mp3");
        h.state_mut().studio.progress = 0.4;
        shot(&mut h, "running");
        drop(keep);
        h.state_mut().studio.job = None;
        h.state_mut().studio_example(false);
        h.state_mut().studio.selection = Some((8.0, 20.0));
        shot(&mut h, "review");
        h.state_mut().studio.zoom = 4.0;
        shot(&mut h, "zoomed");
        h.state_mut().studio_example(true);
        shot(&mut h, "chords");
    }
}

#[test]
fn the_review_screen_corrects_tempo_key_and_meter_before_the_song() {
        let mut h = app();
        h.state_mut().studio_example(false);
        h.run_steps(3);
        let before = h.state().studio.result.clone().unwrap();
        assert_eq!((before.tempo, before.meter, before.key), (120.0, 4, (0, false)));
        press(&mut h, "×2");
        {
            let a = h.state().studio.result.as_ref().unwrap();
            assert_eq!(a.tempo, 240.0);
            assert_eq!(a.beats.len(), before.beats.len() * 2);
        }
        press(&mut h, "−1");
        assert_eq!(h.state().studio.result.as_ref().unwrap().tempo, 239.0);
        press(&mut h, "+1");
        assert_eq!(h.state().studio.result.as_ref().unwrap().tempo, 240.0);
        press(&mut h, tr("Relativa"));
        {
            let a = h.state().studio.result.as_ref().unwrap();
            assert_eq!(a.key, (9, true));
            assert_eq!(a.chords[0].root, before.chords[0].root);
        }
        press(&mut h, "3/4");
        let a = h.state().studio.result.as_ref().unwrap();
        assert_eq!(a.meter, 3);
        let text = studio::chart(a, "Exemplo", "", |p| tr(p.name()).to_string());
        assert!(text.contains("Key: Am") && text.contains("Tempo: 240") && text.contains("Time: 3/4"), "{text}");
}
