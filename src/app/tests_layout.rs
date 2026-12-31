//! Every panel fits the narrowest phone, in every language.

use super::*;

#[test]
fn no_panel_is_wider_than_a_narrow_phone() {
    let panels: Vec<(Panel, usize)> = [
        Panel::Share, Panel::Video, Panel::Playback, Panel::Pedals, Panel::Utilities, Panel::Annotations, Panel::Attachments, Panel::Organizer,
        Panel::Messages, Panel::Editor, Panel::Import, Panel::LyricsOnly, Panel::About, Panel::Tuner, Panel::Diagrams, Panel::Tones, Panel::Trash,
        Panel::History, Panel::Flow, Panel::Restore, Panel::WebImport, Panel::Band, Panel::Midi, Panel::Cloud, Panel::Sync, Panel::Replace,
        Panel::Usage, Panel::Profiles, Panel::Manual,
    ]
    .into_iter()
    .map(|p| (p, 0))
    .chain((0..4).map(|tab| (Panel::Style, tab)))
    .collect();
    let mut over = Vec::new();
    for language in 0..crate::i18n::LANGUAGES.len() {
        let mut h = tests::app();
        h.set_size(vec2(360.0, 640.0));
        h.state_mut().lib.settings.language = language;
        crate::i18n::set_language(language);
        let song = h.state().current.unwrap();
        h.state_mut().lib.song_mut(song).unwrap().urls.push("https://example.org/uma/morada/muito/comprida/de/uma/gravacao".into());
        h.state_mut().lib.save_profile("Guitarra elétrica e voz de apoio");
        let id = h.state_mut().lib.add_song("Uma canção apagada com um título comprido\nUm artista\n".into());
        h.state_mut().lib.delete_song(id);
        for &(panel, tab) in &panels {
            h.state_mut().style_tab = tab;
            if panel == Panel::Editor {
                h.state_mut().begin_edit(Some(song));
            }
            h.state_mut().panel = Some(panel);
            h.run_steps(3);
            let by = h.ctx.data(|d| d.get_temp::<f32>(Id::new("modal_over"))).unwrap();
            // the scroll area cuts 3 points outside its edge
            if by > 3.5 {
                over.push(format!("{panel:?}/{tab} in {} by {by:.0}", crate::i18n::LANGUAGES[language]));
            }
        }
    }
    crate::i18n::set_language(crate::i18n::ENGLISH);
    assert!(over.is_empty(), "cut off at the right:\n{}", over.join("\n"));
}
