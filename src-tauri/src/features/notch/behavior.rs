//! Single source of truth for notch geometry and motion.
//!
//! Fixed transparent canvas (`CANVAS_W x CANVAS_H`) is sized once at startup so
//! WebView2 never resizes or flickers on hover. Win32 `SetWindowRgn` clips the
//! hit-test/click-through region to the active pill box (`idle` or `expanded`).

/// Fixed OS window dimensions in logical (CSS) px.
pub const CANVAS_W: f64 = 520.0;
pub const CANVAS_H: f64 = 190.0;

/// A notch visual state.
pub struct NotchBox {
    /// Island width in CSS px.
    pub w: f64,
    /// Island height in CSS px.
    pub h: f64,
    /// Ear depth on each side, CSS px.
    pub e: f64,
    /// Bottom corner radius in CSS px.
    pub r: f64,
}

impl NotchBox {
    /// Resolve a state name to its box. Unknown names fall back to `idle`.
    pub fn for_state(state: &str) -> Option<NotchBox> {
        match state {
            "expanded" => Some(NotchBox { w: 420., h: 140., e: 22., r: 32. }),
            _ => Some(NotchBox { w: 150., h: 32., e: 10., r: 15. }),
        }
    }

    /// Region rectangle `(left, top, right, bottom)` in logical px inside the fixed canvas,
    /// including both concave ears and generous shadow/spring-overshoot margin (matching Demo).
    pub fn region_rect(&self) -> (f64, f64, f64, f64) {
        let total_w = self.w + 2.0 * self.e + 16.0;
        let pad_b = if self.h > 50.0 { 36.0 } else { 10.0 };
        let left = ((CANVAS_W - total_w) * 0.5).max(0.0);
        let right = (left + total_w).min(CANVAS_W);
        let bottom = (self.h + pad_b).min(CANVAS_H);
        (left, 0.0, right, bottom)
    }
}
