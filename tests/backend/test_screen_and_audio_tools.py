"""Backend contracts for Feature #7 (screen tools) and Feature #8 (audio mixer)."""
import sys

import pytest

from backend.core import screen_tools as st
from backend.core.event_bus import ContextBus
from backend.modules.audio_mixer import AudioMixer, clamp as audio_clamp


# ------------------------------------------------------------------ colours

def test_hex_round_trip_and_clamping():
    assert st.to_hex(255, 0, 16) == "#FF0010"
    assert st.parse_hex("#FF0010") == (255, 0, 16)
    assert st.parse_hex("38bdf8") == (56, 189, 248)
    assert st.to_hex(999, -5, 12) == "#FF000C"
    assert st.describe(56, 189, 248) == {
        "hex": "#38BDF8", "rgb": "rgb(56, 189, 248)", "hsl": "hsl(198, 93%, 60%)"}
    with pytest.raises(ValueError):
        st.parse_hex("#FFF")


def test_readable_on_picks_contrast_and_recent_dedupes():
    assert st.readable_on(255, 255, 255) == "#0B1220"
    assert st.readable_on(0, 0, 0) == "#F8FAFC"
    recent = st.RecentColors(limit=3)
    recent.add((1, 2, 3))
    recent.add((4, 5, 6))
    recent.add((1, 2, 3))
    assert recent.items() == ((1, 2, 3), (4, 5, 6))
    recent.clear()
    assert recent.items() == ()


# -------------------------------------------------------------------- ruler

def test_measure_math_and_snap():
    m = st.measure((100, 100), (130, 140))
    assert (m.dx, m.dy, m.distance) == (30, 40, 50.0)
    assert m.ratio == "3:4"
    assert st.measurement_text(m) == "ΔX 30   ΔY 40   50.0 px   3:4"
    assert st.measure((0, 0), (0, 0)).ratio == "n/a"
    assert st.snap_axis((10, 10), (90, 20)) == (90, 10)
    assert st.snap_axis((10, 10), (15, 80)) == (10, 80)
    assert st.aspect_text(1920, 1080) == "16:9"
    assert st.aspect_text(1000, 333) == "3.00:1"


def test_markup_geometry_helpers():
    assert st.normalize_rect((10, 20), (4, 8)) == (4, 8, 6, 12)
    assert st.clip_rect((-5, -5, 20, 20), 10, 10) == (0, 0, 10, 10)
    cells = list(st.block_cells((0, 0, 25, 12), block=10))
    assert cells[0] == (0, 0, 10, 10) and cells[-1] == (20, 10, 5, 2)
    left, right = st.arrow_head((0, 0), (100, 0), size=10)
    assert left[0] < 100 and right[0] < 100 and left[1] != right[1]
    with pytest.raises(ValueError):
        st.Shape("scribble", (0, 0), (1, 1))


def test_hotkey_parsing_and_unique_png_export(tmp_path):
    assert st.parse_hotkey("Alt+Shift+E") == (5, ord("E"))
    assert st.parse_hotkey("Alt+Shift+A") == (5, ord("A"))
    assert st.parse_hotkey("Off") is None
    assert st.parse_hotkey("bogus") is None
    first = st.unique_png_path(tmp_path)
    first.write_bytes(b"png")
    second = st.unique_png_path(tmp_path)
    assert first != second and second.exists() is False


def test_heavy_imports_stay_out_of_the_resident_process():
    assert "pycaw" not in sys.modules
    assert "comtypes" not in sys.modules
    assert "PIL" not in sys.modules
    assert "fitz" not in sys.modules


# ------------------------------------------------------------------- mixer

def test_audio_clamp_bounds():
    assert audio_clamp(150) == 100
    assert audio_clamp(-3) == 0
    assert audio_clamp("42") == 42
    assert audio_clamp(None) is None
    assert audio_clamp(float("nan")) is None


def test_audio_mixer_module_validates_and_stays_idle():
    bus = ContextBus()
    received = []
    bus.subscribe("audio.state", received.append)
    module = AudioMixer()
    module.on_load(bus, None, None)
    # Malformed payloads are ignored without launching the COM worker.
    module.on_event("audio.set_volume", ["not-a-pid", 50])
    module.on_event("audio.set_volume", [True, 50])
    module.on_event("audio.set_master", "loud")
    module.on_event("audio.set_device", "")
    assert module.channel is None
    module.on_event("audio.close", None)
    assert module.channel is None
    assert received[-1]["sessions"] == []
    module.on_unload()


def test_audio_label_mapping():
    from backend.workers.audio_mixer_worker import label_for

    assert label_for(r"C:\Program Files\Google\Chrome\Application\chrome.exe") == "Google Chrome"
    assert label_for(r"C:\Windows\System32\msedge.exe") == "Microsoft Edge"
    assert label_for("", 0) == "System Sounds"
    assert label_for("unknownapp.exe", 42) == "Unknownapp"
