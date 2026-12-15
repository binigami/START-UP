"""Media commands and snapshots. The Windows runtime stays in a page-scoped child."""
from threading import RLock, Thread, Timer
from time import monotonic, time
from backend.core.models import ModuleCapabilities
from backend.modules.base import BaseModule


def clamp(value):
    try:
        return max(0, min(100, round(float(value))))
    except (TypeError, ValueError, OverflowError):
        return 0


def empty():
    return dict(ready=False, sessions=[], app_id="", volume=None, brightness=None,
                volume_supported=False, brightness_supported=False)


class MediaHUD(BaseModule):
    commands = ("loop", "ambient", "open", "close", "select", "volume", "brightness", "mute",
                "play_pause", "previous_track", "next_track", "seek", "shuffle", "repeat", "refresh")

    def __init__(self):
        self.lock = RLock()
        self.state = empty()
        self.process = None
        self.channel = None
        self.threads = set()
        self.closed = False
        self.launch = RLock()
        self.ambient = self.page = self.loop_enabled = False
        self.loop_timer = None
        self.next_seek = 0.
        self.loop_session = ""
        self.seek_anchor = None

    def capabilities(self):
        return ModuleCapabilities("media_hud", tuple("media."+key for key in self.commands))

    def on_load(self, bus, db, config):
        self.bus = bus
        self.closed = False

    def on_drop(self, payload):
        return False

    def on_event(self, topic, payload):
        action = topic.split(".")[1]
        if action == "loop":
            with self.lock:
                self.loop_enabled = bool(payload and self.state.get("app_id"))
                self.loop_session = self.state.get("app_id")
                self.schedule_loop()
                self.bus.publish("media.state", self.get_state())
            return
        if action in ("ambient", "open", "close"):
            if action == "ambient":
                self.ambient = bool(payload)
            else:
                self.page = action == "open"
            if not (self.page or self.ambient or self.loop_enabled):
                self.stop()
            elif self.channel is None:
                self.send("open")
            elif action == "open":
                self.send("refresh")
        elif action in ("volume", "brightness"):
            self.send(action, clamp(payload))
        else:
            self.send(action, payload)

    def get_state(self):
        with self.lock:
            return dict(self.state, loop_enabled=self.loop_enabled, sessions=list(self.state["sessions"]))

    def get_volume(self):
        return self.get_state()["volume"]

    def get_brightness(self):
        return self.get_state()["brightness"]

    @property
    def volume_supported(self):
        return self.state["volume_supported"]

    @property
    def brightness_supported(self):
        return self.state["brightness_supported"]

    def set_volume(self, percent):
        self.send("volume", clamp(percent))

    def set_brightness(self, percent):
        self.send("brightness", clamp(percent))

    def toggle_mute(self):
        self.send("mute")

    def select_session(self, app_id):
        self.send("select", app_id)

    def play_pause(self):
        self.send("play_pause")

    def next_track(self):
        self.send("next_track")

    def previous_track(self):
        self.send("previous_track")

    def send(self, action, value=None):
        from queue import Queue
        with self.lock:
            if self.closed:
                return
            if self.channel is None:
                self.channel = Queue()
                thread = Thread(target=self._run, args=(self.channel,), daemon=True, name="Media channel")
                self.threads.add(thread)
                thread.start()
                if action == "open":
                    return
            self.channel.put((action, value))

    def schedule_loop(self):
        """Schedule a single deadline from each timeline event, even with the drawer closed."""
        with self.lock:
            if self.loop_timer:
                self.loop_timer.cancel()
                self.loop_timer = None
            s = self.state
            duration = s.get("duration") or 0
            if not self.loop_enabled or self.closed or not s.get("playing") or duration <= 3:
                return
            rate = s.get("rate", 1)
            if not rate or rate <= 0:
                return
            age = max(0, time() - (s.get("updated_at") or time()))
            delay = (duration - (s.get("position") or 0) - 1.2)/rate - age
            if delay <= 0.000001 and monotonic() >= self.next_seek:
                self.next_seek = monotonic()+2
                self.send("seek", 0)
                return
            def restart():
                with self.lock:
                    if self.loop_timer is timer and self.loop_enabled and not self.closed:
                        self.loop_timer = None
                        self.next_seek = monotonic()+2
                        self.send("seek", 0)
            if delay > 0:
                timer = Timer(max(delay, self.next_seek-monotonic()), restart)
                timer.daemon = True
                self.loop_timer = timer
                timer.start()

    def stop(self):
        with self.lock:
            self.loop_enabled = False
            self.schedule_loop()
            if self.channel is not None:
                self.channel.put(None)
                self.channel = None
            self.seek_anchor = None
            self.state = empty()
            self.bus.publish("media.state", self.get_state())

    def _publish(self, channel, state):
        with self.lock:
            if self.channel is channel:
                # Some players acknowledge seeks but retain the old timeline until
                # a subsequent playback event. Keep the accepted position meanwhile.
                track = (state.get("app_id"), state.get("title"), state.get("duration"))
                stamp = state.get("updated_at") or 0
                if state.get("control_path") == "seek" and state.get("requested") is not None:
                    self.seek_anchor = track, stamp, time(), state["requested"]
                if self.seek_anchor:
                    identity, old_stamp, when, target = self.seek_anchor
                    if identity != track or stamp > old_stamp:
                        self.seek_anchor = None
                    else:
                        state = dict(state, position=target, updated_at=when)
                self.state = state
                if self.loop_enabled and state.get("app_id") != self.loop_session:
                    self.loop_enabled = False
                    if not self.page and not self.ambient:
                        self.stop()
                        return
                self.schedule_loop()
                self.bus.publish("media.state", self.get_state())

    def _run(self, channel):
        from threading import current_thread
        with self.launch:
            with self.lock:
                if self.channel is not channel:
                    self.threads.discard(current_thread())
                    return
            self._serve(channel)

    def _serve(self, channel):
        import json
        import logging
        import os
        import subprocess
        import sys
        from threading import current_thread
        from backend.core.paths import ROOT_DIR, TEMP_DIR, ensure_safe_write_path
        proc = None
        writer = None

        def write():
            try:
                while (command := channel.get()) is not None:
                    proc.stdin.write(json.dumps(command)+"\n")
                    proc.stdin.flush()
            except (ValueError, OSError):
                pass
            finally:
                try:
                    proc.stdin.close()
                except OSError:
                    pass
                # Bound teardown even if a player stalls in a native callback.
                try:
                    proc.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    proc.terminate()

        try:
            env = dict(os.environ, PYTHONIOENCODING="utf-8", TMP=str(ensure_safe_write_path(TEMP_DIR)),
                       TEMP=str(TEMP_DIR), PYTHONPYCACHEPREFIX=str(ensure_safe_write_path(
                           r"D:\Caches\python\pycache")))
            proc = subprocess.Popen([sys.executable, "-m", "backend.workers.media_worker"],
                                    cwd=ROOT_DIR, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                    encoding="utf-8", creationflags=subprocess.CREATE_NO_WINDOW)
            with self.lock:
                if self.channel is channel:
                    self.process = proc
            writer = Thread(target=write, daemon=True, name="Media input")
            writer.start()
            for line in proc.stdout:
                self._publish(channel, json.loads(line))
        except Exception:
            logging.exception("Media channel failed")
        finally:
            channel.put(None)
            if proc:
                proc.stdout.close()
                if writer:
                    writer.join(1)
                try:
                    proc.wait(timeout=2)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    proc.wait()
            with self.lock:
                if self.process is proc:
                    self.process = None
                if self.channel is channel:
                    self._publish(channel, dict(empty(), unavailable=True))
                    self.channel = None
                self.threads.discard(current_thread())

    def on_unload(self):
        with self.lock:
            self.closed = True
            self.stop()
            threads = tuple(self.threads)
            proc = self.process
        for thread in threads:
            thread.join(4)
            if thread.is_alive() and proc and proc.poll() is None:
                proc.terminate()
                thread.join(2)
