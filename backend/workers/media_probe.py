"""Isolated live Windows fixtures. Run with -m backend.workers.media_probe."""
import unittest
from backend.core.event_bus import ContextBus
from backend.modules.media_hud import MediaHUD
from backend.workers.media_sessions import artwork


class WindowsProbe(unittest.TestCase):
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
            from winrt.windows.storage.streams import RandomAccessStreamReference
            ref = RandomAccessStreamReference.create_from_stream(stream)
            self.assertEqual(base64.b64decode(artwork(ref)), png if data == png else b"")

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

        def trace(state):
            if state.get("ready"):
                print({k: state.get(k) for k in ("sessions", "app_id", "playing", "position",
                       "duration", "rate", "updated_at", "control_path")}, flush=True)
        self.addCleanup(hud.bus.subscribe("media.state", trace))
        hud.send("open")
        wait_for(lambda s: s["ready"])
        a = make()
        try:
            first = own(wait_for(lambda s: len(own(s)) == 1))[0]
            hud.select_session(first)
            wait_for(lambda s: s["app_id"] == first and s.get("playing"))
            hud.play_pause()
            wait_for(lambda s: s["app_id"] == first and not s["playing"])
            # Seek the muted fixture only, never another app or an existing tab.
            worker_pid = hud.process.pid
            for target in (2.25, 4.5, 1.75):
                from threading import Event
                done = Event()
                results = []

                def measured(state):
                    if state.get("action") == "seek" and state.get("requested") == target:
                        results.append((state, time.perf_counter()))
                        done.set()
                stop = hud.bus.subscribe("media.state", measured)
                try:
                    start = time.perf_counter()
                    hud.send("seek", target)
                    self.assertTrue(done.wait(5))
                    result, end = results[0]
                    print("SEEK", target, result["control_path"], result["control_ms"],
                          "ms WinRT,", round((end-start)*1000, 2), "ms round-trip", flush=True)
                    self.assertEqual(result["control_path"], "seek")
                    self.assertEqual(worker_pid, hud.process.pid)
                    wait_for(lambda _: abs(a.playback_session.position.total_seconds()-target) < .25)
                    print("PLAYER", a.playback_session.position.total_seconds(), flush=True)
                finally:
                    stop()
            hud.play_pause()
            wait_for(lambda s: s["app_id"] == first and s["playing"])
            # Exercise the deadline against our muted 30-second session alone.
            hud.on_event("media.open", None)
            hud.send("seek", 27.0)
            wait_for(lambda s: s["app_id"] == first and s.get("position", 0) >= 26.9)
            looped = Event()
            def restarted(snapshot):
                if (snapshot.get("app_id") == first and snapshot.get("action") == "seek"
                        and snapshot.get("requested") == 0 and snapshot.get("control_path") == "seek"):
                    looped.set()
            unsubscribe = hud.bus.subscribe("media.state", restarted)
            try:
                hud.on_event("media.loop", True)
                hud.on_event("media.close", None)
                self.assertTrue(looped.wait(5), "Loop did not seek the muted fixture")
                wait_for(lambda _: a.playback_session.position.total_seconds() < 2)
                print("LOOP observed", a.playback_session.position.total_seconds(), flush=True)
            finally:
                unsubscribe()
                hud.on_event("media.open", None)
                hud.on_event("media.loop", False)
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



if __name__ == "__main__":
    unittest.main(verbosity=2)
