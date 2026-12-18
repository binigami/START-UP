//! Use the destination monitor's physical-pixel coordinate system throughout.
use super::behavior::CANVAS_W;
use tauri::{PhysicalPosition, WebviewWindow};

fn top_center(
    origin: PhysicalPosition<i32>,
    screen_width_px: u32,
    scale: f64,
) -> Result<PhysicalPosition<i32>, String> {
    let canvas_px = (CANVAS_W * scale).round();
    if !canvas_px.is_finite() || canvas_px < 1.0 || canvas_px > f64::from(i32::MAX) {
        return Err(format!("invalid monitor scale factor: {scale}"));
    }
    let x = i64::from(origin.x) + (i64::from(screen_width_px) - canvas_px as i64).div_euclid(2);
    let x =
        i32::try_from(x).map_err(|_| "monitor position is outside the Win32 range".to_owned())?;
    Ok(PhysicalPosition::new(x, origin.y))
}

pub fn place_top_center(win: &WebviewWindow) -> Result<(), String> {
    let monitor = match win
        .current_monitor()
        .map_err(|e| format!("current_monitor: {e}"))?
    {
        Some(monitor) => monitor,
        None => win
            .primary_monitor()
            .map_err(|e| format!("primary_monitor: {e}"))?
            .ok_or_else(|| "no current or primary monitor is available".to_owned())?,
    };
    let pos = top_center(
        *monitor.position(),
        monitor.size().width,
        monitor.scale_factor(),
    )?;
    win.set_position(pos)
        .map_err(|e| format!("set_position({}, {} physical px): {e}", pos.x, pos.y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centers_with_negative_origin_and_noninteger_scaling() {
        let p = PhysicalPosition::new(-2560, -200);
        assert_eq!(
            top_center(p, 2560, 1.25).unwrap(),
            PhysicalPosition::new(-1605, -200)
        );
        assert_eq!(
            top_center(PhysicalPosition::new(1920, 0), 2560, 1.5).unwrap(),
            PhysicalPosition::new(2810, 0)
        );
    }

    #[test]
    fn bad_metrics_are_reported() {
        assert!(top_center(PhysicalPosition::new(0, 0), 1920, f64::NAN).is_err());
    }
}
