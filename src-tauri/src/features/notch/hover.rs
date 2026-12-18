//! Native dwell is independent of WebView mouseenter/mouseleave.
use crate::settings::ClickMode;
use std::time::{Duration, Instant};
#[derive(Default)]
pub struct Hover {
    entered: Option<Instant>,
}
impl Hover {
    pub fn reset(&mut self) {
        self.entered = None
    }
    pub fn sample(
        &mut self,
        mode: ClickMode,
        delay: u32,
        hover_target: bool, // visible surface OR the slim trigger/entry bridge
        painted: bool,      // visible surface only; a trigger is never a click target
        expanded: bool,
        now: Instant,
    ) -> (bool, bool) {
        if !hover_target || mode == ClickMode::PassthroughLocked {
            self.reset();
            return (false, true);
        }
        let entered = *self.entered.get_or_insert(now);
        (
            expanded || now.duration_since(entered) >= Duration::from_millis(delay.into()),
            !painted || (mode == ClickMode::PassthroughHover && !expanded),
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dwell_cancellation_and_modes() {
        let mut h = Hover::default();
        let t = Instant::now();
        let at = |d| t + Duration::from_millis(d);
        use ClickMode::*;
        assert_eq!(
            h.sample(PassthroughHover, 400, true, true, false, t),
            (false, true)
        );
        h.sample(PassthroughHover, 400, false, false, false, at(390));
        assert_eq!(
            h.sample(PassthroughHover, 400, true, true, false, at(400)),
            (false, true)
        );
        assert_eq!(
            h.sample(PassthroughHover, 400, true, true, false, at(800)),
            (true, true)
        );
        assert_eq!(
            h.sample(PassthroughHover, 400, true, true, true, at(801)),
            (true, false)
        );
        assert_eq!(
            h.sample(PassthroughLocked, 0, true, true, true, at(802)),
            (false, true)
        );
        assert_eq!(
            h.sample(Interactive, 0, true, true, false, at(803)),
            (true, false)
        );
    }
}
