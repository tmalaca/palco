//! A–B loop points of a backing track: pure rules, no sound or screen.

/// At least this many seconds between A and B, so a loop is a real stretch.
pub const MIN_LEN: f32 = 0.2;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LoopPoints {
    pub a: Option<f32>,
    pub b: Option<f32>,
}

impl LoopPoints {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Marks A at `pos`, dropping B if it would no longer be after A.
    pub fn mark_a(&mut self, pos: f32) {
        let pos = pos.max(0.0);
        self.a = Some(pos);
        if self.b.is_some_and(|b| b <= pos + MIN_LEN) {
            self.b = None;
        }
    }

    /// Marks B at `pos`, only when A exists and B is far enough after it.
    pub fn mark_b(&mut self, pos: f32) -> bool {
        let Some(a) = self.a else { return false };
        if pos > a + MIN_LEN {
            self.b = Some(pos);
            true
        } else {
            false
        }
    }

    /// The loop in use: A and B, with B far enough after A.
    pub fn region(&self) -> Option<(f32, f32)> {
        match (self.a, self.b) {
            (Some(a), Some(b)) if b > a + MIN_LEN => Some((a, b)),
            _ => None,
        }
    }

    /// Where playback should go when it has reached B.
    pub fn wrap_to(&self, pos: f32) -> Option<f32> {
        self.region().filter(|(_, b)| pos >= *b).map(|(a, _)| a)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marking_a_and_b_gives_a_loop_only_when_b_comes_after_a() {
        let mut p = LoopPoints::default();
        assert!(!p.mark_b(6.0), "there is no A yet");
        p.mark_a(2.0);
        assert!(!p.mark_b(2.1), "too close to A");
        assert!(p.mark_b(6.0));
        assert_eq!(p.region(), Some((2.0, 6.0)));
        assert_eq!(p.wrap_to(5.9), None);
        assert_eq!(p.wrap_to(6.0), Some(2.0));
        assert_eq!(p.wrap_to(7.5), Some(2.0));
    }

    #[test]
    fn moving_a_past_b_clears_b() {
        let mut p = LoopPoints { a: Some(2.0), b: Some(6.0) };
        p.mark_a(6.0);
        assert_eq!((p.a, p.b, p.region()), (Some(6.0), None, None));
        p.mark_b(8.0);
        p.mark_a(1.0);
        assert_eq!(p.region(), Some((1.0, 8.0)), "B still after the new A");
        p.clear();
        assert_eq!(p, LoopPoints::default());
    }

    #[test]
    fn negative_positions_become_zero() {
        let mut p = LoopPoints::default();
        p.mark_a(-3.0);
        assert_eq!(p.a, Some(0.0));
        assert!(p.mark_b(1.0));
    }
}
