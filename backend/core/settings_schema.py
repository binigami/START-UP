"""Declarative desktop preferences. Options are stored as their typed values."""
from backend.core.paths import DATA_DIR

KEYS = {
    "Ctrl+Alt+Shift+P": "Show or hide island", "Alt+O": "Grab text", "Alt+P": "Pin screen",
    "Alt+M": "Media", "Alt+T": "Focus", "Alt+N": "Notes",
}


def desktop_schema():
    items = []

    def add(key, title, description, default, control="toggle", options=(), **extra):
        items.append(dict(key=key, category=category, group=group, title=title,
                          description=description, default=default, control=control,
                          options=options, **extra))

    category, group = "General", "Desktop"
    add("general.startup", "Launch at startup", "Start the island when you sign in.", False)
    add("general.slim", "Slim strip", "Shrink the resting pill over maximized windows.", False)
    add("general.open", "Default open view", "Choose what opens when you click the pill.",
        "Shelf", "select", ("Last tab", "Shelf", "Media", "Focus"))
    category, group = "Appearance & Island", "Placement"
    add("island.shape", "Pill shape", "Round both ends or attach a flat top.", "Island",
        "segmented", ("Island", "Notch"))
    add("island.position", "Horizontal position", "Anchor on the primary screen.", "Center",
        "segmented", ("Left", "Center", "Right"))
    add("island.offset", "Distance from top", "Leave space above the island.", 2,
        "slider", min=0, max=24, unit=" px")
    add("island.motion", "Animation motion", "Reduce movement when changing views.", "Fluid",
        "segmented", ("Fluid", "Reduced"))
    category, group = "Tools", "Focus Timer"
    add("focus.ring_enabled", "Ring", "Play a sound at the end of each phase.", True)
    add("focus.ringtone", "Ringtone", "Use the bell or a local WAV file.", "", "file_picker")
    group = "File Shelf"
    add("shelf.target", "Compression target", "Initial size for each selected file.", "2 MB",
        "select", ("500 KB", "1 MB", "2 MB"))
    add("shelf.copy", "Copy output", "Put finished files on the clipboard.", True)
    group = "OCR & Pins"
    add("ocr.copy", "Copy recognized text", "Copy screen text after recognition.", True)
    add("tools.pin_opacity", "Pin opacity", "Starting opacity of new reference pins.", 100,
        "slider", min=35, max=100, unit="%")
    group = "Clipboard & Notes"
    add("history.limit", "History limit", "Keep this many recent clipboard items.", 100,
        "segmented", (50, 100))
    add("history.filter", "Filter sensitive tokens", "Exclude likely secrets from history.", True)
    category, group = "Keys", "Global shortcuts"
    for shortcut, title in KEYS.items():
        add("keys." + shortcut, title, "System-wide shortcut", shortcut, "hotkey_info")
    category, group = "About", "First Startup"
    add("about.version", "App version", "Desktop preview", "Preview 6", "hotkey_info")
    add("about.path", "Local storage", "Settings, notes and history", str(DATA_DIR), "hotkey_info")
    return items
