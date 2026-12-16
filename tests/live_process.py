"""Measure both launch modes against the same process-tree idle budget."""
from pathlib import Path
import subprocess
import sys
from threading import Event, Thread
import time

import psutil

ROOT = Path(__file__).resolve().parents[1]


def check_idle(self, *flags, before_measure=None):
    marker = "BACKEND_READY" if "--backend-only" in flags else "PILL_VISIBLE"

    with subprocess.Popen([sys.executable, str(ROOT / "main.py"), *flags, "--smoke-test"],
                          cwd=ROOT, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          text=True) as child:
        ready = Event()

        def watch():
            for line in child.stdout:
                if line.strip() == marker:
                    ready.set()
        Thread(target=watch, daemon=True).start()
        try:
            self.assertTrue(ready.wait(35), f"Missing {marker}")
            if before_measure:
                before_measure(child.pid)
            time.sleep(2)
            parent = psutil.Process(child.pid)
            processes = [parent, *parent.children(recursive=True)]
            for proc in processes:
                proc.cpu_percent()
            rss = []
            for _ in range(6):
                time.sleep(0.5)
                rss.append(sum(proc.memory_info().rss for proc in processes))
            cpu = sum(proc.cpu_percent() for proc in processes)
            if cpu:
                # A single transient wake (settling paints, timer fires) may land in
                # the first sample; resample so only a persistent poller fails.
                time.sleep(2)
                for proc in processes:
                    proc.cpu_percent()
                time.sleep(1)
                cpu = sum(proc.cpu_percent() for proc in processes)
            print(f"{marker} idle RSS peak {max(rss)/1e6:.2f} MB, CPU {cpu:.1f}%", flush=True)
            child.stdin.write("quit\n")
            child.stdin.flush()
            self.assertEqual(child.wait(timeout=5), 0)
            self.assertLess(max(rss), 65_000_000)
            self.assertEqual(cpu, 0.0)
        finally:
            if child.poll() is None:
                for proc in psutil.Process(child.pid).children(recursive=True):
                    proc.kill()
                child.kill()
