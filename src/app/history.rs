//! Undo and redo: the earlier states of what is being edited. Changes that
//! follow each other closely in one go (typing, one drag) are one step.

use eframe::egui::{self, vec2, Color32, Key, Modifiers, Ui};

/// How many steps are kept.
const KEEP: usize = 200;

pub(crate) struct History<T> {
    past: Vec<T>,
    future: Vec<T>,
    /// when the last change was kept, and what kind of change it was
    last: f64,
    group: Option<&'static str>,
}

impl<T> Default for History<T> {
    fn default() -> Self {
        Self { past: Vec::new(), future: Vec::new(), last: f64::MIN, group: None }
    }
}

impl<T: Clone + PartialEq> History<T> {
    /// `before` was the state before a change made at `now`. With a `group`
    /// ("typing"), a change less than a second after one of the same
    /// group joins it instead of being a step of its own.
    pub(crate) fn changed(&mut self, before: T, now: f64, group: Option<&'static str>) {
        let joins = group.is_some() && group == self.group && now - self.last < 1.0 && !self.past.is_empty();
        if !joins {
            self.past.push(before);
            if self.past.len() > KEEP {
                self.past.remove(0);
            }
        }
        self.future.clear();
        self.last = now;
        self.group = group;
    }

    /// Compare with the state at the start of the frame and keep a step if it changed.
    pub(crate) fn watch(&mut self, before: &T, now_value: &T, now: f64, group: Option<&'static str>) {
        if before != now_value {
            self.changed(before.clone(), now, group);
        }
    }

    pub(crate) fn undo(&mut self, cur: &mut T) -> bool {
        let Some(p) = self.past.pop() else { return false };
        self.future.push(std::mem::replace(cur, p));
        self.group = None;
        true
    }

    pub(crate) fn redo(&mut self, cur: &mut T) -> bool {
        let Some(f) = self.future.pop() else { return false };
        self.past.push(std::mem::replace(cur, f));
        self.group = None;
        true
    }

    pub(crate) fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub(crate) fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    /// The two buttons and the usual keys (Ctrl+Z; Ctrl+Y or Ctrl+Shift+Z;
    /// ⌘ on a Mac). Call before the text fields are drawn, so they do not
    /// take the keys themselves; without `keys` they are left for the text box
    /// being typed in. Gives true when `cur` was changed.
    pub(crate) fn buttons(&mut self, ui: &mut Ui, cur: &mut T, keys: bool) -> bool {
        let (key_redo, key_undo) = ui.input_mut(|i| {
            if !keys {
                return (false, false);
            }
            let redo = i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || i.consume_key(Modifiers::COMMAND, Key::Y);
            (redo, i.consume_key(Modifiers::COMMAND, Key::Z))
        });
        let mut done = false;
        let tip_undo = crate::tf!("Anular ({k})", k = shortcut("Z"));
        let tip_redo = crate::tf!("Refazer ({k})", k = shortcut("Y"));
        if (icon_button(ui, crate::widgets::Icon::Undo, &tip_undo, self.can_undo()) || key_undo) && self.undo(cur) {
            done = true;
        }
        if (icon_button(ui, crate::widgets::Icon::Redo, &tip_redo, self.can_redo()) || key_redo) && self.redo(cur) {
            done = true;
        }
        done
    }
}

fn shortcut(k: &str) -> String {
    if cfg!(target_os = "macos") { format!("⌘{k}") } else { format!("Ctrl+{k}") }
}

fn icon_button(ui: &mut Ui, icon: crate::widgets::Icon, tip: &str, enabled: bool) -> bool {
    let b = ui.add_enabled(enabled, egui::Button::new("").min_size(vec2(40.0, 32.0))).on_hover_text(tip).on_disabled_hover_text(tip);
    let col = if enabled { Color32::WHITE } else { Color32::from_gray(110) };
    crate::widgets::draw_icon(ui.painter(), icon, b.rect.center(), col);
    b.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_and_redo_walk_back_and_forth() {
        let mut h = History::default();
        let mut v = String::from("a");
        h.changed(v.clone(), 0.0, None);
        v = "ab".into();
        h.changed(v.clone(), 5.0, None);
        v = "abc".into();
        assert!(h.undo(&mut v));
        assert_eq!(v, "ab");
        assert!(h.undo(&mut v));
        assert_eq!(v, "a");
        assert!(!h.undo(&mut v));
        assert!(h.redo(&mut v));
        assert_eq!(v, "ab");
        // a new change forgets what could be redone
        h.changed(v.clone(), 9.0, None);
        v = "abX".into();
        assert!(!h.can_redo());
        assert!(h.undo(&mut v));
        assert_eq!(v, "ab");
    }

    #[test]
    fn typing_in_one_go_is_one_step() {
        let mut h = History::default();
        let mut v = String::new();
        for (k, c) in "hello".chars().enumerate() {
            let before = v.clone();
            v.push(c);
            h.watch(&before, &v, k as f64 * 0.2, Some("typing"));
        }
        // a pause, then more
        let before = v.clone();
        v.push('!');
        h.watch(&before, &v, 5.0, Some("typing"));
        assert!(h.undo(&mut v));
        assert_eq!(v, "hello");
        assert!(h.undo(&mut v));
        assert_eq!(v, "");
    }
}
