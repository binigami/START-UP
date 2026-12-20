//! The transparent HWND stays rectangular; only the painted silhouettes take input.
//! Coordinates here are CSS units local to the WebView (converted from signed physical pixels).
use serde::Deserialize;
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Outline {
    #[default]
    Rounded,
    Circle,
    Squircle,
}
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Region {
    #[serde(default)]
    pub shape: Outline,
    #[serde(default)]
    pub angle: f64,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub r: f64,
    #[serde(default)]
    pub top_radius: f64,
    #[serde(default)]
    pub ears: f64,
}
impl Region {
    pub fn valid(self) -> bool {
        [
            self.x,
            self.y,
            self.w,
            self.h,
            self.r,
            self.top_radius,
            self.ears,
            self.angle,
        ]
        .iter()
        .all(|v| v.is_finite() && v.abs() <= 2048.)
            && self.w > 0.
            && self.h > 0.
            && self.r >= 0.
            && self.top_radius >= 0.
            && self.ears >= 0.
    }
    pub fn hit(self, x: f64, y: f64) -> bool {
        let dy = y - self.y;
        let half = self.w / 2.;
        if matches!(self.shape, Outline::Circle | Outline::Squircle) {
            let dx = x - self.x - half;
            let dy = dy - self.h * 0.5;
            let (sin, cos) = self.angle.sin_cos();
            let u = (cos * dx + sin * dy) / half;
            let v = (-sin * dx + cos * dy) / (self.h * 0.5);
            return if self.shape == Outline::Squircle {
                u.powi(4) + v.powi(4) <= 1.
            } else {
                u * u + v * v <= 1.
            };
        }
        if dy < 0. || dy >= self.h {
            return false;
        }
        let dx = (x - self.x - half).abs();
        if dx > half {
            let e = self.ears;
            return e > 0.
                && dy < e
                && dx < half + e
                && (half + e - dx).powi(2) + (e - dy).powi(2) >= e * e;
        }
        // CSS normalizes all corner radii by one proportional factor when
        // opposing arcs overlap. A notch with square top corners can use the
        // entire height for its lower arcs (unlike a full capsule).
        let sum = self.r + self.top_radius;
        let factor = (self.h / sum)
            .min(half / self.r)
            .min(half / self.top_radius)
            .min(1.);
        let top = self.top_radius * factor;
        let bottom = self.r * factor;
        let (rad, v) = if dy < top {
            (top, top - dy)
        } else if self.h - dy < bottom {
            (bottom, dy - self.h + bottom)
        } else {
            return true;
        };
        let u = (dx - (half - rad)).max(0.);
        u * u + v * v <= rad * rad
    }
}
/// A held but stationary click in passthrough mode is not an Explorer drag.
/// Wait for actual travel (in logical pixels) or a native OLE drag event.
#[cfg(any(windows, test))]
#[derive(Default)]
pub struct DragIntent {
    origin: Option<[i32; 2]>,
    moved: bool,
}
#[cfg(any(windows, test))]
impl DragIntent {
    pub fn sample(&mut self, down: bool, cursor: Option<[i32; 2]>, scale: f64) -> bool {
        if !down {
            *self = Self::default();
            return false;
        }
        if let Some(p) = cursor {
            let from = self.origin.get_or_insert(p);
            let dx = f64::from(p[0]) - f64::from(from[0]);
            let dy = f64::from(p[1]) - f64::from(from[1]);
            self.moved |= dx.abs().max(dy.abs()) >= 4.0 * scale;
        }
        self.moved
    }
}

/// Wry reports a physical client point; its caller converts to these CSS
/// units once. Blank stage corners must not create real file-drop tickets.
pub fn drop_hit([x, y]: [f64; 2], size: [f64; 2], regions: &[Region]) -> bool {
    (0.0..size[0]).contains(&x)
        && (0.0..size[1]).contains(&y)
        && regions.iter().any(|r| r.hit(x, y))
}

#[cfg(any(windows, test))]
pub fn local(cursor: [i32; 2], origin: [i32; 2], scale: f64) -> [f64; 2] {
    [
        (f64::from(cursor[0]) - f64::from(origin[0]) + 0.5) / scale,
        (f64::from(cursor[1]) - f64::from(origin[1]) + 0.5) / scale,
    ]
}
/// Hover is sensed globally; click capture is restricted to painted HWND pixels.
/// The trigger can sit outside the native rectangle of a detached Custom Island.
#[cfg(any(windows, test))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hits {
    pub painted: bool,     // first region: live bar or dock
    pub any_painted: bool, // includes the currently visible context menu
    pub band: bool,        // never grants the HWND permission to take a click
}
#[cfg(any(windows, test))]
pub const TRIGGER_HEIGHT: f64 = 18.0;
#[cfg(any(windows, test))]
pub const TRIGGER_SIDE: f64 = 24.0;
#[cfg(any(windows, test))]
pub fn classify(
    cursor: [i32; 2],
    hwnd: [i32; 4],
    viewport_width: f64,
    screen: super::positioning::Screen,
    regions: &[Region],
    trigger: Option<Region>,
) -> Hits {
    let [l, t, r, b] = hwnd;
    if r <= l
        || b <= t
        || !viewport_width.is_finite()
        || viewport_width <= 0.0
        || !screen.scale.is_finite()
        || screen.scale <= 0.0
    {
        return Hits::default();
    }
    let scale = (f64::from(r) - f64::from(l)) / viewport_width;
    let [x, y] = local(cursor, [l, t], scale);
    let in_hwnd = cursor[0] >= l && cursor[0] < r && cursor[1] >= t && cursor[1] < b;
    let painted = in_hwnd && regions.first().is_some_and(|v| v.hit(x, y));
    let any_painted = painted || (in_hwnd && regions.iter().skip(1).any(|v| v.hit(x, y)));
    let sx = i64::from(cursor[0]) - i64::from(screen.x);
    let sy = i64::from(cursor[1]) - i64::from(screen.y);
    let in_screen =
        (0..i64::from(screen.w)).contains(&sx) && (0..i64::from(screen.h)).contains(&sy);
    // Use the pixel center for shapes, but the cursor's actual screen-coordinate
    // point for the band. Both exact boundaries y=0 and y=18*DPI are included.
    let band = trigger.is_some_and(|v| {
        let rel_x = (f64::from(cursor[0]) - f64::from(l)) / scale;
        in_screen
            && sy as f64 <= TRIGGER_HEIGHT * screen.scale
            && (v.x - TRIGGER_SIDE..=v.x + v.w + TRIGGER_SIDE).contains(&rel_x)
    });
    Hits {
        painted,
        any_painted,
        band,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn strip() -> Region {
        Region {
            x: 100.,
            y: 0.,
            w: 86.,
            h: 2.,
            r: 1.,
            top_radius: 1.,
            ears: 0.,
            shape: Outline::Rounded,
            angle: 0.,
        }
    }
    #[test]
    fn stationary_passthrough_click_is_not_a_file_drag_at_any_supported_dpi() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let mut intent = DragIntent::default();
            let at = [-800, -70];
            assert!(!intent.sample(true, Some(at), scale));
            assert!(!intent.sample(true, None, scale));
            assert!(!intent.sample(true, Some([at[0] + 1, at[1]]), scale));
            assert!(intent.sample(true, Some([at[0] - (4.0 * scale) as i32, at[1]]), scale));
            assert!(intent.sample(true, Some(at), scale));
            assert!(!intent.sample(false, Some(at), scale));
            assert!(!intent.sample(true, Some(at), scale));
        }
    }

    #[test]
    fn drag_and_click_follow_only_the_current_orb_and_rotating_wheel() {
        let orb = Region {
            x: 210.,
            y: 120.,
            w: 40.,
            h: 40.,
            shape: Outline::Circle,
            ..strip()
        };
        let wheel = Region {
            x: 40.,
            y: 40.,
            w: 100.,
            h: 100.,
            shape: Outline::Squircle,
            ..strip()
        };
        let size = [320., 300.];
        assert!(drop_hit([230., 140.], size, &[orb, wheel]));
        assert!(drop_hit([130., 130.], size, &[orb, wheel]));
        assert!(!drop_hit(
            [130., 130.],
            size,
            &[
                orb,
                Region {
                    angle: std::f64::consts::FRAC_PI_4,
                    ..wheel
                }
            ]
        ));
        assert!(drop_hit(
            [90., 35.],
            size,
            &[Region {
                angle: std::f64::consts::FRAC_PI_4,
                ..wheel
            }]
        ));
        for point in [
            [170., 120.],
            [1., 1.],
            [211., 121.],
            [-1., 0.],
            [320., 299.],
            [f64::NAN, 4.],
        ] {
            assert!(!drop_hit(point, size, &[orb, wheel]));
        }
        assert!(!drop_hit([90., 90.], size, &[orb])); // no speculative wheel after Close
    }

    #[test]
    fn strip_is_2px_but_its_top_edge_hover_band_is_18px_with_24px_sides() {
        use super::super::positioning::Screen;
        for sc in [1., 1.25, 1.5] {
            let screen = Screen {
                x: -2400,
                y: -1080,
                w: 1920,
                h: 1080,
                scale: sc,
            };
            let l = screen.x + 300;
            let t = screen.y;
            let rect = [l, t, l + (640. * sc) as i32, t + (320. * sc) as i32];
            let strip = strip();
            let col = |x: i32, y: i32| {
                classify([l + x, t + y], rect, 640., screen, &[strip], Some(strip))
            };
            let cen = (143. * sc) as i32;
            for y in 0..=(18. * sc) as i32 {
                let h = col(cen, y);
                assert!(h.band, "scale={sc} physical y={y}");
                if y as f64 >= 2. * sc {
                    assert!(!h.painted && !h.any_painted);
                }
            }
            assert!(!col(cen, -1).band);
            assert!(!col(cen, (18. * sc) as i32 + 1).band);
            for x in [
                ((100. - 24.) * sc).ceil() as i32,
                ((186. + 24.) * sc).floor() as i32,
            ] {
                let h = col(x, 3);
                assert!(h.band && !h.any_painted);
            }
            assert!(!col(((100. - 24.) * sc).ceil() as i32 - 1, 3).band);
            assert!(!col(((186. + 24.) * sc).floor() as i32 + 1, 3).band);
        }
    }
    #[test]
    fn projected_island_band_uses_monitor_top_not_hwnd_top_or_neighbor_monitor() {
        use super::super::positioning::Screen;
        let sc = 1.5;
        let screen = Screen {
            x: -1600,
            y: -900,
            w: 1600,
            h: 900,
            scale: sc,
        };
        let rect = [-1300, -500, -340, -20]; // detached Custom Island is 400 physical px down
        let strip = Region { y: 20., ..strip() };
        let probe = |cp| classify(cp, rect, 640., screen, &[strip], Some(strip));
        let top = probe([-1100, -875]);
        assert!(top.band && !top.any_painted);
        let sprite = probe([-1100, -469]);
        assert!(sprite.painted && !sprite.band);
        assert!(!probe([-1100, -873 + 1]).band); // past 18 DIP at 150%
        assert!(!probe([-1100, -901]).band);
        let edge = Region { x: -200., ..strip };
        assert!(!classify([-1605, -900], rect, 640., screen, &[edge], Some(edge)).band);
    }
    #[test]
    fn padded_dwell_does_not_capture_clicks_and_locked_never_opens() {
        use super::super::{hover::Hover, positioning::Screen};
        use crate::settings::ClickMode::*;
        use std::time::{Duration, Instant};
        let sc = 1.5;
        let screen = Screen {
            x: -1920,
            y: 0,
            w: 1920,
            h: 1080,
            scale: sc,
        };
        let rect = [-1500, 0, -540, 480];
        let strip = strip();
        let raw = [-1500 + 125, 27]; // in side padding at the inclusive bottom of the band
        let h = classify(raw, rect, 640., screen, &[strip], Some(strip));
        assert!(h.band && !h.any_painted);
        let t = Instant::now();
        let after = |n| t + Duration::from_millis(n);
        let mut dwell = Hover::default();
        let mut tick = |mode, hit: Hits, expanded, now| {
            dwell.sample(
                mode,
                200,
                hit.painted || hit.band,
                hit.painted,
                expanded,
                now,
            )
        };
        assert_eq!(tick(PassthroughHover, h, false, t), (false, true));
        assert_eq!(tick(PassthroughHover, h, false, after(200)), (true, true));
        assert_eq!(tick(PassthroughHover, h, true, after(201)), (true, true)); // projected entry still transparent
        let panel = Region {
            x: 40.,
            y: 0.,
            w: 250.,
            h: 90.,
            r: 15.,
            top_radius: 0.,
            ears: 0.,
            shape: Outline::Rounded,
            angle: 0.,
        };
        let on_panel = classify(raw, rect, 640., screen, &[panel], None);
        assert_eq!(
            tick(PassthroughHover, on_panel, true, after(202)),
            (true, false)
        );
        let outside = classify([-1499, 40], rect, 640., screen, &[panel], None);
        assert_eq!(
            tick(PassthroughHover, outside, true, after(203)),
            (false, true)
        ); // regardless of collapse delay
        assert_eq!(tick(Interactive, h, false, after(204)), (false, true));
        assert_eq!(tick(PassthroughLocked, h, false, after(405)), (false, true));
        assert_eq!(
            tick(PassthroughLocked, on_panel, true, after(406)),
            (false, true)
        );
    }
    #[test]
    fn deep_lower_arc_does_not_capture_transparent_pixels() {
        let p = Region {
            x: 0.,
            y: 0.,
            w: 150.,
            h: 32.,
            r: 32.,
            top_radius: 0.,
            ears: 0.,
            shape: Outline::Rounded,
            angle: 0.,
        };
        assert!(!p.hit(1., 15.));
        assert!(p.hit(20., 15.));
        assert!(p.hit(0., 0.));
    }
    #[test]
    fn shapes_at_signed_origins_and_dpis() {
        for scale in [1., 1.25, 1.5] {
            let reg = Region {
                x: 100.,
                y: 0.,
                w: 150.,
                h: 32.,
                r: 15.,
                top_radius: 0.,
                ears: 10.,
                shape: Outline::Rounded,
                angle: 0.,
            };
            let check = |x: f64, y: f64| {
                let [x, y] = local(
                    [-2000 + (x * scale) as i32, -300 + (y * scale) as i32],
                    [-2000, -300],
                    scale,
                );
                reg.hit(x, y)
            };
            assert!(check(175., 16.));
            assert!(check(98., 0.));
            assert!(!check(92., 8.));
            assert!(!check(100., 31.));
            assert!(!check(175., 33.));
            let island = Region {
                top_radius: 15.,
                ears: 0.,
                shape: Outline::Rounded,
                angle: 0.,
                ..reg
            };
            assert!(!island.hit(100., 0.));
            let orb = Region {
                x: 10.,
                y: 10.,
                w: 54.,
                h: 54.,
                r: 27.,
                top_radius: 27.,
                ears: 0.,
                shape: Outline::Rounded,
                angle: 0.,
            };
            assert!(orb.hit(37., 37.));
            assert!(!orb.hit(10., 10.));
        }
    }
}
