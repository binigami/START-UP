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
            height: self.h as f64 / s.scale,
        };
        self
    }
}
pub fn frame(kind: Shell, s: &Settings, m: Screen) -> Frame {
    let (cw, ch) = match kind {
        Shell::Bar => (640., 320.),
        Shell::Dock => (320., 300.),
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
            let free = (mh - 144. * s.open_scale_pct as f64 / 100. * sc).max(0.);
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
