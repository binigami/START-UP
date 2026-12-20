//! Position from signed physical monitor coordinates. Stored custom fractions survive DPI changes.
use crate::settings::{Placement, Settings, Shape};
use serde::Serialize;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shell {
    Bar,
    Dock,
}
impl Shell {
    pub fn label(self) -> &'static str {
        match self {
            Self::Bar => "notch",
            Self::Dock => "dock",
        }
    }
    pub fn idx(self) -> usize {
        match self {
            Self::Bar => 0,
            Self::Dock => 1,
        }
    }
    pub fn from_label(s: &str) -> Result<Self, String> {
        match s {
            "notch" => Ok(Self::Bar),
            "dock" => Ok(Self::Dock),
            _ => Err("shell window required".into()),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub scale: f64,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Layout {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub pixel_lock: bool,
    pub height: f64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub layout: Layout,
    pub screen: Screen,
    pub limits: [f64; 4],
}
impl Frame {
    pub fn anchor(self) -> [f64; 2] {
        [
            self.x as f64 + self.layout.x * self.screen.scale,
            self.y as f64 + self.layout.y * self.screen.scale,
        ]
    }
    pub fn fractions(self, p: [f64; 2]) -> [f64; 2] {
        let [l, t, r, b] = self.limits;
        [
            ((p[0] - l) / (r - l).max(1.)).clamp(0., 1.),
            ((p[1] - t) / (b - t).max(1.)).clamp(0., 1.),
        ]
    }
    pub fn set_anchor(mut self, p: [f64; 2]) -> Self {
        let [l, t, r, b] = self.limits;
        let ax = p[0].clamp(l, r);
        let ay = p[1].clamp(t, b);
        let s = self.screen;
        let x = (ax - self.w as f64 / 2.)
            .round()
            .clamp(s.x as f64, s.x as f64 + s.w.saturating_sub(self.w) as f64);
        let y = (ay - self.h as f64 / 2.)
            .round()
            .clamp(s.y as f64, s.y as f64 + s.h.saturating_sub(self.h) as f64);
        self.x = x as i32;
        self.y = y as i32;
        self.layout = Layout {
            x: (ax - x) / s.scale,
            y: (ay - y) / s.scale,
            width: self.w as f64 / s.scale,
            pixel_lock: true,
            height: self.h as f64 / s.scale,
        };
        self
    }
}
pub fn frame(kind: Shell, s: &Settings, m: Screen) -> Frame {
    let (cw, ch) = match kind {
        Shell::Bar => {
            // Keep the spring and ears inside the DWM surface even at 130% open scale.
            let zoom = f64::from(s.open_scale_pct) / 100.0;
            (
                (640.0_f64).max((f64::from(s.bar_expanded_width) * 1.12 + 50.0) * zoom),
                (320.0_f64).max((f64::from(s.bar_expanded_height) * 1.12 + 8.0) * zoom),
            )
        }
        Shell::Dock => {
            // Compute the resting artwork footprint; resting_stage reserves the stable canvas.
            let side = (f64::from(s.dock_orb_size_px)
                * if s.conversion_enabled && s.conversion_allow_on_dock {
                    f64::from(s.dock_hover_scale_pct.max(100)) / 100.0
                } else {
                    1.49
                }
                + if s.conversion_enabled && s.conversion_allow_on_dock {
                    2.
                } else {
                    10.
                })
            .ceil();
            (side, side)
        }
    };
    let sc = m.scale;
    let mw = f64::from(m.w);
    let mh = f64::from(m.h);
    let x = m.x as f64;
    let y = m.y as f64;
    let w = (cw * sc).round().min(mw).max(1.) as u32;
    let h = (ch * sc).round().min(mh).max(1.) as u32;
    let (l, t, r, b, fx, fy) = match kind {
        Shell::Dock => {
            let rad = (s.dock_orb_size_px as f64 * s.dock_hover_scale_pct as f64 / 200. + 5.) * sc;
            let dx = rad.min(mw / 2.);
            let dy = rad.min(mh / 2.);
            (
                x + dx,
                y + dy,
                x + mw - dx,
                y + mh - dy,
                s.dock_x.unwrap_or(1.),
                s.dock_y.unwrap_or(0.62),
            )
        }
        Shell::Bar => {
            let edge = (s.resting_scale_pct as f64 / 100.
                * (75. + if s.bar_shape == Shape::Notch { 10. } else { 0. })
                + s.bar_edge_margin_px as f64)
                * sc;
            let dx = edge.min(mw / 2.);
            let free = (mh
                - f64::from(s.bar_expanded_height) * s.open_scale_pct as f64 / 100. * sc)
                .max(0.);
            let custom = s.bar_shape == Shape::Island && s.bar_position == Placement::Custom;
            let off = if s.bar_shape == Shape::Island {
                s.island_top_offset_px as f64 * sc
            } else {
                0.
            };
            let fx = match s.bar_position {
                Placement::Left => 0.,
                Placement::Right => 1.,
                Placement::Custom if custom => s.island_custom_x.unwrap_or(0.5),
                _ => 0.5,
            };
            let fy = if custom {
                s.island_custom_y.unwrap_or(0.)
            } else {
                0.
            };
            (x + dx, y + off.min(free), x + mw - dx, y + free, fx, fy)
        }
    };
    Frame {
        x: 0,
        y: 0,
        w,
        h,
        screen: m,
        limits: [l, t, r, b],
        layout: Layout::default(),
    }
    .set_anchor([l + (r - l) * fx, t + (b - t) * fy])
}
/// The virtual resting footprint identifies the upper-edge anchor even for a slim strip.
/// The top-center anchor denotes the upper edge of the visible bar.
pub fn bar_compact(full: Frame, s: &Settings) -> Frame {
    if !s.conversion_enabled || !s.conversion_allow_on_bar {
        return full;
    }
    let sc = full.screen.scale;
    let anchor = full.anchor();
    let scale = f64::from(s.resting_scale_pct) / 100.;
    let strip = s.hidden_until_hover || s.resting_content == crate::settings::Content::Stealth;
    let (w, h) = if strip {
        (85. * scale + 2., 18.)
    } else {
        (
            (150. + if s.bar_shape == Shape::Notch { 20. } else { 0. }) * scale + 2.,
            32. * scale + 2.,
        )
    };
    let mut f = full;
    f.w = (w * sc).ceil().min(f64::from(f.screen.w)).max(1.) as u32;
    f.h = (h * sc).ceil().min(f64::from(f.screen.h)).max(1.) as u32;
    let mut f = f.set_anchor(anchor);
    f.y = (anchor[1].round() as i32).clamp(
        f.screen.y,
        f.screen
            .y
            .saturating_add(f.screen.h.saturating_sub(f.h) as i32),
    );
    f.layout.y = (anchor[1] - f64::from(f.y)) / sc;
    f
}
pub fn bar_host(compact: Frame, s: &Settings, menu: bool) -> Frame {
    if menu && s.conversion_enabled && s.conversion_allow_on_bar {
        frame(Shell::Bar, s, compact.screen).set_anchor(compact.anchor())
    } else {
        compact
    }
}
/// Every opening is computed from the original compact frame, never from the
/// previously enlarged frame. Mathematical rounding is therefore not accumulated.
#[cfg(test)]
pub fn dock_host(compact: Frame, radius: u16, wheel: bool, context: bool) -> Frame {
    dock_host_padded(compact, radius, wheel, context, 8)
}
pub fn dock_host_padded(
    compact: Frame,
    radius: u16,
    wheel: bool,
    context: bool,
    pad: u16,
) -> Frame {
    if !wheel && !context {
        return compact;
    }
    let m = compact.screen;
    let diameter = if wheel {
        2. * f64::from(radius + pad.clamp(0, 32))
    } else {
        0.0
    };
    let (cw, ch) = if context {
        (diameter.max(320.), diameter.max(300.))
    } else {
        (diameter, diameter)
    };
    let size = |v: f64, limit: u32| (v * m.scale).round().max(1.0).min(f64::from(limit)) as u32;
    let mut f = compact;
    f.w = size(cw, m.w);
    f.h = size(ch, m.h);
    let mut f = f.set_anchor(compact.anchor());
    if wheel {
        // At an edge the entire wheel, including its center orb, slides inward.
        // x/y are viewport-local CSS units; restore the saved compact anchor on close.
        let center = compact.anchor();
        let half = (f.w.min(f.h) as f64) * 0.5;
        let safe = |c: f64, start: i32, extent: u32, origin: i32| {
            let b = f64::from(start);
            (c.clamp(b + half, b + f64::from(extent) - half) - f64::from(origin)) / m.scale
        };
        f.layout.x = safe(center[0], m.x, m.w, f.x);
        f.layout.y = safe(center[1], m.y, m.h, f.y);
    }
    f
}

/// Keep the same native canvas from first Show through every normal open/close.
pub fn resting_stage(k: Shell, s: &Settings, m: Screen) -> Frame {
    let c = frame(k, s, m);
    if k == Shell::Bar {
        // The narrow resting drop footprint is virtual; only its anchor is reused.
        return bar_host(bar_compact(c, s), s, true);
    }
    let h = dock_host_padded(
        c,
        s.effective_wheel_radius(),
        true,
        true,
        s.wheel_safe_padding_px,
    );
    // The canvas also reserves space for the size picker. Only the painted orb
    // starts interactive; geometry never treats this rectangle as an input target.
    h.set_anchor(c.anchor())
}
/// Clamp the wheel center inside its own work-area canvas. Only the DOM anchor
/// changes: both layouts describe exactly the same HWND origin and dimensions.
pub fn wheel_in_stage(mut stage: Frame, radius: u16, padding: u16) -> Frame {
    let half = (f64::from(radius) + f64::from(padding.min(32)))
        .min(stage.layout.width.min(stage.layout.height) * 0.5);
    stage.layout.x = stage.layout.x.clamp(half, stage.layout.width - half);
    stage.layout.y = stage.layout.y.clamp(half, stage.layout.height - half);
    stage
}

/// The SVG starts with the first sector centered at twelve o'clock and runs
/// clockwise. Disabled wedges retain their sector and never shift its neighbors.
/// Center is interactive for Back/Close; the outline (including squircle
/// corners) is tested here so transparent HWND corners remain pass-through.
#[derive(Debug, PartialEq, Eq)]
#[cfg(test)]
pub enum WheelHit {
    Outside,
    Center,
    Wedge(u8),
}
#[cfg(test)]
pub fn wheel_hit(offset: [f64; 2], outer: f64, inner: f64, count: u8, squircle: bool) -> WheelHit {
    let [x, y] = offset;
    if !x.is_finite()
        || !y.is_finite()
        || !outer.is_finite()
        || outer <= 0.
        || !inner.is_finite()
        || !matches!(count, 4 | 6 | 8)
    {
        return WheelHit::Outside;
    }
    let (u, v) = (x / outer, y / outer);
    let inside = if squircle {
        u.powi(4) + v.powi(4) <= 1.
    } else {
        u * u + v * v <= 1.
    };
    if !inside {
        return WheelHit::Outside;
    }
    if x.hypot(y) <= inner.clamp(0., outer) {
        return WheelHit::Center;
    }
    let step = std::f64::consts::TAU / f64::from(count);
    let angle = x.atan2(-y);
    WheelHit::Wedge(
        ((angle + step / 2.).rem_euclid(std::f64::consts::TAU) / step).floor() as u8 % count,
    )
}
pub fn snap(f: Frame, p: [f64; 2]) -> [f64; 2] {
    let [l, t, r, b] = f.limits;
    let [x, y] = p;
    let distances = [(x - l).abs(), (r - x).abs(), (y - t).abs(), (b - y).abs()];
    let i = (0..4)
        .min_by(|a, b| distances[*a].total_cmp(&distances[*b]))
        .unwrap();
    match i {
        0 => [l, y],
        1 => [r, y],
        2 => [x, t],
        _ => [x, b],
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn conversion_bar_restores_tight_bounds_and_preserves_anchor_at_150_percent() {
        let m = Screen {
            x: -1920,
            y: -220,
            w: 1920,
            h: 1080,
            scale: 1.5,
        };
        for slim in [false, true] {
            for shape in [Shape::Notch, Shape::Island] {
                let s = Settings {
                    bar_shape: shape,
                    hidden_until_hover: slim,
                    conversion_enabled: true,
                    conversion_allow_on_bar: true,
                    ..Settings::default()
                };
                let full = frame(Shell::Bar, &s, m);
                let compact = bar_compact(full, &s);
                assert!(compact.w < full.w && compact.h < full.h);
                assert_eq!(compact.anchor(), full.anchor());
                let expanded = bar_host(compact, &s, true);
                assert_eq!(expanded.anchor(), full.anchor());
                assert_eq!(expanded.w, full.w);
                assert_eq!(bar_host(compact, &s, false), compact);
                assert!(compact.h <= if slim { 27 } else { 52 });
            }
        }
    }
    #[test]
    fn dock_wheel_and_context_restore_exact_compact_frame_at_edges() {
        for sc in [1., 1.25, 1.5, 2.] {
            for (x, y, w, h) in [
                (-2560, -360, 2560, 1440),
                (0, 40, 1920, 1000),
                (-180, -90, 180, 90),
            ] {
                let m = Screen {
                    x,
                    y,
                    w,
                    h,
                    scale: sc,
                };
                for (fx, fy) in [(0., 0.), (1., 0.), (0., 1.), (1., 1.), (0.43, 0.72)] {
                    let s = Settings {
                        dock_x: Some(fx),
                        dock_y: Some(fy),
                        ..Default::default()
                    };
                    let compact = frame(Shell::Dock, &s, m);
                    for radius in [92, 108, 136, 166, 190] {
                        let open = dock_host(compact, radius, true, false);
                        assert!(open.x >= x && open.y >= y);
                        assert!(
                            i64::from(open.x) + i64::from(open.w) <= i64::from(x) + i64::from(w)
                        );
                        assert!(
                            i64::from(open.y) + i64::from(open.h) <= i64::from(y) + i64::from(h)
                        );
                        assert_eq!(
                            open.w,
                            ((f64::from(radius) * 2. + 16.) * sc)
                                .round()
                                .min(f64::from(w)) as u32
                        );
                        let half = open.layout.width.min(open.layout.height) / 2.;
                        assert!(open.layout.x + 0.51 >= half && open.layout.y + 0.51 >= half);
                        assert!(
                            open.layout.x <= open.layout.width - half + 0.51
                                && open.layout.y <= open.layout.height - half + 0.51
                        );
                        let context = dock_host(compact, radius, false, true);
                        assert_eq!(context.anchor(), compact.anchor());
                        assert_eq!(dock_host(compact, radius, false, false), compact);
                    }
                }
            }
        }
    }
    #[test]
    fn wheel_sectors_match_dead_zone_clockwise_boundaries_and_squircle() {
        for n in [4, 6, 8] {
            assert_eq!(wheel_hit([0., -46.], 136., 46., n, false), WheelHit::Center);
            for k in 0..n {
                let a = f64::from(k) * std::f64::consts::TAU / f64::from(n);
                assert_eq!(
                    wheel_hit([100. * a.sin(), -100. * a.cos()], 136., 46., n, false),
                    WheelHit::Wedge(k)
                );
            }
            assert_eq!(
                wheel_hit([108., 108.], 136., 46., n, false),
                WheelHit::Outside
            );
            assert_ne!(
                wheel_hit([108., 108.], 136., 46., n, true),
                WheelHit::Outside
            );
            assert_eq!(
                wheel_hit([136.5, 0.], 136., 46., n, true),
                WheelHit::Outside
            );
        }
        assert_eq!(wheel_hit([0., 0.], 2., 72., 4, true), WheelHit::Center);
        assert_eq!(wheel_hit([0., 55.], 100., 28., 5, true), WheelHit::Outside);
    }
    #[test]
    fn negative_monitor_custom_and_scale() {
        for sc in [1., 1.25, 1.5] {
            let m = Screen {
                x: -1920,
                y: -800,
                w: 1920,
                h: 1080,
                scale: sc,
            };
            let mut s = Settings::default();
            let f = frame(Shell::Bar, &s, m);
            assert_eq!(f.anchor()[1], -800.);
            assert_eq!(f.anchor()[0], -960.);
            s.bar_shape = Shape::Island;
            s.bar_position = Placement::Custom;
            s.island_custom_x = Some(0.);
            s.island_custom_y = Some(1.);
            let f = frame(Shell::Bar, &s, m);
            assert_eq!(f.fractions(f.anchor()), [0., 1.]);
            assert!(f.x >= m.x && f.y >= m.y && i64::from(f.y) + i64::from(f.h) <= 280);
            let d = frame(Shell::Dock, &s, m);
            let p = d.set_anchor([-1e8, 1e8]).anchor();
            assert_eq!(d.fractions(p), [0., 1.]);
            assert_eq!(d.fractions(snap(d, p)), [0., 1.]);
        }
    }
}

/// Resizing and moving a native surface changes its local coordinate system.
/// Both plans describe *the same physical orb pixel*, before either window move.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct WheelPlan {
    pub compact: Layout,
    pub host: Layout,
    pub start: [f64; 2],
    pub push: [f64; 2],
    pub screen_center: [f64; 2],
    pub compact_origin: [i32; 2],
    pub host_origin: [i32; 2],
}
pub fn wheel_plan(c: Frame, h: Frame) -> WheelPlan {
    let a = c.anchor();
    let start = [
        (a[0] - f64::from(h.x)) / h.screen.scale,
        (a[1] - f64::from(h.y)) / h.screen.scale,
    ];
    WheelPlan {
        compact: c.layout,
        host: h.layout,
        start,
        push: [h.layout.x - start[0], h.layout.y - start[1]],
        screen_center: a,
        compact_origin: [c.x, c.y],
        host_origin: [h.x, h.y],
    }
}
/// Clamp the entire decorated Settings window, not just its client, to rcWork.
/// The minimum size is flexible on small/high-DPI monitors.
pub fn clamp_studio(win: &tauri::WebviewWindow) -> Result<(), String> {
    use tauri::{PhysicalPosition, PhysicalSize};
    let map = |e: tauri::Error| e.to_string();
    let mon = win
        .current_monitor()
        .map_err(map)?
        .or(win.primary_monitor().map_err(map)?)
        .ok_or("No display for Settings.")?;
    let work = mon.work_area();
    let pos = win.outer_position().map_err(map)?;
    let outer = win.outer_size().map_err(map)?;
    let inner = win.inner_size().map_err(map)?;
    let sc = mon.scale_factor();
    let mx = outer.width.saturating_sub(inner.width);
    let my = outer.height.saturating_sub(inner.height);
    let usable = PhysicalSize::new(
        work.size.width.saturating_sub(mx).max(1),
        work.size.height.saturating_sub(my).max(1),
    );
    let min = PhysicalSize::new(
        ((820. * sc) as u32).min(usable.width),
        ((540. * sc) as u32).min(usable.height),
    );
    win.set_min_size(Some(min)).map_err(map)?;
    let z = PhysicalSize::new(
        inner.width.min(usable.width),
        inner.height.min(usable.height),
    );
    if inner != z {
        win.set_size(z).map_err(map)?;
    }
    let axis = |v: i32, lo: i32, room: u32| {
        v.clamp(lo, lo.saturating_add(room.min(i32::MAX as u32) as i32))
    };
    let p = PhysicalPosition::new(
        axis(pos.x, work.position.x, usable.width - z.width),
        axis(pos.y, work.position.y, usable.height - z.height),
    );
    if pos != p {
        win.set_position(p).map_err(map)?;
    }
    Ok(())
}
#[cfg(test)]
mod lock_tests {
    use super::*;
    #[test]
    fn fixed_stage_never_changes_native_bounds_for_open_close_cycles() {
        for scale in [1., 1.25, 1.5, 2.] {
            for (w, h) in [(1920, 1000), (850, 1500), (180, 90)] {
                let m = Screen {
                    x: -2660,
                    y: -450,
                    w,
                    h,
                    scale,
                };
                for (fx, fy) in [(0., 0.), (0., 1.), (1., 0.), (1., 1.), (0.5, 0.5)] {
                    for pad in [0, 8, 32] {
                        let s = Settings {
                            dock_x: Some(fx),
                            dock_y: Some(fy),
                            wheel_safe_padding_px: pad,
                            conversion_enabled: true,
                            ..Default::default()
                        };
                        let idle = resting_stage(Shell::Dock, &s, m);
                        let open = wheel_in_stage(idle, s.effective_wheel_radius(), pad);
                        let p = wheel_plan(idle, open);
                        assert_eq!(p.compact_origin, p.host_origin);
                        assert_eq!(idle.w, open.w);
                        assert_eq!(idle.h, open.h);
                        assert_eq!(p.start, [idle.layout.x, idle.layout.y]);
                        assert_eq!(idle.anchor(), frame(Shell::Dock, &s, m).anchor());
                        let half = (f64::from(s.effective_wheel_radius()) + f64::from(pad))
                            .min(idle.layout.width.min(idle.layout.height) * 0.5);
                        for (v, span) in [
                            (open.layout.x, open.layout.width),
                            (open.layout.y, open.layout.height),
                        ] {
                            assert!(v >= half - 1e-8 && v <= span - half + 1e-8);
                        }
                        assert_eq!(resting_stage(Shell::Dock, &s, m), idle);
                        for shape in [Shape::Island, Shape::Notch] {
                            let s = Settings {
                                bar_shape: shape,
                                ..s.clone()
                            };
                            let bar = resting_stage(Shell::Bar, &s, m);
                            assert_eq!(bar, frame(Shell::Bar, &s, m));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn locks_all_four_edges_corners_taskbars_and_clear_centers() {
        for (pw, ph) in [(1280, 720), (1366, 768), (1920, 1080), (3440, 1440)] {
            for sc in [1., 1.25, 1.5, 2.] {
                for (left, top, right, bottom) in
                    [(0, 0, 0, 48), (0, 48, 0, 0), (48, 0, 0, 0), (0, 0, 48, 0)]
                {
                    for (fx, fy) in [
                        (0., 0.),
                        (1., 0.),
                        (0., 1.),
                        (1., 1.),
                        (0., 0.5),
                        (1., 0.5),
                        (0.5, 0.),
                        (0.5, 1.),
                        (0.5, 0.5),
                    ] {
                        for pad in [0, 8, 32] {
                            let m = Screen {
                                x: -(pw as i32) + left as i32,
                                y: -240 + top as i32,
                                w: pw - left - right,
                                h: ph - top - bottom,
                                scale: sc,
                            };
                            let s = Settings {
                                dock_x: Some(fx),
                                dock_y: Some(fy),
                                ..Default::default()
                            };
                            let c = frame(Shell::Dock, &s, m);
                            let h = dock_host_padded(c, 136, true, false, pad);
                            let p = wheel_plan(c, h);
                            for axis in 0..2 {
                                let (base, size, edge, span) = if axis == 0 {
                                    (h.x, h.w, m.x, m.w)
                                } else {
                                    (h.y, h.h, m.y, m.h)
                                };
                                assert!(
                                    base >= edge
                                        && i64::from(base) + i64::from(size)
                                            <= i64::from(edge) + i64::from(span)
                                );
                                assert!(
                                    (base as f64 + p.start[axis] * sc - p.screen_center[axis])
                                        .abs()
                                        < 1e-6
                                );
                                let center = base as f64 + (p.start[axis] + p.push[axis]) * sc;
                                let extent = f64::from(h.w.min(h.h)) / 2.;
                                assert!(
                                    center - extent >= edge as f64 - 1e-5
                                        && center + extent <= edge as f64 + span as f64 + 1e-5
                                );
                                if fx == 0.5 && fy == 0.5 {
                                    assert!(p.push[axis].abs() < 1e-6);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
