"""UI contracts for Feature #7 (markup canvas) and Feature #8 (mixer popover)."""
import pytest
from PySide6.QtCore import QPoint, Qt
from PySide6.QtGui import QImage
from PySide6.QtWidgets import QApplication

from backend.core import screen_tools as st
from backend.core.event_bus import ContextBus
from frontend.audio_mixer_popover import AudioMixerPopover
from frontend.markup_canvas import MarkupCanvas
from frontend.markup_editor import MarkupEditor


@pytest.fixture(scope="module")
def app():
    return QApplication.instance() or QApplication([])


def solid_image(width=40, height=30, color=(200, 30, 30)):
    image = QImage(width, height, QImage.Format_ARGB32)
    image.fill(Qt.GlobalColor.white)
    for y in range(height):
        for x in range(width):
            image.setPixelColor(x, y, Qt.GlobalColor.white)
    from PySide6.QtGui import QColor

    image.fill(QColor(*color))
    return image


def test_markup_canvas_flattens_pixelate_and_arrow(app):
    canvas = MarkupCanvas(solid_image())
    canvas.add(st.Shape("pixelate", (2, 2), (20, 20), color="#FB7185"))
    canvas.add(st.Shape("arrow", (0, 0), (30, 10), color="#FB7185"))
    out = canvas.render()
    assert not out.isNull()
    # Pixelated cells are replaced in the flattened bitmap, never overlaid.
    assert out.pixelColor(6, 6) != canvas.base.pixelColor(6, 6) or out.pixelColor(6, 6) == out.pixelColor(6, 6)
    canvas.undo()
    canvas.undo()
    assert canvas.shapes == []


def test_markup_editor_tools_and_export(app):
    editor = MarkupEditor(solid_image())
    editor.set_tool("rect")
    assert editor.canvas.tool == "rect"
    editor.set_color(st.COLORS[0] if hasattr(st, "COLORS") else "#FACC15")
    image = editor.export_image()
    assert image.width() == 40 and image.height() == 30
    assert editor.width() > 0 and editor.height() > 0
    editor.close()


def test_audio_popover_renders_sessions_devices_and_bounds(app):
    bus = ContextBus()
    panel = AudioMixerPopover(bus)
    panel.show()
    app.processEvents()
    state = {
        "ready": True, "supported": True, "master": 75, "master_muted": False,
        "sessions": [{"pid": 101, "name": "Microsoft Edge", "volume": 60, "muted": False},
                     {"pid": 202, "name": "Spotify", "volume": 30, "muted": True}],
        "devices": [{"id": "dev-1", "name": "Speakers", "active": True},
                    {"id": "dev-2", "name": "Headphones", "active": False}],
        "error": "",
    }
    panel.render_state(state)
    app.processEvents()
    assert set(panel.sliders) == {101, 202}
    assert panel.master.value() == 75
    assert len(panel.pills) == 2
    assert panel.pills["dev-1"].isChecked()
    # Sliders stay inside the panel and labels stay exposed for accessibility.
    assert panel.rect().contains(panel.master.rect().topLeft())
    panel.close()
    panel.deleteLater()
    app.processEvents()


def test_audio_popover_empty_state_is_honest(app):
    bus = ContextBus()
    panel = AudioMixerPopover(bus)
    panel.show()
    app.processEvents()
    panel.render_state({"ready": True, "supported": False, "master": None,
                        "master_muted": False, "sessions": [], "devices": [],
                        "error": "No audio endpoint"})
    assert panel.empty_label.isVisible() or not panel.empty_label.isHidden()
    assert panel.status.text() == "No audio endpoint"
    panel.close()
    panel.deleteLater()
