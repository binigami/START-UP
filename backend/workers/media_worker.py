"""A blocking, event-driven Windows media bridge, active only while requested."""
import ctypes
import json
import os
import sys
import time
from queue import Queue
from threading import Thread
from backend.workers.media_devices import devices, ole
from backend.workers.media_sessions import Sessions, resolve, metadata


def read_commands(queue):
    pending = b""
    try:
        while chunk := os.read(0, 8192):
            pending += chunk
            while b"\n" in pending:
                line, pending = pending.split(b"\n", 1)
                queue.put(json.loads(line))
    finally:
        queue.put(("exit", None))


def run():
    queue = Queue()
    Thread(target=read_commands, args=(queue,), daemon=True).start()
    manager = None
    try:
        from winrt.windows.media.control import GlobalSystemMediaTransportControlsSessionManager
        manager = resolve(GlobalSystemMediaTransportControlsSessionManager.request_async())
    except Exception:
        pass
    # Coalesce track changes. A slow artwork stream must never serialize transport clicks.
    requests = Queue()

    def load_art():
        initialized = ole.CoInitializeEx(None, 0) >= 0
        try:
            while True:
                request = requests.get()
                while not requests.empty():
                    request = requests.get_nowait()
                if request is None:
                    return
                session, rev = request
                try:
                    fields = metadata(resolve(session.try_get_media_properties_async()))
                except Exception:
                    fields = metadata(None)
                queue.put(("metadata", (rev, fields)))
        finally:
            if initialized:
                ole.CoUninitialize()

    loader = Thread(target=load_art, name="Media artwork", daemon=True)
    loader.start()
    sessions = Sessions(manager, lambda kind: queue.put((kind, None)),
                        lambda session, rev: requests.put((session, rev)))
    state = dict(manager_available=manager is not None, ready=True)

    def emit(fast=False, path="", **extra):
        current = sessions.snapshot(fast=fast)
        if path in ("shuffle", "repeat") and extra.get("requested") is not None:
            current[path] = extra["requested"]
        print(json.dumps(dict(state, **current, control_path=path, **extra)), flush=True)

    try:
        command = ("open", None)
        while True:
            batch = [command]
            while not queue.empty() and len(batch) < 512:
                batch.append(queue.get_nowait())
            pending = {}
            update = full = False
            for action, value in batch:
                if action == "exit":
                    return
                if action in ("volume", "brightness"):
                    pending[action] = max(0, min(100, int(value)))
                elif action == "mute":
                    if "mute" in pending:
                        del pending["mute"]
                    else:
                        pending["mute"] = None
                elif action == "metadata":
                    rev, fields = value
                    if sessions.revision == rev:
                        sessions.cached = fields
                        update = True
                elif action == "tick":
                    update = True
                elif action in ("open", "refresh", "select"):
                    full = True
                    if action == "select":
                        sessions.select(value)
                        sessions.snapshot(fast=True)
                    update = True
                else:
                    start = time.perf_counter()
                    path = sessions.transport(action, value)
                    elapsed = (time.perf_counter()-start)*1000
                    emit(fast=True, path=path, action=action, requested=value,
                         control_ms=round(elapsed, 3))
            if "volume" not in state:
                state.update(devices("read", None))
            for action, value in pending.items():
                state.update(devices(action, value))
            if update or pending:
                emit(fast=not full)
            if command[0] == "open":
                # Release cold DLL and COM activation pages once, never on a timer.
                ctypes.windll.psapi.EmptyWorkingSet(ctypes.c_void_p(-1))
            command = queue.get()
    finally:
        sessions.close()
        requests.put(None)
        loader.join(1)


if __name__ == "__main__":
    initialized = ole.CoInitializeEx(None, 0) >= 0
    try:
        run()
    finally:
        if initialized:
            ole.CoUninitialize()
