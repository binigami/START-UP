"""Run on an unlocked Windows desktop. The audit takes control of mouse and clipboard."""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
os.environ.update(TEMP=r"D:\Caches\tmp", TMP=r"D:\Caches\tmp", PIP_CACHE_DIR=r"D:\Caches\pip-cache",
                  PYTHONPYCACHEPREFIX=r"D:\Caches\python\pycache", PYTHONUTF8="1")
sys.pycache_prefix = os.environ["PYTHONPYCACHEPREFIX"]
from backend.core.paths import STAGING_DIR, ensure_safe_write_path as safe


def measure(child):
    import psutil
    parent = psutil.Process(child.pid)
    time.sleep(3)
    tree = [parent, *parent.children(recursive=True)]
    for p in psutil.process_iter(["cmdline", "name"]):
        if "python" in (p.info["name"] or "").lower():
            args = " ".join(p.info["cmdline"] or [])
            assert not any(worker in args for worker in ("pdf_image_worker", "ocr_worker", "backend.workers.media_worker")), p.pid
    for p in tree:
        p.cpu_percent()
    rss = []
    for _ in range(6):
        time.sleep(.5)
        rss.append(sum(p.memory_info().rss for p in tree))
    cpu = sum(p.cpu_percent() for p in tree)
    print(f"Post-stress RSS peak {max(rss)/1e6:.2f} MB, CPU {cpu:.1f}%, no workers", flush=True)
    assert max(rss) < 65000000 and cpu < 1.0
    # Separate steady idle sample, independent of the post-stress budget.
    for p in tree:
        p.cpu_percent()
    time.sleep(5)
    idle = sum(p.cpu_percent() for p in tree)
    resident = sum(p.memory_info().rss for p in tree)
    print(f"Settled RSS {resident/1e6:.2f} MB, CPU {idle:.1f}%", flush=True)
    assert resident < 65000000 and idle == 0


def launch(root):
    subprocess.run([sys.executable, "-m", "tests.audit_files"], cwd=root, check=True)
    with subprocess.Popen([sys.executable, "-u", "tests/live_e2e_audit.py", "--desktop"],
                          cwd=root, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as child:
        sampled = False
        for line in child.stdout:
            print(line, end="", flush=True)
            if line.strip() == "AUDIT_IDLE":
                try:
                    measure(child)
                    sampled = True
                finally:
                    child.stdin.write("quit\n")
                    child.stdin.flush()
        assert child.wait(timeout=10) == 0 and sampled


def isolated():
    import ctypes
    if ctypes.windll.user32.FindWindowW(None, "First Startup Pill"):
        raise RuntimeError("Quit the existing pill before testing global shortcuts")
    safe(STAGING_DIR).mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="audit-", dir=STAGING_DIR) as folder:
        root = safe(folder)
        sources = [ROOT / "main.py"]
        for package in ("backend", "frontend", "tests"):
            sources.extend((ROOT / package).rglob("*.py"))
        for src in sources:
            dst = safe(root / src.relative_to(ROOT))
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(src, dst)
        safe(root/"data/staging").mkdir(parents=True)
        if "--suites" in sys.argv:
            for test in ("backend/test_core_backend", "backend/test_file_transformer",
                         "backend/test_capture_ocr", "backend/test_clipboard_history", "backend/test_media_hud",
                         "backend/test_focus_timer", "backend/test_scratchpad", "frontend/test_shell_ui"):
                subprocess.run([sys.executable, "-u", f"tests/{test}.py"], cwd=root, check=True)
        else:
            from ctypes import wintypes
            pos = wintypes.POINT()
            user = ctypes.windll.user32
            if not user.GetCursorPos(ctypes.byref(pos)):
                raise RuntimeError("Interactive desktop unavailable")
            try:
                launch(root)
            finally:
                user.SetCursorPos(pos.x, pos.y)


def desktop(ui):
    import traceback
    from threading import Thread
    try:
        from tests.audit_desktop import exercise
        exercise(ui)
        Thread(target=lambda: (sys.stdin.readline(), ui.quit_requested.emit()), daemon=True).start()
        print("AUDIT_IDLE", flush=True)
    except BaseException:
        traceback.print_exc()
        ui.app.exit(1)


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Assertions required")
    if "--desktop" in sys.argv:
        import main
        sys.exit(main.run(desktop))
    isolated()
