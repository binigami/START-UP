"""Session boundary tests plus live read-only Windows probes."""
from pathlib import Path
import sys
import threading
import unittest
from unittest.mock import Mock

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from backend.core.event_bus import ContextBus
from backend.core.module_registry import ModuleRegistry
from backend.modules.media_hud import MediaHUD, clamp
from backend.workers.media_sessions import Sessions, artwork, metadata
from backend.service import BackendService
from backend.workers.media_devices import devices


def player(name):
    item = Mock(source_app_user_model_id=name)
    item.try_get_media_properties_async.return_value.get.return_value = Mock(
        title=name, artist=None, thumbnail=None)
    return item


class MediaTests(unittest.TestCase):
    def test_sessions(self):
        m, a, b = Mock(), player("Edge"), player("Music")
        m.get_sessions.return_value = []
        m.get_current_session.return_value = a
        sessions = Sessions(m, lambda: None)
        self.assertFalse(sessions.snapshot()["sessions"])
        m.get_sessions.return_value = [a]
        self.assertEqual(sessions.snapshot()["app_id"], "Edge")
        m.get_sessions.return_value.append(b)
        sessions.snapshot()
        sessions.select("Music")
        self.assertEqual(sessions.snapshot()["title"], "Music")
        for action in ("play_pause", "next_track", "previous_track"):
            sessions.transport(action)
        b.try_skip_next_async.assert_called_once()
        b.try_skip_previous_async.assert_called_once()
        b.try_toggle_play_pause_async.assert_called_once()
        b.get_playback_info.side_effect = OSError()
        sessions.snapshot()
        m.get_sessions.return_value.remove(b)
        self.assertEqual(sessions.snapshot()["app_id"], "Edge")
        b.remove_media_properties_changed.assert_called()
        m.get_sessions.return_value.clear()
        sessions.snapshot()
        sessions.transport("play_pause")
        sessions.close()
        m.remove_sessions_changed.assert_called_once()
        a.remove_playback_info_changed.assert_called()

    def test_data(self):
        for name in (None, "", "a"*500, "پاکستان \U0001f3b5"):
            self.assertEqual(metadata(Mock(title=name, artist=None, thumbnail=None))["title"], name or "")
        for invalid in (None, b"", b"broken"):
            self.assertFalse(artwork(invalid))

    def test_zero_players(self):
        m = Mock()
        m.get_sessions.return_value = []
        m.get_current_session.return_value = None
        sessions = Sessions(m, lambda: None)
        self.assertEqual(sessions.snapshot(), dict(app_id="", sessions=[], playing=False,
            can_toggle=False, can_next=False, can_previous=False, title="", artist="", art=""))

    def test_metadata_truncation_and_whitespace(self):
        self.assertEqual(metadata(Mock(title="a" * 600, artist=None, thumbnail=None))["title"], "a" * 512)
        self.assertEqual(metadata(Mock(title="  spaced   title  ", artist="x   y", thumbnail=None))["title"], "spaced title")
        self.assertEqual(metadata(Mock(title="new\nlines\tand\rvarious", artist=None, thumbnail=None))["title"], "new lines and various")
        self.assertEqual(metadata(Mock(title="a" * 600, artist="b" * 900, thumbnail=None))["artist"], "b" * 512)

    def test_artwork_oversize(self):
        ref = Mock()
        stream = Mock(size=512 * 1024 + 1)
        ref.open_read_async.return_value.get.return_value = stream
        self.assertEqual(artwork(ref), "")
        ref2 = Mock()
        stream2 = Mock(size=0)
        ref2.open_read_async.return_value.get.return_value = stream2
        self.assertEqual(artwork(ref2), "")

    def test_clamp_edge_values(self):
        self.assertEqual(clamp(None), 0)
        self.assertEqual(clamp("nan"), 0)
        self.assertEqual(clamp("inf"), 0)
        self.assertEqual(clamp("not-a-number"), 0)
        self.assertEqual(clamp(50.7), 51)
        self.assertEqual(clamp(-0.4), 0)

    def test_event_bus_unsubscribe(self):
        bus = ContextBus()
        received = []
        stop = bus.subscribe("media.state", received.append)
        bus.publish("media.state", {"a": 1})
        self.assertEqual(received, [{"a": 1}])
        stop()
        bus.publish("media.state", {"b": 2})
        self.assertEqual(received, [{"a": 1}])
        stop()
        stop()

    def test_alt_m_binding_unique(self):
        service = BackendService()
        try:
            count = sum(1 for modifiers, vk, _ in service.hotkeys.bindings
                        if modifiers == 1 and vk == ord("M"))
            self.assertEqual(count, 1, "Alt+M must be bound exactly once")
        finally:
            service.close()

    def test_alt_m_no_conflict(self):
        import ctypes
        from ctypes import wintypes
        user32 = ctypes.windll.user32
        idx = 999
        ok = bool(user32.RegisterHotKey(None, idx, 1 | 0x4000, ord("M")))
        self.assertTrue(ok, "Alt+M is held by another process on this machine")
        user32.UnregisterHotKey(None, idx)

    def test_streams(self):
        from winrt.windows.storage.streams import InMemoryRandomAccessStream, DataWriter
        import base64
        png = base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=")
        for data in (b"", b"broken image", png, bytes(524289)):
            stream = InMemoryRandomAccessStream()
            writer = DataWriter(stream)
            writer.write_bytes(data)
            writer.store_async().get()
            writer.detach_stream()
            stream.seek(0)
            ref = Mock()
            ref.open_read_async.return_value.get.return_value = stream
            self.assertEqual(base64.b64decode(artwork(ref)), png if data == png else b"")

    def test_rapid_close(self):
        hud = MediaHUD()
        hud.on_load(ContextBus(), None, None)
        for _ in range(20):
            hud.send("open")
            hud.stop()
        hud.on_unload()
        self.assertFalse(hud.threads)
        self.assertIsNone(hud.process)

    def test_bursts_and_missing_devices(self):
        self.assertEqual(list(map(clamp, (-25, 0, 50, 100, 150))), [0, 0, 50, 100, 100])
        def unavailable(*args):
            raise OSError()
        state = devices("volume", 75, unavailable, unavailable)
        self.assertFalse(state["volume_supported"] or state["brightness_supported"])
        hud = MediaHUD()
        commands = []
        hud.send = lambda *args: commands.append(args)
        def burst():
            for n in range(-25, 151):
                hud.set_volume(n)
                hud.set_brightness(n)
                hud.toggle_mute()
        threads = [threading.Thread(target=burst) for _ in range(4)]
        for t in threads:
            t.start()
        for t in threads:
            t.join()
        self.assertEqual(len(commands), 4*176*3)
        self.assertTrue(all(0 <= args[1] <= 100 for args in commands if len(args)>1))

    def test_live_players(self):
        import time
        import io
        import wave
        from winrt.windows.media.control import GlobalSystemMediaTransportControlsSessionManager as Manager
        from winrt.windows.media.playback import MediaPlayer
        from winrt.windows.media.core import MediaSource
        from winrt.windows.storage.streams import InMemoryRandomAccessStream, DataWriter

        manager = Manager.request_async().get()
        if any("python" in s.source_app_user_model_id.lower() for s in manager.get_sessions()):
            self.skipTest("An unrelated Python media session is already active")

        def make():
            stream = InMemoryRandomAccessStream()
            self.addCleanup(stream.close)
            data = io.BytesIO()
            with wave.open(data, "wb") as wav:
                wav.setparams((1, 2, 8000, 0, "NONE", "NONE"))
                wav.writeframes(bytes(480000))
            writer = DataWriter(stream)
            writer.write_bytes(data.getvalue())
            writer.store_async().get()
            writer.detach_stream()
            stream.seek(0)
            instance = MediaPlayer()
            instance.is_muted = True
            instance.source = MediaSource.create_from_stream(stream, "audio/wav")
            instance.play()
            return instance

        hud = MediaHUD()
        hud.on_load(ContextBus(), None, None)
        self.addCleanup(hud.on_unload)

        def own(state):
            return [n for n in state["sessions"] if "python" in n.lower()]

        def wait_for(predicate):
            end = time.monotonic()+8
            while time.monotonic() < end:
                state = hud.get_state()
                if predicate(state):
                    return state
                time.sleep(.05)
            self.fail("Timed out waiting for Windows session change")

        hud.send("open")
        wait_for(lambda s: s["ready"])
        a = make()
        try:
            first = own(wait_for(lambda s: len(own(s)) == 1))[0]
            hud.select_session(first)
            wait_for(lambda s: s["app_id"] == first and s.get("playing"))
            hud.play_pause()
            wait_for(lambda s: s["app_id"] == first and not s["playing"])
            hud.play_pause()
            wait_for(lambda s: s["app_id"] == first and s["playing"])
            b = make()
            try:
                second = own(wait_for(lambda s: len(own(s)) == 2))[1]
                hud.select_session(second)
                wait_for(lambda s: s["app_id"] == second)
            finally:
                b.close()
            wait_for(lambda s: len(own(s)) == 1)
        finally:
            a.close()
        wait_for(lambda s: not own(s))

    def test_lifecycle(self):
        bus = ContextBus()
        config = Mock()
        config.get.return_value = ["media_hud"]
        for _ in range(3):
            registry = ModuleRegistry(bus, None, config)
            registry.start()
            ready = threading.Event()
            stop = bus.subscribe("media.state", lambda s: ready.set() if s.get("ready") else None)
            try:
                self.assertEqual(len(registry.loaded), 1)
                bus.publish("media.open", None)
                self.assertTrue(ready.wait(15), bus.get_latest("media.state"))
                hud = registry.loaded[0]
                state = hud.get_state()
                print("Live sessions", len(state["sessions"]), "volume", hud.get_volume(),
                      "brightness", hud.get_brightness())
                self.assertTrue(state["manager_available"])
            finally:
                stop()
                registry.close()
            self.assertFalse(any(bus._listeners.values()))
            self.assertIsNone(hud.process)


if __name__ == "__main__":
    unittest.main()
