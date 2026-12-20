//! Data-only menu slots. Their kind selects a fixed local action, never a command string.
use serde::{de::Error as _, Deserialize, Deserializer, Serialize};

options!(BarMenuLayout: CompactRow, GridCards, SplitPanel);
options!(BarOpenTrigger: Both, Hover, Click);
options!(BarAnimSpeed: Standard, Instant, Fast, Slow);
options!(BarTabTransition: Morph, Slide, Fade);
options!(WheelShape: SegmentedRing, Circle, Squircle);
options!(WheelSizePreset: Medium, Small, Large, Custom);
options!(WheelTrigger: Click, Hover, Both);
options!(WheelAnimSpeed: Normal, Instant, Fast, Slow);
options!(WheelOpenStyle: IrisExpand, Pop, SpinSweep);
options!(WheelLabelMode: BelowIcon, Always, CenterOnly);
options!(WheelAtmosphere: Subtle, Off, Deep);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MenuSlotKind {
    Shelf,
    Clipboard,
    Media,
    Focus,
    Phone,
    Placeholder,
    More,
    Settings,
    HideDock,
    ThisPc,
    Browser,
    TaskManager,
    Downloads,
    Conversions,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MenuSlot {
    pub id: String,
    pub label: String,
    pub icon: String,
    pub kind: MenuSlotKind,
    pub enabled: bool,
}

const ICONS: &[&str] = &[
    "square", "diamond", "circle", "triangle", "hexagon", "layers", "more", "settings", "hide",
    "grid", "star", "plus",
];
const MAX_SLOTS: usize = 8;

fn placeholder(n: usize) -> MenuSlot {
    MenuSlot {
        id: format!("placeholder_{n}"),
        label: format!("Placeholder {n}"),
        icon: ICONS[(n - 1) % 6].into(),
        kind: MenuSlotKind::Placeholder,
        enabled: true,
    }
}
fn action(id: &str, label: &str, icon: &str, kind: MenuSlotKind) -> MenuSlot {
    MenuSlot {
        id: id.into(),
        label: label.into(),
        icon: icon.into(),
        kind,
        enabled: true,
    }
}
fn prev_bar() -> Vec<MenuSlot> {
    let mut rows = media_bar();
    add_tools(&mut rows);
    rows.retain(|row| !matches!(row.kind, MenuSlotKind::Placeholder | MenuSlotKind::More));
    rows
}
fn focus_bar() -> Vec<MenuSlot> {
    let mut rows = prev_bar();
    rows.insert(3, action("focus", "Focus", "circle", MenuSlotKind::Focus));
    rows
}
pub(super) fn default_bar_slots() -> Vec<MenuSlot> {
    let mut rows = focus_bar();
    rows.insert(4, action("phone", "Phone", "circle", MenuSlotKind::Phone));
    rows
}
fn add_tools(rows: &mut [MenuSlot]) {
    let i = if rows.len() == 4 { 0 } else { 1 };
    for (row, (kind, name)) in rows[i..].iter_mut().zip([
        (MenuSlotKind::Shelf, "Shelf"),
        (MenuSlotKind::Clipboard, "Clipboard"),
    ]) {
        row.kind = kind;
        row.label = name.into();
    }
}
fn media_bar() -> Vec<MenuSlot> {
    let mut rows = legacy_slots(6);
    rows[3] = action("placeholder_4", "Media", "circle", MenuSlotKind::Media);
    rows
}
pub(super) fn legacy_bar(rows: &[MenuSlot]) -> bool {
    let mut tools = media_bar();
    add_tools(&mut tools);
    rows == legacy_slots(6)
        || rows == media_bar()
        || rows == tools
        || rows == prev_bar()
        || rows == focus_bar()
}
fn legacy_slots(count: u8) -> Vec<MenuSlot> {
    let mut rows: Vec<_> = (1..=match count {
        4 => 2,
        8 => 5,
        _ => 4,
    })
        .map(placeholder)
        .collect();
    rows.push(action("more", "More", "more", MenuSlotKind::More));
    rows.push(action(
        "settings",
        "Settings",
        "settings",
        MenuSlotKind::Settings,
    ));
    if count == 8 {
        rows.push(action(
            "hide_dock",
            "Hide Dock",
            "hide",
            MenuSlotKind::HideDock,
        ));
    }
    rows
}

pub(super) fn default_wheel_slots(count: u8) -> Vec<MenuSlot> {
    let mut rows = media_wheel(count);
    if count == 4 {
        rows[2].kind = MenuSlotKind::Media;
        rows[2].label = "Media".into();
    }
    add_tools(&mut rows);
    rows
}
fn media_wheel(count: u8) -> Vec<MenuSlot> {
    let mut rows = previous_wheel(count);
    let i = if count == 4 { 1 } else { 3 };
    rows[i].kind = MenuSlotKind::Media;
    rows[i].label = "Media".into();
    rows
}
fn previous_wheel(count: u8) -> Vec<MenuSlot> {
    let mut rows = legacy_slots(count);
    for (row, (k, label)) in rows
        .iter_mut()
        .filter(|v| v.kind == MenuSlotKind::Placeholder)
        .zip([
            (MenuSlotKind::ThisPc, "This PC"),
            (MenuSlotKind::Browser, "Default Browser"),
            (MenuSlotKind::Downloads, "Downloads"),
            (MenuSlotKind::TaskManager, "Task Manager"),
            (MenuSlotKind::Conversions, "Conversions"),
        ])
    {
        row.kind = k;
        row.label = label.into();
    }
    rows
}
// IPC accepts only stable local IDs. Labels are text, not icon references or action names.
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 32
        && id != "last_used"
        && id
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_' || c == b'-')
}
fn label_text(value: &str) -> String {
    let mut result = String::new();
    let mut was_space = false;
    let mut letters = 0;
    for c in value.chars() {
        if c.is_whitespace() {
            was_space = !result.is_empty();
            continue;
        }
        if c.is_control()
            || matches!(c, '<'|'>'|'\u{061c}'|'\u{200b}'..='\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2060}'..='\u{206f}'|'\u{feff}')
        {
            continue;
        }
        if was_space {
            if letters + 1 >= 32 {
                break;
            }
            result.push(' ');
            letters += 1;
            was_space = false;
        }
        if letters == 32 {
            break;
        }
        result.push(c);
        letters += 1;
    }
    result
}
fn normalize_slot(slot: &mut MenuSlot) {
    let (fallback_name, fallback_icon) = match slot.kind {
        MenuSlotKind::Shelf => ("Shelf", "layers"),
        MenuSlotKind::Clipboard => ("Clipboard", "square"),
        MenuSlotKind::Media => ("Media", "circle"),
        MenuSlotKind::Focus => ("Focus", "circle"),
        MenuSlotKind::Phone => ("Phone", "circle"),
        MenuSlotKind::Placeholder => ("Placeholder", "square"),
        MenuSlotKind::More => ("More", "more"),
        MenuSlotKind::Settings => ("Settings", "settings"),
        MenuSlotKind::HideDock => ("Hide Dock", "hide"),
        MenuSlotKind::ThisPc => ("This PC", "square"),
        MenuSlotKind::Browser => ("Default Browser", "circle"),
        MenuSlotKind::Downloads => ("Downloads", "layers"),
        MenuSlotKind::TaskManager => ("Task Manager", "grid"),
        MenuSlotKind::Conversions => ("Conversions", "layers"),
        MenuSlotKind::Custom => ("My shortcut", "star"),
    };
    slot.label = label_text(&slot.label);
    if slot.label.is_empty() {
        slot.label = fallback_name.into();
    }
    if !ICONS.contains(&slot.icon.as_str()) {
        slot.icon = fallback_icon.into();
    }
}
fn valid_row(row: &MenuSlot, wheel: bool, prior: &[MenuSlot]) -> bool {
    valid_id(&row.id)
        && (wheel
            || matches!(
                row.kind,
                MenuSlotKind::Shelf
                    | MenuSlotKind::Clipboard
                    | MenuSlotKind::Media
                    | MenuSlotKind::Focus
                    | MenuSlotKind::Phone
                    | MenuSlotKind::Placeholder
                    | MenuSlotKind::Settings
                    | MenuSlotKind::More
            ))
        && !prior.iter().any(|prev| {
            prev.id == row.id
                || (!matches!(row.kind, MenuSlotKind::Placeholder | MenuSlotKind::Custom)
                    && prev.kind == row.kind)
        })
}
fn read_slots<'de, D: Deserializer<'de>>(d: D, wheel: bool) -> Result<Vec<MenuSlot>, D::Error> {
    use serde::de::{IgnoredAny, SeqAccess, Visitor};
    struct Rows(bool);
    impl<'de> Visitor<'de> for Rows {
        type Value = Vec<MenuSlot>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a list of menu slots")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut out = Vec::with_capacity(MAX_SLOTS);
            while out.len() < MAX_SLOTS {
                let Some(mut row) = seq.next_element::<MenuSlot>()? else {
                    return Ok(out);
                };
                if !valid_row(&row, self.0, &out) {
                    return Err(A::Error::custom("invalid, duplicate or reserved menu slot"));
                }
                normalize_slot(&mut row);
                out.push(row);
            }
            while seq.next_element::<IgnoredAny>()?.is_some() {}
            Ok(out)
        }
    }
    d.deserialize_seq(Rows(wheel))
}
pub(super) fn read_bar_slots<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<MenuSlot>, D::Error> {
    read_slots(d, false)
}
pub(super) fn read_wheel_slots<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<MenuSlot>, D::Error> {
    read_slots(d, true)
}
pub(super) fn read_sector_count<'de, D: Deserializer<'de>>(d: D) -> Result<u8, D::Error> {
    let n = u8::deserialize(d)?;
    if matches!(n, 4 | 6 | 8) {
        Ok(n)
    } else {
        Err(D::Error::custom("sector count must be 4, 6 or 8"))
    }
}

// For a custom layout, preserve surviving slot order/edits and preferentially keep system actions.
// Canonical default layouts resize to that count's own default composition.
pub(super) fn resize_wheel(mut rows: Vec<MenuSlot>, count: u8) -> Vec<MenuSlot> {
    let n = usize::from(count);
    if rows == legacy_slots(count) || rows == previous_wheel(count) || rows == media_wheel(count) {
        return default_wheel_slots(count);
    }
    if rows.len() == n {
        return rows;
    }
    if rows.is_empty()
        || [4, 6, 8]
            .into_iter()
            .any(|c| rows == default_wheel_slots(c))
    {
        return default_wheel_slots(count);
    }
    while rows.len() > n {
        let i = rows
            .iter()
            .rposition(|s| {
                !matches!(
                    s.kind,
                    MenuSlotKind::More | MenuSlotKind::Settings | MenuSlotKind::HideDock
                )
            })
            .unwrap_or(rows.len() - 1);
        rows.remove(i);
    }
    for row in default_wheel_slots(count)
        .into_iter()
        .chain((1..=16).map(placeholder))
    {
        if rows.len() == n {
            break;
        }
        if valid_row(&row, true, &rows) {
            rows.push(row);
        }
    }
    rows
}

impl MenuSlot {
    pub fn launcher_key(&self) -> Option<&'static str> {
        match self.kind {
            MenuSlotKind::ThisPc => Some("this_pc"),
            MenuSlotKind::Browser => Some("browser"),
            MenuSlotKind::TaskManager => Some("task_manager"),
            MenuSlotKind::Downloads => Some("downloads"),
            MenuSlotKind::Conversions => Some("conversions"),
            MenuSlotKind::Custom => Some("custom"),
            _ => None,
        }
    }
}

#[cfg(test)]
mod launcher_tests {
    use super::*;
    #[test]
    fn upgrade_only_pristine_wheel_without_rewriting_user_slots() {
        let rows = legacy_slots(6);
        assert_eq!(resize_wheel(rows.clone(), 6)[0].kind, MenuSlotKind::ThisPc);
        let mut authored = rows;
        authored[0].label = "My tool".into();
        assert_eq!(resize_wheel(authored.clone(), 6), authored);
        assert!(!valid_row(&default_wheel_slots(6)[0], false, &[]));
        assert!(valid_row(&default_wheel_slots(6)[0], true, &[]));
    }
}

#[cfg(test)]
mod bar_tests {
    use super::*;

    #[test]
    fn migrate_only_unmodified_presets() {
        let mut tools = media_bar();
        add_tools(&mut tools);
        for mut rows in [legacy_slots(6), media_bar(), tools, prev_bar(), focus_bar()] {
            assert!(legacy_bar(&rows));
            rows[0].enabled = false;
            assert!(!legacy_bar(&rows));
            rows[0].enabled = true;
            rows.swap(1, 2);
            assert!(!legacy_bar(&rows));
        }
        assert!(!legacy_bar(&default_bar_slots()));
        assert_eq!(default_bar_slots().len(), 6);
        assert_eq!(default_bar_slots()[3].kind, MenuSlotKind::Focus);
        assert_eq!(default_bar_slots()[4].kind, MenuSlotKind::Phone);
    }
}
