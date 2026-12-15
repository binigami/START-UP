"""Media commands and snapshots. The Windows runtime stays in a page-scoped child."""
from threading import RLock, Thread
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
    commands = ("ambient", "open", "close", "select", "volume", "brightness", "mute",
                "play_pause", "previous_track", "next_track", "seek", "shuffle", "repeat", "refresh")

    def __init__(self):
        self.lock = RLock()
        self.state = empty()
        self.process = None
        self.channel = None
        self.threads = set()
        self.closed = False
        self.launch = RLock()
        self.ambient = self.page = False

    def capabilities(self):
        return ModuleCapabilities("media_hud", tuple("media."+key for key in self.commands))

    def on_load(self, bus, db, config):
        self.bus = bus
        self.closed = False

    def on_drop(self, payload):
        return False

    def on_event(self, topic, payload):
        action = topic.split(".")[1]
        if action in ("ambient", "open", "close"):
            if action == "ambient":
                self.ambient = bool(payload)
            else:
                self.page = action == "open"
            if not (self.page or self.ambient):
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
            return dict(self.state, sessions=list(self.state["sessions"]))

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

    def stop(self):
        with self.lock:
            if self.channel is not None:
                self.channel.put(None)
                self.channel = None
            self.state = empty()
            self.bus.publish("media.state", self.get_state())

    def _publish(self, channel, state):
        with self.lock:
            if self.channel is channel:
                self.state = state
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
