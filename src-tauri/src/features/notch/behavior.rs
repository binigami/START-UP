//! Analytic hit testing only: these calculations never clip or paint the HWND.
//! Window geometry is in signed physical screen pixels; layout is in CSS pixels.
use serde::Deserialize;

pub const CANVAS_W: f64 = 520.;
const CANVAS_H: f64 = 190.;

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct NotchBox {
    pub w: f64,
    pub h: f64,
    pub e: f64,
    pub r: f64,
}

impl NotchBox {
    pub const IDLE: Self = Self {
        w: 150.,
        h: 32.,
        e: 10.,
        r: 15.,
    };

    pub fn valid(self) -> bool {
        [self.w, self.h, self.e, self.r]
            .iter()
            .all(|v| v.is_finite())
            && self.w > 0.
            && self.w <= CANVAS_W
            && self.h > 0.
            && self.h <= CANVAS_H
            && self.e >= 0.
            && self.e <= self.h
            && self.w + 2. * self.e <= CANVAS_W
            && self.r >= 0.
            && self.r <= self.h
            && self.r <= self.w / 2.
    }

    /// The fixed frameless window's physical width also measures the current
    /// CSS-to-device scale (e.g. 780/520 at 150%). Test pixel centers, not shadows.
    pub fn contains(self, rect: [i32; 4], cursor: [i32; 2]) -> bool {
        let [l, t, right, bottom] = rect;
        let [cx, cy] = cursor;
        if cx < l || cx >= right || cy < t || cy >= bottom {
            return false;
        }
        let scale = (f64::from(right) - f64::from(l)) / CANVAS_W;
        let x = ((f64::from(cx) - f64::from(l) + 0.5) / scale - CANVAS_W / 2.).abs();
        let y = (f64::from(cy) - f64::from(t) + 0.5) / scale;
        let half = self.w / 2.;
        if y >= self.h {
            return false;
        }
        if x > half {
            // CSS ::before/::after: square minus a circle around the outer lower corner.
            if x >= half + self.e || y >= self.e {
                return false;
            }
            let a = half + self.e - x;
            let b = self.e - y;
            return a * a + b * b >= self.e * self.e;
        }
        // Body's two lower quarter-circles; the top edge is square.
        let a = (x - (half - self.r)).max(0.);
        let b = (y - (self.h - self.r)).max(0.);
        a * a + b * b <= self.r * self.r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXPANDED: NotchBox = NotchBox {
        w: 420.,
        h: 140.,
        e: 22.,
        r: 32.,
    };

    #[test]
    fn idle_and_expanded_shapes_at_all_requested_dpis_and_origins() {
        for scale in [1., 1.25, 1.5] {
            for (left, top) in [(0, 0), (-2250, -215), (1920, 120)] {
                let rect = [
                    left,
                    top,
                    left + (CANVAS_W * scale) as i32,
                    top + (CANVAS_H * scale) as i32,
                ];
                let hit = |s: NotchBox, x: f64, y: f64| {
                    s.contains(
                        rect,
                        [
                            left + (x * scale).floor() as i32,
                            top + (y * scale).floor() as i32,
                        ],
                    )
                };
                let idle = NotchBox::IDLE;
                // Body, below, left/right, transparent ear cutouts, real ears.
                for (x, y, expected) in [
                    (260., 20., true),
                    (260., 32., false),
                    (174., 0., false),
                    (346., 5., false),
                    (182., 0., true),
                    (337., 0., true),
                    (178., 8., false),
                    (341., 8., false),
                    (185., 31., false),
                    (334., 31., false),
                    (201., 30., true),
                    (318., 29., true),
                    (260., 50., false),
                ] {
                    assert_eq!(hit(idle, x, y), expected, "idle {scale} ({x}, {y})");
                }
                for (x, y, expected) in [
                    (260., 100., true),
                    (45., 0., true),
                    (474., 0., true),
                    (35., 18., false),
                    (486., 18., false),
                    (50., 138., false),
                    (469., 138., false),
                    (84., 138., true),
                    (435., 138., true),
                    (260., 142., false),
                ] {
                    assert_eq!(hit(EXPANDED, x, y), expected, "expanded {scale} ({x}, {y})");
                }
                assert!(!idle.contains(rect, [left - 1, top]));
                assert!(!idle.contains(rect, [left + 260, top - 1]));
            }
        }
    }

    #[test]
    fn intermediate_spring_footprint_and_validation() {
        let part = NotchBox {
            w: 270.,
            h: 80.,
            e: 15.,
            r: 20.,
        };
        let rect = [0, 0, 520, 190];
        assert!(part.valid() && part.contains(rect, [145, 60]));
        assert!(!NotchBox::IDLE.contains(rect, [145, 60]));
        assert!(!part.contains(rect, [80, 110]) && EXPANDED.contains(rect, [80, 110]));
        assert!(NotchBox {
            w: 430.,
            h: 145.,
            e: 22.5,
            ..EXPANDED
        }
        .valid());
        assert!(NotchBox {
            w: 140.,
            h: 28.,
            e: 9.5,
            ..NotchBox::IDLE
        }
        .valid());
        assert!(!NotchBox {
            w: f64::NAN,
            ..part
        }
        .valid());
        assert!(!NotchBox { e: 500., ..part }.valid());
    }
}
