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
#[tauri::command]
pub fn shell_layout(
    window: WebviewWindow,
    desktop: tauri::State<'_, Desktop>,
) -> Result<Layout, String> {
    desktop.layout(Shell::from_label(window.label())?)
}
#[tauri::command]
pub fn shell_ready(app: AppHandle, window: WebviewWindow) -> Result<Layout, String> {
    {
        let k = Shell::from_label(window.label())?;
        crate::preferences::on_main(&app, move |a| a.state::<Desktop>().ready(a, k))
    }
}
#[tauri::command]
pub fn shell_geometry(
    window: WebviewWindow,
    desktop: tauri::State<'_, Desktop>,
    regions: Vec<Region>,
    expanded: bool,
    menu_open: bool,
    trigger: Option<Region>,
) -> Result<(), String> {
    desktop.geometry(
        Shell::from_label(window.label())?,
        regions,
        expanded,
        menu_open,
        trigger,
    )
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
pub fn shell_action(app: AppHandle, window: WebviewWindow, action: String) -> Result<(), String> {
    let k = Shell::from_label(window.label())?;
    if action == "open_settings" {
        return open(&app);
    }
    change(&app, move |s| menu_change(s, k, &action), None).map(|_| ())
}
fn menu_change(s: &Settings, k: Shell, action: &str) -> Result<Settings, String> {
    let mut n: Settings = s.clone();
    match action {
        "switch_notch" => {
            n.bar_shape = Shape::Notch;
            n.bar_enabled = true;
        }
        "switch_island" => {
            n.bar_shape = Shape::Island;
            n.bar_enabled = true;
        }
        "toggle_dock" if k == Shell::Bar => n.dock_enabled = !n.dock_enabled,
        "toggle_bar" if k == Shell::Dock => n.bar_enabled = !n.bar_enabled,
        "hide_dock" if k == Shell::Dock => n.dock_enabled = false,
        _ => return Err("unrecognized shell action".into()),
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
            let hidden = menu_change(&s, Shell::Dock, "toggle_bar").unwrap();
            assert_eq!(
                hidden,
                Settings {
                    bar_enabled: false,
                    ..s.clone()
                }
            );
            assert_eq!(menu_change(&hidden, Shell::Dock, "toggle_bar").unwrap(), s);
            assert!(menu_change(&s, Shell::Bar, "toggle_bar").is_err());
        }
    }
}
