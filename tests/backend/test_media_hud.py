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
        if not ok:
            self.skipTest("Alt+M is held by another process on this machine")
        user32.UnregisterHotKey(None, idx)

    def probe(self, name):
        import subprocess
        subprocess.run([sys.executable, "-m", "backend.workers.media_probe",
                        "WindowsProbe."+name], cwd=Path(__file__).resolve().parents[2],
                       check=True, timeout=55)

    def test_streams(self):
        self.probe("test_streams")

    def test_live_players(self):
        self.probe("test_live_players")

    def test_transport_paths(self):
        from backend.workers.media_controls import execute
        item = player("MSEdge")
        info = item.get_playback_info.return_value
        send = Mock(return_value=True)
        for status, verb in ((4, "pause"), (5, "play"), (3, "play")):
            info.playback_status = status
            method = getattr(item, "try_"+verb+"_async")
            method.return_value.get.return_value = True
            self.assertEqual(execute(item, "play_pause", send=send), verb)
            method.return_value.get.assert_called()
        send.assert_not_called()
        item.try_play_async.return_value.get.return_value = False
        item.try_toggle_play_pause_async.return_value.get.return_value = True
        self.assertEqual(execute(item, "play_pause", send=send), "toggle_play_pause")
        item.try_toggle_play_pause_async.side_effect = OSError()
        item.try_skip_next_async.return_value.get.return_value = False
        item.try_skip_previous_async.side_effect = RuntimeError()
        for command, key in (("play_pause", 0xB3), ("next_track", 0xB0), ("previous_track", 0xB1)):
            self.assertEqual(execute(item, command, send=send), f"SendInput/{key:#x}")
            send.assert_called_with(key)

    def test_modes_and_seek(self):
        # Keep the enum projection off the shared pytest/Qt thread.
        if "mode-probe" not in sys.argv:
            import subprocess
            subprocess.run([sys.executable, __file__, "mode-probe"], check=True, timeout=15)
            return
        from backend.workers.media_controls import execute
        item = player("Music")
        info = item.get_playback_info.return_value
        info.controls.is_shuffle_enabled = info.controls.is_repeat_enabled = False
        info.is_shuffle_active = False
        execute(item, "shuffle")
        item.try_change_shuffle_active_async.assert_called_once_with(True)
        self.assertIs(item.try_change_shuffle_active_async.call_args.args[0], True)
        for mode, expected in ((0, 2), (2, 1), (1, 0)):
            info.auto_repeat_mode = mode
            execute(item, "repeat")
            item.try_change_auto_repeat_mode_async.assert_called_with(expected)
            self.assertEqual(item.try_change_auto_repeat_mode_async.call_args.args[0].name,
                             ("NONE", "TRACK", "LIST")[expected])
        info.is_shuffle_active = info.auto_repeat_mode = None
        self.assertEqual(execute(item, "shuffle"), "shuffle")
        self.assertEqual(execute(item, "repeat"), "repeat")
        execute(item, "seek", 12.25)
        item.try_change_playback_position_async.assert_called_once_with(122500000)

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
    if sys.argv[1:] == ["mode-probe"]:
        MediaTests("test_modes_and_seek").test_modes_and_seek()
    else:
        unittest.main()

def test_track_loop():
    from backend.modules.media_hud import MediaHUD
    from backend.core.event_bus import ContextBus
    hud = MediaHUD()
    hud.on_load(ContextBus(), None, None)
    calls = []
    hud.send = lambda *args: calls.append(args)
    hud.page = True
    hud.state = dict(app_id="Edge", sessions=["Edge"], duration=10, position=8.8, playing=True)
    hud.on_event("media.loop", True)
    assert calls == [("seek", 0)]
    hud.schedule_loop()
    assert len(calls) == 1
    hud.on_event("media.loop", False)
    for change in (dict(playing=False), dict(duration=3), dict(position=1)):
        hud.state = dict(app_id="Edge", sessions=["Edge"], duration=10, position=9, playing=True) | change
        hud.on_event("media.loop", True)
        hud.on_event("media.loop", False)
    assert len(calls) == 1 and hud.loop_timer is None
    hud.on_unload()
