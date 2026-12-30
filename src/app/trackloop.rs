//! A–B loop of the backing track on screen: which track its points belong to,
//! and when the last wrap asked the player to go back.

#[derive(Default)]
pub(crate) struct TrackLoop {
    path: Option<String>,
    points: crate::looptrack::LoopPoints,
    last_wrap: f64,
}

impl TrackLoop {
    pub(super) fn clear(&mut self) {
        self.path = None;
        self.points.clear();
        self.last_wrap = 0.0;
    }

    fn adopt(&mut self, path: &str) {
        if self.path.as_deref() != Some(path) {
            self.path = Some(path.to_string());
            self.points.clear();
            self.last_wrap = 0.0;
        }
    }

    pub(super) fn region(&self, path: &str) -> Option<(f32, f32)> {
        if self.path.as_deref() != Some(path) {
            return None;
        }
        self.points.region()
    }

    pub(super) fn a(&self, path: &str) -> Option<f32> {
        if self.path.as_deref() != Some(path) {
            return None;
        }
        self.points.a
    }

    pub(super) fn mark_a(&mut self, path: &str, pos: f32) {
        self.adopt(path);
        self.points.mark_a(pos);
    }

    pub(super) fn mark_b(&mut self, path: &str, pos: f32) -> bool {
        self.adopt(path);
        self.points.mark_b(pos)
    }

    pub(super) fn clear_points(&mut self) {
        self.points.clear();
        self.last_wrap = 0.0;
    }

    pub(super) fn wrap_to(&mut self, path: &str, pos: f32, now: f64) -> Option<f32> {
        if self.path.as_deref() != Some(path) || now - self.last_wrap < 0.3 {
            return None;
        }
        let to = self.points.wrap_to(pos)?;
        self.last_wrap = now;
        Some(to)
    }
}
