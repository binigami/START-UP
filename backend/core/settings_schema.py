"""Declarative desktop preferences. Options are stored as their typed values."""
from backend.core.paths import DATA_DIR
from backend.core.screen_tools import HOTKEY_CHOICES

KEYS = {
    "Ctrl+Alt+Shift+P": "Show or hide island", "Alt+O": "Grab text", "Alt+P": "Pin screen",
    "Alt+M": "Media", "Alt+T": "Focus", "Alt+N": "Notes",
    "Alt+Shift+E": "Eyedropper", "Alt+Shift+A": "Markup snip",
}


def desktop_schema():
    items = []

    def add(key, title, description, default, control="toggle", options=(), **extra):
        items.append(dict(key=key, category=category, group=group, title=title,
                          description=description, default=default, control=control,
                          options=options, **extra))

    category, group = "General", "Desktop"
    add("general.launch_at_startup", "Launch at startup", "Start the island when you sign in.", False)
    add("general.slim_under_maximized", "Slim strip", "Use a 26 px pill over maximized windows.", True)
    add("general.default_open_tab", "Default open view", "Choose what opens when you click the pill.",
        "Last tab", "select", ("Last tab", "Shelf", "Media", "Focus"))
    category, group = "Accessibility", "Reading & movement"
    system = "Same as Windows"
    add("a11y.text_size", "Text size", "Adjust island and settings typography.", system,
        "select", (system, "Default", "Large", "Extra large"))
    add("a11y.higher_contrast", "Higher contrast", "Brighten secondary text and borders.", system,
        "select", (system, "Off", "On"))
    add("a11y.reduce_motion", "Reduce motion", "Stop pulses and opening transitions.", system,
        "select", (system, "Off", "On"))
    add("a11y.keep_notices_longer", "Keep notices longer", "Double the time to read alerts.", False)
    category, group = "Appearance", "Form & content"
    add("island.enabled","Enable Island / Notch","Show the bar independently of the Dock.",True)
    add("appearance.shape", "Pill shape", "Float or dock to the bezel.", "Island",
        "segmented", ("Island", "Notch"))
    add("appearance.distance_from_top", "Distance from top", "Space above a floating island.", 5,
        "slider", min=0, max=24, unit=" px")
    add("appearance.resting_content", "Resting content", "Choose what shows at rest.",
        "Clock & status", "select", ("Clock & status", "Media & status", "Minimal dot", "Nothing"))
    add("appearance.size_percent", "Island size", "Scale the entire island.", 100,
        "slider", min=80, max=130, unit="%")
    add("appearance.open_size_percent", "Open size", "Further scale expanded pages.", 100,
        "slider", min=85, max=130, unit="%")
    group = "Playback"
    add("appearance.motion_mode", "Motion mode", "Balanced saves frames on battery.", "Balanced",
        "segmented", ("Fluid", "Balanced", "Battery saver"))
    add("appearance.visualizer_style", "Visualizer", "Style the playback meter.", "Bars",
        "segmented", ("Pixels", "Bars"))
    category, group = "Island", "Placement"
    for axis in ("x","y"):
        add("island.custom_"+axis,"Custom "+axis,"Saved island coordinate",0,
            "slider",min=-100000,max=100000,internal=True)
    for axis, default in (("x",80),("y",180)):
        add("orb."+axis, "Orb "+axis, "Saved desktop coordinate", default,
            "slider", min=-100000, max=100000, internal=True)
    add("island.position", "Position", "Align the island.", "Center",
        "select", ("Left", "Center", "Right", "Custom"))
    add("island.edge_margin_px", "Edge margin", "Inset from the top and aligned side.", 0,
        "slider", min=0, max=64, unit=" px")
    add("island.monitor", "Monitor", "Choose where to show the island.", "Main display",
        "select", ("Main display", "Every screen"))
    group = "Interaction"
    add("island.hidden_until_hover", "Hide until hover", "Keep a 4 px indicator at the top.", False)
    add("island.open_delay_ms", "Open delay", "Extra grace applies over browsers.", 85,
        "slider", min=0, max=400, unit=" ms")
    add("island.reverse_scroll", "Reverse scroll", "Invert lists, tabs and volume.", False)
    add("island.animation_speed", "Animation speed", "Adjust transitions.", "Normal",
        "segmented", ("Relaxed", "Normal", "Quick"))
    group = "Live notices"
    add("island.hud_volume", "Volume", "Show changes to volume and mute.", True)
    add("island.hud_brightness", "Brightness", "Show supported display adjustments.", True)
    add("island.hud_battery", "Battery", "Show charging and low power alerts.", True)
    group = "Interaction"
    add("island.auto_close_enabled", "Auto-collapse", "Close the bar after inactivity.", True)
    add("island.auto_close_sec", "Auto-collapse delay", "Seconds before the bar collapses.", 3.0,
        "slider", min=1.0, max=15.0, step=0.5, unit=" s")
    add("island.pinned_tools", "Pinned bar tools", "Tools shown directly on the main bar; the rest live under More.",
        ["Shelf","Media","Focus","Notes"],"checklist",
        options=("Shelf","Media","Focus","Clipboard","OCR","Pin","Notes","Eyedropper","Markup","Settings"))
    add("island.media_progress_style", "Progress style", "Style the media progress bar.", "Wave Bar",
        "segmented", ("Wave Bar", "Minimal Line", "Segmented"))
    category, group = "Dock", "Desktop shell"
    add("dock.enabled","Enable Dock","Show the floating radial dock.",False)
    add("shell.mode","Active shell","Choose the floating wheel or top bar.","bar","segmented",("dock","bar"), internal=True)
    group = "Floating dock"
    add("dock.orb_size","Orb size","Diameter of the resting dock.",52,"slider",min=44,max=68,unit=" px")
    add("dock.wheel_size","Wheel size","Diameter of all radial menus.",270,"slider",min=220,max=360,unit=" px")
    add("dock.hub_gap_px","Dock-to-wheel gap","Space between the center hub and the wedges.",14,
        "slider",min=4,max=32,unit=" px")
    add("dock.visible_wedges", "Visible options", "Items shown at once in paged wheels.", 6,
        "segmented", (4, 6, 8))
    add("dock.auto_close_enabled", "Auto-close", "Close the wheel after inactivity.", True)
    add("dock.auto_close_sec", "Auto-close delay", "Seconds before the wheel closes.", 3.0,
        "slider", min=1.0, max=15.0, step=0.5, unit=" s")
    add("dock.opacity","Idle opacity","Brightens on hover.",90,"slider",min=40,max=100,unit="%")
    add("dock.snap","Snap to screen edges","Move to the nearest edge after dragging.",False)
    add("dock.scroll","Scroll direction","Page through Shelf and Clipboard.","Natural","select",("Natural","Reversed"))
    add("shelf.watch_downloads","Watch Downloads","Hold newly saved files from your Downloads folder on the Shelf.",True)
    add("dock.pinned_tools","Pinned dock tools","Tools shown directly on the main wheel; the rest live under More.",
        ["Shelf","Media","Focus","Clipboard","Notes"],"checklist",
        options=("Shelf","Media","Focus","Clipboard","OCR","Pin","Notes","Eyedropper","Markup","Settings"))
    add("dock.media_progress_style", "Progress style", "Style the circular media bar.", "Circular Ring",
        "segmented", ("Circular Ring", "Segmented Arc", "Thick Glow Arc"))
    category, group = "Tools", "Focus Timer"
    add("tools.timer_ring", "Ring", "Play a sound at the end of each phase.", True)
    add("tools.timer_ringtone", "Ringtone", "Use the bell or a local WAV file.", "builtin", "file_picker")
    group = "File Shelf"
    add("tools.shelf_preset_kb", "Compression target", "Initial size for each selected file.", "2 MB",
        "segmented", ("500 KB", "1 MB", "2 MB"), internal=True)
    add("tools.shelf_auto_copy", "Copy output", "Put finished files on the clipboard.", True)
    group = "OCR & Pins"
    add("tools.ocr_auto_copy", "Copy recognized text", "Copy screen text after recognition.", True)
    add("tools.pin_default_opacity", "Pin opacity", "Starting opacity of new reference pins.", 95,
        "slider", min=35, max=100, unit="%")
    group = "Screen tools"
    add("screen.eyedropper_hotkey", "Eyedropper shortcut", "Global key for the eyedropper and ruler. Applies after restart.",
        "Alt+Shift+E", "select", HOTKEY_CHOICES["eyedropper"])
    add("screen.snip_hotkey", "Markup snip shortcut", "Global key for region capture with markup. Applies after restart.",
        "Alt+Shift+A", "select", HOTKEY_CHOICES["snip"])
    group = "Clipboard & Notes"
    add("tools.clipboard_limit", "History limit", "Keep this many recent clipboard items.", 50,
        "segmented", (50, 100))
    add("tools.clipboard_filter_sensitive", "Filter sensitive tokens", "Exclude likely secrets from history.", True)
    category, group = "Keys", "Global shortcuts"
    for shortcut, title in KEYS.items():
        add("keys." + shortcut, title, "System-wide shortcut", shortcut, "hotkey_info")
    category, group = "About", "First Startup"
    add("about.version", "App version", "Desktop preview", "Preview 6", "hotkey_info")
    add("about.path", "Local storage", "Settings, notes and history", str(DATA_DIR), "hotkey_info")
    return items
