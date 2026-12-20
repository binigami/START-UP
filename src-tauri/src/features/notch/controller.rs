//! Commands callable only from a local bar or dock webview, scoped by caller label.
use super::{
    behavior::Region,
    positioning::{Layout, Shell},
};
use crate::{
    preferences::{change, open},
    settings::{Settings, Shape},
    shells::Desktop,
};
use tauri::{AppHandle, Manager, WebviewWindow};
#[path = "../../platform/launcher.rs"]
mod launcher;
#[tauri::command]
pub fn wheel_pick_custom(
    app: AppHandle,
    window: WebviewWindow,
    slot_id: String,
    folder: bool,
) -> Result<Option<String>, String> {
    launcher::pick_custom(app, window, slot_id, folder)
}
#[tauri::command]
pub fn wheel_launch(app: AppHandle, window: WebviewWindow, slot_id: String) -> Result<(), String> {
    launcher::launch(app, window, slot_id)
}
#[tauri::command]
pub fn wheel_prepare(
    window: WebviewWindow,
    desktop: tauri::State<'_, Desktop>,
) -> Result<super::positioning::WheelPlan, String> {
    if window.label() != "dock" {
        return Err("Dock window required.".into());
    }
    desktop.prepare_wheel()
}

#[tauri::command]
pub fn shell_layout(
    window: WebviewWindow,
    desktop: tauri::State<'_, Desktop>,
) -> Result<Layout, String> {
    desktop.layout(Shell::from_label(window.label())?)
}
#[tauri::command]
pub fn shell_ready(app: AppHandle, window: WebviewWindow) -> Result<Layout, String> {
    let k = Shell::from_label(window.label())?;
    crate::preferences::on_main(&app, move |a| {
        a.try_state::<Desktop>()
            .ok_or("shell initialization is still in progress")?
            .ready(a, k)
    })
}
#[tauri::command]
pub fn shell_geometry(
    window: WebviewWindow,
    desktop: tauri::State<'_, Desktop>,
    regions: Vec<Region>,
    expanded: bool,
    menu_open: bool,
    trigger: Option<Region>,
    compression_editor: Option<bool>,
) -> Result<(), String> {
    desktop.geometry(
        Shell::from_label(window.label())?,
        regions,
        expanded,
        menu_open,
        trigger,
        compression_editor.unwrap_or(false),
    )
}
#[derive(serde::Serialize)]
pub struct MenuLayout {
    #[serde(flatten)]
    layout: Layout,
    origin_dx: f64,
    origin_dy: f64,
}
/// Only the calling shell can resize/focus its own HWND. No arbitrary coordinates.
#[tauri::command]
pub fn shell_menu_state(
    app: AppHandle,
    window: WebviewWindow,
    open: bool,
    focus: Option<bool>,
    context: Option<bool>,
) -> Result<MenuLayout, String> {
    let k = Shell::from_label(window.label())?;
    crate::preferences::on_main(&app, move |a| {
        let d = a.state::<Desktop>();
        let layout = d.menu_state(a, k, open, context.unwrap_or(false), focus.unwrap_or(false))?;
        let [origin_dx, origin_dy] = d.menu_origin(k);
        Ok(MenuLayout {
            layout,
            origin_dx,
            origin_dy,
        })
    })
}
#[tauri::command]
pub fn shell_drag(app: AppHandle, window: WebviewWindow, phase: String) -> Result<(), String> {
    let k = Shell::from_label(window.label())?;
    crate::preferences::on_main(&app, move |a| {
        if let Some(patch) = a.state::<Desktop>().drag(k, &phase)? {
            change(a, |s| s.patch(patch), Some(k))?;
        }
        Ok(())
    })
}
#[tauri::command]
pub fn shell_action(
    app: AppHandle,
    window: WebviewWindow,
    action: String,
    enabled: Option<bool>,
) -> Result<(), String> {
    let k = Shell::from_label(window.label())?;
    if action == "open_settings" {
        return open(&app);
    }
    change(&app, move |s| menu_change(s, k, &action, enabled), None).map(|_| ())
}
fn menu_change(
    s: &Settings,
    k: Shell,
    action: &str,
    enabled: Option<bool>,
) -> Result<Settings, String> {
    let mut n = s.clone();
    match (k, action, enabled) {
        (Shell::Bar, "switch_notch", None) => n.bar_shape = Shape::Notch,
        (Shell::Bar, "switch_island", None) => n.bar_shape = Shape::Island,
        (Shell::Bar, "set_dock_enabled", Some(v)) => n.dock_enabled = v,
        (Shell::Dock, "set_bar_enabled", Some(v)) => n.bar_enabled = v,
        (Shell::Dock, "set_dock_enabled", Some(false)) => n.dock_enabled = false,
        _ => return Err("invalid shell action or missing desired state".into()),
    }
    Ok(n.normalize())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dock_toggles_only_the_bar_not_its_form_or_dock_state() {
        for shape in [Shape::Notch, Shape::Island] {
            let s = Settings {
                bar_shape: shape,
                dock_enabled: true,
                ..Settings::default()
            };
            let hidden = menu_change(&s, Shell::Dock, "set_bar_enabled", Some(false)).unwrap();
            assert_eq!(
                hidden,
                Settings {
                    bar_enabled: false,
                    ..s.clone()
                }
            );
            assert_eq!(
                menu_change(&hidden, Shell::Dock, "set_bar_enabled", Some(true)).unwrap(),
                s
            );
            assert!(menu_change(&s, Shell::Bar, "set_bar_enabled", Some(false)).is_err());
        }
    }
    #[test]
    fn a_stale_show_or_hide_is_idempotent_and_never_converts_the_other_shell() {
        let base = Settings::default();
        for wanted in [true, false] {
            for (caller, action) in [
                (Shell::Bar, "set_dock_enabled"),
                (Shell::Dock, "set_bar_enabled"),
            ] {
                let first = menu_change(&base, caller, action, Some(wanted)).unwrap();
                assert_eq!(
                    menu_change(&first, caller, action, Some(wanted)).unwrap(),
                    first
                );
                assert!(menu_change(&base, caller, action, None).is_err());
            }
        }
        let hidden = Settings {
            bar_enabled: false,
            dock_enabled: true,
            ..base
        };
        let island = menu_change(&hidden, Shell::Bar, "switch_island", None).unwrap();
        assert!(!island.bar_enabled && island.dock_enabled);
        assert_eq!(island.bar_shape, Shape::Island);
        assert!(menu_change(&hidden, Shell::Dock, "switch_island", None).is_err());
        assert!(menu_change(&hidden, Shell::Bar, "toggle_dock", None).is_err());
    }
}
