"""Pure screen-tool maths: colour formats, ruler geometry, markup geometry, safe exports.

No Qt and no imaging libraries live here, so the numbers can be tested headless and
the frontend overlay only has to paint what this module computes.
"""
import colorsys
from collections import deque
from dataclasses import dataclass
from datetime import datetime
from math import atan2, cos, degrees, gcd, hypot, radians, sin

from backend.core.paths import SHOTS_DIR, ensure_safe_write_path

# Win32 RegisterHotKey modifier bits, kept here so the service stays tiny.
MOD_ALT, MOD_CONTROL, MOD_SHIFT = 1, 2, 4

# Hotkey choices exposed in Settings. "Off" skips registration entirely.
HOTKEY_CHOICES = {
    "eyedropper": ("Alt+Shift+E", "Alt+Shift+D", "Off"),
    "snip": ("Alt+Shift+A", "Alt+Shift+S", "Off"),
}
CAPTURE_MODES = ("ocr", "pin", "eyedrop", "ruler", "snip")


def parse_hotkey(text):
    """Turn 'Alt+Shift+E' into (modifiers, virtual-key). Returns None for Off/invalid."""
    if not isinstance(text, str) or text == "Off":
        return None
    parts = text.split("+")
    names = {"Alt": MOD_ALT, "Ctrl": MOD_CONTROL, "Shift": MOD_SHIFT}
    modifiers = 0
    for name in parts[:-1]:
        if name not in names:
            return None
        modifiers |= names[name]
    key = parts[-1]
    if not modifiers or len(key) != 1 or not key.isalnum():
        return None
    return modifiers, ord(key.upper())


# ---------------------------------------------------------------- colour formats

def clamp_channel(value):
    return max(0, min(255, int(value)))


def to_hex(r, g, b):
    return "#%02X%02X%02X" % (clamp_channel(r), clamp_channel(g), clamp_channel(b))


def parse_hex(text):
    """Inverse of to_hex. Accepts '#RRGGBB' or 'RRGGBB'."""
    value = text.strip().lstrip("#")
    if len(value) != 6:
        raise ValueError("Expected six hex digits")
    return tuple(int(value[i:i + 2], 16) for i in (0, 2, 4))


def to_rgb_text(r, g, b):
    return "rgb(%d, %d, %d)" % (clamp_channel(r), clamp_channel(g), clamp_channel(b))


def to_hsl(r, g, b):
    """Return (hue 0-359, saturation %, lightness %) as plain integers."""
    h, l, s = colorsys.rgb_to_hls(clamp_channel(r) / 255, clamp_channel(g) / 255, clamp_channel(b) / 255)
    return round(h * 360) % 360, round(s * 100), round(l * 100)


def to_hsl_text(r, g, b):
    h, s, l = to_hsl(r, g, b)
    return "hsl(%d, %d%%, %d%%)" % (h, s, l)


def describe(r, g, b):
    return dict(hex=to_hex(r, g, b), rgb=to_rgb_text(r, g, b), hsl=to_hsl_text(r, g, b))


def readable_on(r, g, b):
    """Black or white text, whichever contrasts better with the given swatch."""
    luma = 0.2126 * r + 0.7152 * g + 0.0722 * b
    return "#0B1220" if luma > 140 else "#F8FAFC"


class RecentColors:
    """Most-recent-first sampled colours. Session scoped, so nothing touches disk."""

    def __init__(self, limit=12):
        self.entries = deque(maxlen=limit)

    def add(self, rgb):
        rgb = tuple(clamp_channel(v) for v in rgb)
        if rgb in self.entries:
            self.entries.remove(rgb)
        self.entries.appendleft(rgb)
        return rgb

    def items(self):
        return tuple(self.entries)

    def clear(self):
        self.entries.clear()


# ---------------------------------------------------------------- pixel ruler

@dataclass(frozen=True, slots=True)
class Measurement:
    dx: int
    dy: int
    distance: float
    angle: float
    ratio: str


def aspect_text(width, height):
    """Reduced integer ratio such as 16:9, or a decimal ratio when the integers get silly."""
    width, height = abs(width), abs(height)
    if not width or not height:
        return "n/a"
    divisor = gcd(width, height)
    a, b = width // divisor, height // divisor
    if max(a, b) <= 99:
        return "%d:%d" % (a, b)
    return "%.2f:1" % (width / height)


def measure(a, b):
    """Signed delta, Euclidean distance (physical px), angle and aspect between two points."""
    # Round, don't truncate: scaled endpoints can land on x.9999 after DPI conversion.
    dx, dy = round(b[0] - a[0]), round(b[1] - a[1])
    return Measurement(dx, dy, round(hypot(dx, dy), 2), round(degrees(atan2(-dy, dx)), 1), aspect_text(dx, dy))


def snap_axis(a, b):
    """Constrain b to the dominant axis from a (used while Shift is held)."""
    dx, dy = b[0] - a[0], b[1] - a[1]
    return (b[0], a[1]) if abs(dx) >= abs(dy) else (a[0], b[1])


def measurement_text(m):
    return "ΔX %d   ΔY %d   %.1f px   %s" % (abs(m.dx), abs(m.dy), m.distance, m.ratio)


# ---------------------------------------------------------------- markup geometry

SHAPE_KINDS = ("arrow", "rect", "highlight", "pixelate", "text")


@dataclass(frozen=True, slots=True)
class Shape:
    kind: str
    start: tuple
    end: tuple
    text: str = ""
    color: str = "#FB7185"

    def __post_init__(self):
        if self.kind not in SHAPE_KINDS:
            raise ValueError("Unknown shape " + self.kind)


def normalize_rect(a, b):
    """(x, y, w, h) with a positive size regardless of the drag direction."""
    x, y = min(a[0], b[0]), min(a[1], b[1])
    return x, y, abs(b[0] - a[0]), abs(b[1] - a[1])


def clip_rect(rect, width, height):
    """Intersect a normalized rect with the image so effects never read outside it."""
    x, y, w, h = rect
    x2, y2 = min(width, x + w), min(height, y + h)
    x, y = max(0, x), max(0, y)
    return x, y, max(0, x2 - x), max(0, y2 - y)


def arrow_head(start, end, size=14.0, spread=28.0):
    """The two barb points of an arrow head that ends at `end`."""
    angle = atan2(end[1] - start[1], end[0] - start[0])
    left, right = angle + radians(180 - spread), angle - radians(180 - spread)
    return ((end[0] + size * cos(left), end[1] + size * sin(left)),
            (end[0] + size * cos(right), end[1] + size * sin(right)))


def block_cells(rect, block=10):
    """Cells that tile a rect for the pixelate tool. The last row/column may be smaller."""
    x, y, w, h = rect
    block = max(2, int(block))
    for top in range(y, y + h, block):
        for left in range(x, x + w, block):
            yield left, top, min(block, x + w - left), min(block, y + h - top)


# ---------------------------------------------------------------- safe export

def unique_png_path(directory=SHOTS_DIR, now=None):
    """A collision-free .png under an approved drive. Never overwrites an earlier snip."""
    stamp = (now or datetime.now()).strftime("%Y%m%d_%H%M%S")
    folder = ensure_safe_write_path(directory)
    folder.mkdir(parents=True, exist_ok=True)
    candidate, n = folder / ("snip_%s.png" % stamp), 0
    while candidate.exists():
        n += 1
        candidate = folder / ("snip_%s_%d.png" % (stamp, n))
    return ensure_safe_write_path(candidate)
