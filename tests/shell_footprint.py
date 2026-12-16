"""Run each mode in a fresh desktop process with isolated preferences."""
import sys
import time
import subprocess

import psutil


def run(mode: str) -> None:
    from frontend.app import FrontendApp
    from tests.frontend.test_settings_functional import isolated_service
    from PySide6.QtCore import QTimer
    with isolated_service() as service:
        store = service.settings
        store.set("dock.enabled", mode != "bar")
        store.set("island.enabled", mode != "dock")
        ui = FrontendApp(service)
        try:
            def ready():
                assert ui.window.isVisible() == (mode != "dock")
                assert ui.orb.isVisible() == (mode != "bar")
                print("READY", flush=True)
            QTimer.singleShot(1800,ready)
            QTimer.singleShot(12000,ui.app.quit)
            ui.app.exec()
        finally:
            ui.close()


def measure(mode: str) -> None:
    with subprocess.Popen([sys.executable,"-m","tests.shell_footprint",mode],
                          stdout=subprocess.PIPE,text=True) as child:
        assert child.stdout.readline().strip()=="READY"
        time.sleep(2)
        parent = psutil.Process(child.pid)
        processes = [parent,*parent.children(recursive=True)]
        for proc in processes:
            proc.cpu_percent()
        peak = 0
        for _ in range(8):
            time.sleep(.5)
            peak = max(peak,sum(p.memory_info().rss for p in processes))
        cpu = sum(p.cpu_percent() for p in processes)
        print(f"{mode} {peak/1e6:.2f} MB {cpu:.1f}% CPU", flush=True)
        assert child.wait(timeout=20)==0
        assert peak<65_000_000 and cpu==0


if __name__=="__main__":
    if len(sys.argv)>1:
        run(sys.argv[1])
    else:
        for mode in ("dock","bar","both"):
            measure(mode)
