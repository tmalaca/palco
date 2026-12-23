//! The colour of a song's light, worked out from its key: neighbours on the circle of
//! fifths (songs that follow each other easily) get neighbouring colours.

use crate::song::key_root;

pub type Rgb = [u8; 3];

/// One colour per major key, going up in fifths from C.
const GELS: [Rgb; 12] = [
    [255, 179, 64],  // C
    [222, 200, 76],  // G
    [150, 206, 96],  // D
    [84, 206, 142],  // A
    [60, 204, 192],  // E
    [78, 186, 238],  // B
    [116, 158, 252], // F♯
    [152, 140, 252], // D♭
    [190, 130, 244], // A♭
    [232, 122, 212], // E♭
    [250, 124, 160], // B♭
    [255, 142, 106], // F
];

/// The light of a key; a minor key shares its relative major's, and a song without a key
/// gets a neutral one.
pub fn gel(key: Option<&str>) -> Rgb {
    match key.and_then(key_root) {
        Some((root, minor)) => {
            let major = root + if minor { 3 } else { 0 };
            GELS[(major * 7).rem_euclid(12) as usize]
        }
        None => [176, 170, 190],
    }
}

/// The same light as ink, dark enough to read on the light page.
pub fn ink(c: Rgb) -> Rgb {
    c.map(|v| (v as f32 * 0.46) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(c: Rgb) -> f32 {
        let l = c.map(|v| {
            let v = v as f32 / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        });
        0.2126 * l[0] + 0.7152 * l[1] + 0.0722 * l[2]
    }

    fn contrast(a: Rgb, b: Rgb) -> f32 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn a_minor_key_shares_the_light_of_its_relative_major() {
        assert_eq!(gel(Some("Am")), gel(Some("C")));
        assert_eq!(gel(Some("Em")), gel(Some("G")));
        assert_eq!(gel(Some("F#")), gel(Some("Gb")));
    }

    #[test]
    fn every_key_has_its_own_light_and_none_is_neutral() {
        let keys = ["C", "G", "D", "A", "E", "B", "F#", "Db", "Ab", "Eb", "Bb", "F"];
        for (i, a) in keys.iter().enumerate() {
            assert_eq!(gel(Some(a)), GELS[i], "{a} is {i} fifths up");
        }
        assert!(!GELS.contains(&gel(None)));
        assert_eq!(gel(Some("???")), gel(None));
    }

    #[test]
    fn every_light_can_be_read_on_both_pages() {
        for c in GELS.into_iter().chain([gel(None)]) {
            assert!(contrast(c, [23, 22, 28]) >= 4.5, "{c:?} on the dark page");
            assert!(contrast(ink(c), [244, 244, 247]) >= 4.5, "{c:?} on the light page: {}", contrast(ink(c), [244, 244, 247]));
        }
    }
}
