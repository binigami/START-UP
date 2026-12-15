"""Launch the Windows backend with an optional top-edge frontend."""
import os
import sys

os.environ["PIP_CACHE_DIR"] = r"D:\Caches\pip-cache"
os.environ["PYTHONPYCACHEPREFIX"] = r"D:\Caches\python\pycache"
sys.pycache_prefix = os.environ["PYTHONPYCACHEPREFIX"]
os.environ["TEMP"] = os.environ["TMP"] = r"D:\Caches\tmp"

from backend.service import BackendService


def run_headless(smoke_test):
    if smoke_test:
        from threading import Event, Thread
        stopped = Event()

        def listen():
            if sys.stdin and sys.stdin.readline().strip() == "quit":
                stopped.set()

        Thread(target=listen, daemon=True).start()
        print("BACKEND_READY", flush=True)
        stopped.wait(30)
    else:
        from time import sleep
        print("Backend ready. Press Ctrl+C to stop.", flush=True)
        try:
            while True:
                sleep(86400)
        except KeyboardInterrupt:
            pass
    return 0


def run(on_ready=None):
    smoke_test = "--smoke-test" in sys.argv[1:]
    with BackendService() as service:
        if "--backend-only" in sys.argv[1:]:
            return run_headless(smoke_test)
        os.environ["QT_ENABLE_SHADER_DISK_CACHE"] = "0"
        from frontend.app import FrontendApp
        frontend = FrontendApp(service)
        if on_ready:
            from PySide6.QtCore import QTimer
            QTimer.singleShot(600, lambda: on_ready(frontend))
        result = frontend.run(smoke_test)
    if frontend.restart:
        import subprocess
        subprocess.Popen([sys.executable, os.path.abspath(__file__)])
    return result


if __name__ == "__main__":
    sys.exit(run())
