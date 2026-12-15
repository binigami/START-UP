"""A blocking, event-driven Windows media bridge, active only while requested."""
import ctypes
import json
import os
import sys
from queue import Queue
from threading import Thread
from backend.workers.media_devices import devices, ole
from backend.workers.media_sessions import Sessions, resolve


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
    sessions = Sessions(manager, lambda: queue.put(("refresh", None)))
    state = dict(manager_available=manager is not None, ready=True)
    try:
        command = ("open", None)
        while True:
            batch = [command]
            while not queue.empty() and len(batch) < 512:
                batch.append(queue.get_nowait())
            pending = {}
            update = False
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
                else:
                    update = True
                    if action == "select":
                        sessions.select(value)
                        state.update(sessions.snapshot())
                    elif action in ("play_pause", "next_track", "previous_track"):
                        sessions.transport(action)
            if update:
                state.update(sessions.snapshot())
            if not pending:
                pending["read"] = None
            for action, value in pending.items():
                state.update(devices(action, value))
            print(json.dumps(state), flush=True)
            if command[0] == "open":
                # Release cold DLL and COM activation pages once, never on a timer.
                ctypes.windll.psapi.EmptyWorkingSet(ctypes.c_void_p(-1))
            command = queue.get()
    finally:
        sessions.close()


if __name__ == "__main__":
    initialized = ole.CoInitializeEx(None, 0) >= 0
    try:
        run()
    finally:
        if initialized:
            ole.CoUninitialize()
