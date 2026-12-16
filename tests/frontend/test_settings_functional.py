"""Runtime settings integration with an isolated preference database."""
import tempfile
import unittest
from pathlib import Path
from backend.core.paths import TEMP_DIR, ensure_safe_write_path
from backend.core.settings_store import SettingsStore
from backend.service import BackendService


from contextlib import contextmanager


@contextmanager
def isolated_service():
    with tempfile.TemporaryDirectory(dir=ensure_safe_write_path(TEMP_DIR)) as tmp:
        service = BackendService()
        from backend.core.database import Database
        service.db.close()
        service.db = service.registry.db = Database(Path(tmp)/"state.db")
        service.settings.close()
        store = SettingsStore(service.bus, Path(tmp)/"prefs.db")
        service.settings = service.config.settings = service.db.settings = store
        with service:
            yield service


class FunctionalSettings(unittest.TestCase):
    def test_desktop(self):
        from frontend.app import FrontendApp
        from PySide6.QtTest import QTest
        from PySide6.QtCore import Qt
        with isolated_service() as service:
            ui = FrontendApp(service)
            try:
                self.check_island(ui, service.settings, QTest, Qt)
            finally:
                ui.close()

    def check_island(self, ui, s, qt, Qt):
        w = ui.window
        self.assertEqual(s.get("appearance.distance_from_top"), 5)
        s.set("island.edge_margin", 40)
        for side in ("Left", "Center", "Right"):
            s.set("island.position", side)
            rect = w.screen_ref.geometry()
            gap = rect.width()-w.width()
            self.assertEqual(w.x()-rect.left(), {"Left":40, "Center":gap//2, "Right":gap-40}[side])
        s.set("appearance.shape", "Notch")
        self.assertEqual(w.y(), rect.top()+40)
        s.set("island.edge_margin_px",0)
        self.assertEqual(w.y(),rect.top())
        ui.open_settings()
        panel = ui.settings_window
        panel.select("Appearance")
        self.assertFalse(panel.rows["appearance.distance_from_top"].widget.isEnabled())
        s.set("appearance.shape", "Island")
        self.assertTrue(panel.rows["appearance.distance_from_top"].widget.isEnabled())
        s.set("appearance.distance_from_top", 21)
        self.assertEqual(w.y(), rect.top()+21)
        s.set("appearance.size_percent", 120)
        self.assertEqual(w.width(), round(196*1.2))
        s.set("appearance.open_size_percent", 110)
        w.drawer()
        qt.qWait(300)
        self.assertEqual(w.width(), round(560*1.2*1.1))
        s.set("a11y.text_size", "Default")
        before = w.title_label.font().pixelSize()
        s.set("a11y.text_size", "Large")
        self.assertGreater(w.title_label.font().pixelSize(), before)
        s.set("a11y.higher_contrast", "On")
        self.assertTrue(w.high_contrast)
        s.set("a11y.reduce_motion", "On")
        w.rest()
        self.assertTrue(w.reduced and w.breath.state() == w.breath.State.Stopped)
        s.set("island.hidden_until_hover", True)
        w.hovering = False
        w.update_strip()
        self.assertEqual(w.height(), 4)
        s.set("island.open_delay_ms", 230)
        self.assertIn(w.hover_timer.interval(), (230, 350))
        w.enterEvent(None)
        self.assertEqual(w.y(), rect.top(), "The sensor must stay under the pointer during hover delay")
        self.assertTrue(w.hover_timer.isActive())
        w.hover_open()
        self.assertEqual(w.machine.active[0], "expanded")
        w.leaveEvent(None)
        w.rest()
        s.set("island.hidden_until_hover", False)
        s.set("island.animation_speed", "Quick")
        self.assertEqual(w.motion.duration(), 145)
        s.set("island.reverse_scroll", True)
        self.assertEqual(w.scroll_delta(120), -120)
        s.set("a11y.keep_notices_longer", True)
        from backend.core.models import SurfaceCard
        w.tools.offer(SurfaceCard("Notice", ttl_ms=1500))
        self.assertGreater(w.machine.timer.remainingTime(), 2500)
        w.rest()
        self.check_runtime(ui, s, qt)
        panel.close()
        s.reset_all()
        self.assertEqual(w.y(), rect.top()+5)

    def check_runtime(self, ui, s, qt):
        from PySide6.QtGui import QPixmap
        from unittest.mock import patch
        w = ui.window
        monitor = w.runtime.monitor
        self.assertEqual(len(monitor.handles), 3)
        for kind in ("volume", "brightness", "battery"):
            key = "island.hud_"+kind
            s.set(key, False)
            def emit(value):
                if kind == "battery":
                    monitor.battery(value, False)
                else:
                    monitor.sample(kind, value)
            emit(60)
            emit(50)
            self.assertEqual(w.machine.active[0], "rest")
            s.set(key, True)
            emit(20)
            self.assertEqual(w.machine.active[1].status, kind)
            self.assertEqual(w.runtime.slider.isVisible(), kind != "battery")
            if kind != "battery":
                self.assertEqual(w.runtime.slider.value(), 20)
            w.rest()
        with patch("backend.core.window_context.maximized", return_value=True):
            w.hovering = False
            s.set("general.slim_under_maximized", False)
            self.assertNotEqual(w.height(), 26)
            s.set("general.slim_under_maximized", True)
            self.assertEqual(w.height(), 26)
        w.power_changed(False)
        self.assertEqual(w.frame_ms, 33)
        s.set("appearance.motion_mode", "Fluid")
        self.assertEqual(w.frame_ms, 16)
        s.set("appearance.motion_mode", "Battery saver")
        self.assertEqual(w.frame_ms, 33)
        for name in s.schema["island.monitor"]["options"]:
            s.set("island.monitor", name)
            from frontend.island_screens import displays
            self.assertEqual(len(w.screens.mirrors), len(displays())-1 if name=="Every screen" else 0)
        s.set("island.monitor", "Main display")
        images = []
        for content in ("Nothing", "Minimal dot", "Clock & status", "Media & status"):
            s.set("appearance.resting_content", content)
            images.append(w.grab().toImage())
        self.assertTrue(all(a != b for a,b in zip(images,images[1:])))
        s.set("appearance.visualizer_style", "Pixels")
        self.assertNotEqual(images[-1], w.grab().toImage())
        s.set("appearance.resting_content", "Clock & status")
        for tab in ("Media", "Focus", "Last tab", "Shelf"):
            s.set("general.default_open_tab", tab)
            w.open_default()
            self.assertEqual(w.last_tab, "Focus" if tab=="Last tab" else tab)
            w.rest()
        s.set("tools.pin_default_opacity", 60)
        sample = QPixmap(120,80)
        sample.fill(0xff2277bb)
        ui.accept_crop("pin", sample)
        self.assertEqual(ui.board.items()[0].source, "pinboard")
        self.assertAlmostEqual(ui.pins[-1].windowOpacity(), .6, places=2)
        ui.pins[-1].close()
        w.drawer()
        w.show_view("compress")
        s.set("tools.shelf_preset_kb", "500 KB")
        popup = w.compress_popup
        for _ in range(150):
            if popup.bounds:
                break
            qt.qWait(30)
        self.assertEqual(popup.target_bytes(), round(popup.bounds["recommended_mb"]*1e6))
        self.assertEqual(popup.hint.text(),"Already near safe minimum size")
        popup.cancel.click()
        w.rest()
