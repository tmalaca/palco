//! The choice between sharps and flats, for every chord, bass note and key shown.

use super::*;

/// A key on the keyboard, 0 to 11, as the person wants to read it.
pub(super) fn key_name(choice: Enharmonic, key: i32, minor: bool) -> &'static str {
    let flats = match choice {
        Enharmonic::Flat => true,
        Enharmonic::Sharp => false,
        Enharmonic::Auto => song::key_uses_flats(key, minor),
    };
    if flats { song::FLATS[key as usize] } else { song::SHARPS[key as usize] }
}

/// Sharps or flats: as written in the chart, only flats (D# -> Eb, D#m -> Ebm) or only
/// sharps (Eb -> D#), for every chord, bass note and key shown.
pub(super) fn sharps_flats(ui: &mut Ui, e: &mut Enharmonic, w: f32) {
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

#[cfg(test)]
mod tests {
    use crate::song::*;

    #[test]
    fn only_sharps_or_only_flats() {
        let flat = ChordOpts { shift: 0, flats: Some(true), style: ChordStyle::Alpha, key_root: None, lowercase_minor: 0, decoration: 0 };
        let sharp = ChordOpts { flats: Some(false), ..flat };
        let keep = ChordOpts { flats: None, ..flat };
        // major and minor, sevenths, bass notes
        assert_eq!(render_chord("D#", &flat), "Eb");
        assert_eq!(render_chord("D#m", &flat), "Ebm");
        assert_eq!(render_chord("C#m7", &flat), "Dbm7");
        assert_eq!(render_chord("F#/A#", &flat), "Gb/Bb");
        assert_eq!(render_chord("G", &flat), "G");
        assert_eq!(render_chord("Eb", &sharp), "D#");
        assert_eq!(render_chord("Bbm", &sharp), "A#m");
        assert_eq!(render_chord("Abmaj7/C", &sharp), "G#maj7/C");
        assert_eq!(render_chord("Gb/Bb", &sharp), "F#/A#");
        // notes without a black key of their own
        assert_eq!(render_chord("E#", &flat), "F");
        assert_eq!(render_chord("Cb", &sharp), "B");
        // as written
        assert_eq!(render_chord("D#m", &keep), "D#m");
        assert_eq!(render_chord("Ebm", &keep), "Ebm");
        // in Dó Ré Mi
        let sol = ChordOpts { style: ChordStyle::Solfege, ..flat };
        assert_eq!(render_chord("D#m", &sol), "Mibm");
        // the key too
        assert_eq!(transpose_key("D#m", 0, Enharmonic::Flat), "Ebm");
        assert_eq!(transpose_key("Eb", 0, Enharmonic::Sharp), "D#");
        assert_eq!(transpose_key("Eb", 0, Enharmonic::Auto), "Eb");
    }
}
