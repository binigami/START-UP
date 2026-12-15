"""Per-app volume mixer commands. The Windows endpoints live in a page-scoped child."""
from threading import RLock, Thread
from backend.core.models import ModuleCapabilities
from backend.modules.base import BaseModule


def clamp(value):
    try:
        return max(0, min(100, round(float(value))))
    except (TypeError, ValueError, OverflowError):
        return None


def empty():
    return dict(ready=False, sessions=[], devices=[], master=None,
                master_muted=False, supported=False)


class AudioMixer(BaseModule):
    commands = ("open", "close", "refresh", "set_volume", "set_mute", "set_master",
                "toggle_master_mute", "set_device")

    def __init__(self):
        self.lock = RLock()
        self.state = empty()
        self.channel = None
        self.process = None
        self.threads = set()
        self.closed = False

    def capabilities(self):
        return ModuleCapabilities("audio_mixer", tuple("audio." + key for key in self.commands))

    def on_load(self, bus, db, config):
        self.bus = bus
        self.closed = False

    def on_drop(self, payload):
        return False

    def get_state(self):
        with self.lock:
            return dict(self.state, sessions=list(self.state["sessions"]),
                        devices=list(self.state["devices"]))

    def on_event(self, topic, payload):
        action = topic.split(".")[1]
        if action == "close":
            self.stop()
            return
        if action == "set_volume":
            pid, value = self._pair(payload)
            if pid is not None and value is not None:
                self.send(action, [pid, value])
            return
        if action == "set_mute":
            pid, value = self._pair(payload)
            if pid is not None:
                self.send(action, [pid, bool(value)])
            return
        if action == "set_master":
            value = clamp(payload)
            if value is not None:
                self.send(action, value)
            return
        if action == "set_device":
            if isinstance(payload, str) and payload:
                self.send(action, payload)
            return
        self.send(action)

    @staticmethod
    def _pair(payload):
        if not isinstance(payload, (list, tuple)) or len(payload) != 2:
            return None, None
        pid, value = payload
        if isinstance(pid, bool) or not isinstance(pid, int) or pid <= 0:
            return None, None
        return pid, clamp(value) if not isinstance(value, bool) else value

    def send(self, action, value=None):
        from queue import Queue
        with self.lock:
            if self.closed:
                return
            if self.channel is None:
                self.channel = Queue()
                thread = Thread(target=self._run, args=(self.channel,), daemon=True,
                                name="Audio mixer channel")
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
            self.bus.publish("audio.state", self.get_state())

    def _publish(self, channel, state):
        with self.lock:
            if self.channel is channel:
                self.state = state
                self.bus.publish("audio.state", self.get_state())

    def _run(self, channel):
        from threading import current_thread
        with self.lock:
            if self.channel is not channel:
                self.threads.discard(current_thread())
                return
        import json, logging, os, subprocess, sys
        from backend.core.paths import ROOT_DIR, TEMP_DIR, ensure_safe_write_path
        proc, writer = None, None

        def write():
            try:
                while (command := channel.get()) is not None:
                    proc.stdin.write(json.dumps(command) + "\n")
                    proc.stdin.flush()
            except (ValueError, OSError):
                pass
            finally:
                try:
                    proc.stdin.close()
                except OSError:
                    pass
                try:
                    proc.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    proc.terminate()

        try:
            env = dict(os.environ, PYTHONIOENCODING="utf-8",
                       TMP=str(ensure_safe_write_path(TEMP_DIR)), TEMP=str(TEMP_DIR),
                       PYTHONPYCACHEPREFIX=str(ensure_safe_write_path(r"D:\Caches\python\pycache")))
            proc = subprocess.Popen([sys.executable, "-m", "backend.workers.audio_mixer_worker"],
                                    cwd=ROOT_DIR, env=env, stdin=subprocess.PIPE,
                                    stdout=subprocess.PIPE, encoding="utf-8",
                                    creationflags=subprocess.CREATE_NO_WINDOW)
            with self.lock:
                if self.channel is channel:
                    self.process = proc
            writer = Thread(target=write, daemon=True, name="Audio mixer input")
            writer.start()
            for line in proc.stdout:
                self._publish(channel, json.loads(line))
        except Exception:
            logging.exception("Audio mixer channel failed")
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
            threads, proc = tuple(self.threads), self.process
        for thread in threads:
            thread.join(4)
            if thread.is_alive() and proc and proc.poll() is None:
                proc.terminate()
                thread.join(2)
