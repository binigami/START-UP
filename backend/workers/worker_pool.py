"""Supervise one disposable process per serialized file job."""
import json
import os
import subprocess
import sys
from threading import Event, Thread
from typing import Callable
from uuid import uuid4

from backend.core.artifacts import inside
from backend.core.paths import COMPRESSED_DIR, CONVERTED_DIR, ROOT_DIR, TEMP_DIR


def terminate_tree(proc: subprocess.Popen) -> None:
    """End the codec and any encoders still holding its output pipe."""
    import psutil
    try:
        children = psutil.Process(proc.pid).children(recursive=True)
    except psutil.Error:
        children = []
    for child in reversed(children):
        try:
            child.kill()
        except psutil.Error:
            pass
    if proc.poll() is None:
        proc.kill()


class FileJob:
    def __init__(self, timeout: float):
        self.timeout = timeout
        self.stop = Event()
        self.cancelled = False
        self.expired = False

    def cancel(self) -> None:
        self.cancelled = True
        self.stop.set()

    def _watch(self, proc: subprocess.Popen) -> None:
        self.expired = not self.stop.wait(self.timeout)
        if self.cancelled or self.expired:
            terminate_tree(proc)

    def run(self, worker: str, spec: dict, report: Callable) -> dict:
        root = COMPRESSED_DIR if spec["operation"]=="compress_target" else CONVERTED_DIR
        directory = inside(root,spec.get("output_dir",root))
        token = uuid4().hex
        pending = inside(root,directory/(".pending-"+token))
        env = dict(os.environ, FIRST_STARTUP_JOB=token, PYTHONIOENCODING="utf-8",
                   PIP_CACHE_DIR="D:/Caches/pip-cache", PYTHONPYCACHEPREFIX="D:/Caches/python/pycache",
                   TEMP=str(TEMP_DIR),TMP=str(TEMP_DIR))
        result = None
        try:
            with subprocess.Popen([sys.executable,"-m","backend.workers."+worker],
                    stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,
                    encoding="utf-8",errors="replace",cwd=ROOT_DIR,env=env,
                    creationflags=subprocess.CREATE_NO_WINDOW) as proc:
                watchdog = Thread(target=self._watch,args=(proc,),daemon=True)
                watchdog.start()
                try:
                    proc.stdin.write(json.dumps(spec))
                    proc.stdin.close()
                    for line in proc.stdout:
                        try:
                            message = json.loads(line)
                        except ValueError:
                            continue
                        if not isinstance(message,dict):
                            continue
                        if message.get("type")=="progress":
                            report(message)
                        elif "ok" in message:
                            result = message
                    proc.wait()
                except Exception:
                    terminate_tree(proc)
                    if not self.cancelled and not self.expired:
                        raise
                finally:
                    self.stop.set()
                    watchdog.join()
        finally:
            pending.unlink(missing_ok=True)
        if self.cancelled:
            raise InterruptedError("Job cancelled")
        if self.expired:
            raise TimeoutError("Job timed out. Try a smaller document.")
        if result is None:
            raise ValueError("Worker exited without a result")
        if proc.returncode or not result.get("ok"):
            raise ValueError(result.get("error") or "Worker failed")
        return result
