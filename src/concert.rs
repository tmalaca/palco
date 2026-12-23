//! Concert preparation, song search and the local editor journal.
use crate::library::Library;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Revision {
    pub uid: String,
    pub text: String,
    pub at: u64,
}

impl Library {
    pub fn next_concert(&self, today: &str) -> Option<usize> {
        self.sets
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                !s.folder && !s.songs.is_empty() && s.date.as_str() >= today && chrono::NaiveDate::parse_from_str(&s.date, "%Y-%m-%d").is_ok()
            })
            .min_by_key(|(_, s)| (&s.date, !s.pinned))
            .map(|(i, _)| i)
    }
    pub(crate) fn remember_edit(&mut self, i: usize) {
        let s = &self.songs[i];
        if s.uid.is_empty() || s.text.len() > 2 << 20 {
            return;
        }
        self.revisions.insert(
            0,
            Revision {
                uid: s.uid.clone(),
                text: s.text.clone(),
                at: crate::library::unix_now(),
            },
        );
        let mut count = 0;
        let mut bytes = 0;
        self.revisions.retain(|r| {
            if r.uid == s.uid {
                count += 1;
                if count > 10 {
                    return false;
                }
            }
            bytes += r.text.len() + r.uid.len() + 32;
            bytes <= 8 << 20
        });
    }
}

fn fold(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'ç' => 'c',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ñ' => 'n',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            _ => c,
        })
        .collect()
}
pub fn matches_song(text: &str, query: &str) -> bool {
    if query.trim().is_empty() {
        return true;
    }
    let body = fold(text);
    let lyrics = if body.contains('[') {
        fold(&crate::song::to_plain_lyrics(text))
    } else {
        String::new()
    };
    fold(query).split_whitespace().all(|word| {
        if let Some(key) = word.strip_prefix('#') {
            return crate::song::parse(text).meta.key.is_some_and(|k| k.eq_ignore_ascii_case(key));
        }
        body.contains(word) || lyrics.contains(word)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn upcoming_skips_past_dates_and_folders() {
        let mut l = Library::default();
        let song = l.add_song("Uma\n".into());
        for date in ["2026-01-01", "2027-01-02", "2027-01-01", "2026-12-25"] {
            let i = l.push_set(date, date == "2026-12-25", vec![song]);
            l.sets[i].date = date.into();
        }
        assert_eq!(l.next_concert("2026-12-24"), Some(2));
        assert_eq!(l.next_concert("2027-02-01"), None);
    }
    #[test]
    fn editor_history_is_local_bounded_and_reversible() {
        let mut l = Library::default();
        let id = l.add_song("A".into());
        let uid = l.song(id).unwrap().uid.clone();
        for n in 0..15 {
            let base = l.song(id).unwrap().text.clone();
            l.save_edit(id, &uid, &base, n.to_string());
        }
        assert_eq!(l.revisions.len(), 10);
        assert_eq!(l.revisions[0].text, "13");
        assert!(l.without_secrets().revisions.is_empty());
        let old = l.revisions[0].text.clone();
        l.save_edit(id, &uid, "14", old);
        assert_eq!(l.revisions[0].text, "14");
    }
    #[test]
    fn search_combines_accents_key_and_chords() {
        let s = "Canção\nInês\nKey: G\n\n[Am]Outra [G]vez";
        assert!(matches_song(s, "ines cancao #g [am] vez"));
        assert!(!matches_song(s, "#a"));
        assert!(!matches_song(s, "[a]"));
    }
}
