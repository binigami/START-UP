"""Live worker, shelf, clipboard and daemon working-set acceptance test."""
from pathlib import Path
import os
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))

from backend.core.paths import COMPRESSED_DIR, CONVERTED_DIR, STAGING_DIR, ensure_safe_write_path


def fixtures(folder):
    import json
    import random
    import struct

    def create(spec, destination):
        proc = subprocess.run([sys.executable, "-m", "backend.workers.pdf_image_worker"],
                              input=json.dumps(spec), text=True, capture_output=True, cwd=ROOT)
        result = None
        for line in proc.stdout.splitlines():
            line = line.strip()
            if not line:
                continue
            msg = json.loads(line)
            if msg.get("type") == "progress":
                continue
            result = msg
        assert result and result["ok"], result["error"] if result else proc.stderr
        Path(result["output_path"]).rename(ensure_safe_write_path(destination))

    rng = random.Random(700)
    bitmaps = []
    for n in range(3):
        pixels = rng.randbytes(1600 * 1000 * 3)
        bmp = ensure_safe_write_path(folder / f"{folder.name}-{n}.bmp")
        header = struct.pack("<2sIHHI", b"BM", 54 + len(pixels), 0, 0, 54)
        dib = struct.pack("<IiiHHIIiiII", 40, 1600, 1000, 1, 24, 0, len(pixels), 0, 0, 0, 0)
        bmp.write_bytes(header + dib + pixels)
        bitmaps.append(str(bmp))
        create(dict(operation="convert", input_path=str(bmp), target_format="webp"), bmp.with_suffix(".webp"))
    # Include searchable text alongside the three raster pages.
    text_page = ensure_safe_write_path(folder / "intro.pdf")
    line = b"BT /F1 15 Tf 72 720 Td (Studio sample) Tj ET"
    objects = [b"<< /Type /Catalog /Pages 2 0 R >>",
               b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
               b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R "
               b"/Resources << /Font << /F1 5 0 R >> >> >>",
               b"<< /Length %d >>\nstream\n" % len(line) + line + b"\nendstream",
               b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>"]
    content = bytearray(b"%PDF-1.4\n")
    offsets = []
    for number, obj in enumerate(objects, 1):
        offsets.append(len(content))
        content.extend(b"%d 0 obj\n" % number + obj + b"\nendobj\n")
    start = len(content)
    content.extend(b"xref\n0 6\n0000000000 65535 f \n")
    for offset in offsets:
        content.extend(b"%010d 00000 n \n" % offset)
    content.extend(b"trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF" % start)
    text_page.write_bytes(content)
    create(dict(operation="merge_pdf", input_paths=[str(text_page), *bitmaps]), folder / f"{folder.name}.pdf")


def drive(folder):
    import ctypes
    from ctypes import wintypes
    from threading import Event
    import sqlite3
    from backend.service import BackendService
    from backend.core.models import DropPayload

    # A real private Windows clipboard keeps the desktop user's clipboard intact.
    u = ctypes.windll.user32
    u.CreateWindowStationW.restype = wintypes.HANDLE
    station = u.CreateWindowStationW(None, 0, 0xF037F, None)
    assert station and u.SetProcessWindowStation(wintypes.HANDLE(station))
    pdf = folder / f"{folder.name}.pdf"
    images = sorted(folder.glob("*.webp"))
    from backend.core.settings_store import SettingsStore
    service = BackendService()
    service.settings.close()
    service.settings = service.db.settings = service.config.settings = SettingsStore(
        service.bus, folder / "transform.db")
    with service:
        service.settings.set("tools.shelf_auto_copy", False)
        from backend.core import clipboard
        baseline = clipboard.read()
        assert baseline is not None
        sequence = u.GetClipboardSequenceNumber()
        done = Event()
        clipboard_changed = Event()
        service.bus.subscribe("clipboard.changed", lambda item: clipboard_changed.set())
        service.bus.subscribe("file.transformed", lambda item: done.set())
        service.bus.subscribe("file.failed", lambda error: done.set())

        def job(topic, spec, dest):
            done.clear()
            service.bus.publish(topic, spec)
            assert done.wait(120), topic
            card = service.bus.get_latest("shell.card")
            item = service.bus.get_latest("file.transformed")
            assert card.title != "Transformation failed" and item, card
            path = Path(item.text)
            assert path.parent == dest and path.is_file()
            return path

        assert pdf.stat().st_size > 4_000_000
        slider = job("file.compress", dict(input_path=str(pdf), quality_percent=30), COMPRESSED_DIR)
        assert slider.stat().st_size <= pdf.stat().st_size * .30
        assert service.bus.get_latest("shell.card").title == "File saved"
        assert clipboard.read() == baseline, "Disabled auto-copy changed the clipboard"
        assert sequence == u.GetClipboardSequenceNumber()
        service.settings.set("tools.shelf_auto_copy", True)
        print("Slider bytes", slider.stat().st_size)
        for fmt in ("docx", "pptx", "xlsx", "txt", "png", "jpg", "ico", "webp", "pdf", "bmp"):
            source = images[0] if fmt in ("ico", "webp", "pdf", "bmp") else pdf
            result = job("file.convert", dict(input_path=str(source), target_format=fmt), CONVERTED_DIR)
            assert result.suffix == "." + fmt and result.stat().st_size > 0
            if fmt == "txt":
                assert "Studio sample" in result.read_text(encoding="utf-8")
            assert service.db.recent_shelf()[0].pinned
            print(fmt, result.stat().st_size)
            if fmt in ("docx","pptx","xlsx","ico"):
                target = {"docx":"txt","ico":"png"}.get(fmt,"pdf")
                back = job("file.convert", dict(input_path=str(result),target_format=target), CONVERTED_DIR)
                assert back.suffix == "."+target and back.stat().st_size
                if target == "txt":
                    assert "Studio sample" in back.read_text(encoding="utf-8")
                elif target == "pdf":
                    assert back.read_bytes().startswith(b"%PDF")
                else:
                    assert back.read_bytes()[1:4] == b"PNG"
        compressed = job("file.compress", dict(input_path=str(pdf), target_bytes=2_000_000), COMPRESSED_DIR)
        assert 0 < compressed.stat().st_size <= 2_000_000
        card = service.bus.get_latest("shell.card")
        assert [a.label for a in card.actions] == ["Under 500 KB", "To JPG", "Open Folder"]
        chip = card.actions[0]
        assert chip.payload.paths == (str(compressed),)
        smaller = job(chip.topic, chip.payload, COMPRESSED_DIR)
        import json
        estimate = subprocess.check_output([sys.executable, "-m", "backend.workers.doc_optimizer",
                                            str(compressed)], text=True)
        floor = round(json.loads(estimate)["safe_min_mb"]*1e6)
        assert 0 < smaller.stat().st_size <= max(500_000, floor)
        if smaller.stat().st_size > 500_000:
            assert floor > 500_000 and smaller.stat().st_size <= compressed.stat().st_size
        jpg = job("file.convert", dict(input_path=str(images[0]), target_format="jpg"), CONVERTED_DIR)
        assert jpg.read_bytes()[:2] == b"\xff\xd8"
        flip = service.bus.get_latest("shell.card").actions[1]
        assert flip.label == "To PDF"
        assert job(flip.topic, flip.payload, CONVERTED_DIR).suffix == ".pdf"
        small = ensure_safe_write_path(folder / (folder.name + " (\u00e9) test.jpg"))
        small.write_bytes(jpg.read_bytes())
        small.chmod(0o444)
        try:
            copy = job("file.compress", dict(input_path=str(small), target_bytes=2_000_000), COMPRESSED_DIR)
            assert copy.read_bytes() == small.read_bytes()
        finally:
            small.chmod(0o666)
        duplicate = job("file.convert", dict(input_path=str(images[0]), target_format="jpg"), CONVERTED_DIR)
        assert duplicate.name == jpg.stem + " (1).jpg" and duplicate.read_bytes() == jpg.read_bytes()
        merged = job("file.merge_pdf", dict(input_paths=list(map(str, images))), CONVERTED_DIR)
        import time
        deadline = time.monotonic() + 5
        while time.monotonic() < deadline:
            clip = service.bus.get_latest("clipboard.changed")
            if clip and clip.text == str(merged):
                break
            clipboard_changed.wait(0.3)
            clipboard_changed.clear()
        assert clip and clip.text == str(merged), clip
        service.bus.publish("shelf.hold", DropPayload((str(images[0]),)))
        with sqlite3.connect(service.db.path) as reader:
            rows = reader.execute("SELECT text FROM context_items WHERE source='pc_drop' AND kind='file'").fetchall()
        held = next(Path(row[0]) for row in rows if folder.name in row[0])
        for source in (jpg, merged):
            chained = job("file.compress", dict(input_path=str(source), target_bytes=2000000), COMPRESSED_DIR)
            assert 0 < chained.stat().st_size <= 2000000
            assert service.db.recent_shelf()[0].text == str(chained)
        assert held.parent == STAGING_DIR / "shelf" and held.read_bytes() == images[0].read_bytes()
        service.bus.publish("shelf.copy", service.bus.get_latest("shelf.held"))
        assert clipboard.read() == ("file", (str(held),))
        service.bus.publish("shelf.pin", service.bus.get_latest("shelf.held"))
        assert any(i.text == str(held) and i.pinned for i in service.db.query_recent_context())
        assert not any(m.split(".")[0] in ("fitz", "pymupdf", "PIL", "PySide6") for m in sys.modules)
        print(f"PDF {pdf.stat().st_size} -> {compressed.stat().st_size} / {smaller.stat().st_size}; "
              f"WebP {images[0].stat().st_size} -> JPEG {jpg.stat().st_size}; "
              f"merged {merged.stat().st_size}", flush=True)
        print(f"READY {os.getpid()} {merged}", flush=True)
        input()


def verify_live():
    import sqlite3
    import tempfile
    import psutil
    from backend.core.paths import DATA_DIR

    with tempfile.TemporaryDirectory(prefix="m1-", dir=ensure_safe_write_path(STAGING_DIR)) as tmp:
        folder = Path(tmp)
        try:
            subprocess.run([sys.executable, __file__, "fixtures", tmp], check=True, timeout=120)
            import json
            source = next(folder.glob("*.webp"))
            for spec in (dict(operation="compress_target", input_path=str(source), target_bytes=4),
                         dict(operation="convert", input_path=str(source), target_format="jpg",
                              output_dir=str(folder))):
                failed = subprocess.run([sys.executable, "-m", "backend.workers.pdf_image_worker",
                                         "--job-json", json.dumps(spec)], cwd=ROOT,
                                        capture_output=True, text=True, timeout=60)
                result = None
                for line in failed.stdout.splitlines():
                    line = line.strip()
                    if not line:
                        continue
                    msg = json.loads(line)
                    if msg.get("type") == "progress":
                        continue
                    result = msg
                assert failed.returncode and not result["ok"] and result["error"]
                assert result["output_path"] is None
            with subprocess.Popen([sys.executable, __file__, "drive", tmp], stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE, text=True) as proc:
                try:
                    for line in proc.stdout:
                        if line.startswith("READY "):
                            _, pid, merged = line.rstrip().split(" ", 2)
                            daemon = psutil.Process(int(pid))
                            assert not daemon.children(recursive=True)
                            rss = daemon.memory_info().rss
                            parent = psutil.Process(proc.pid)
                            tree = sum(p.memory_info().rss for p in [parent, *parent.children(recursive=True)])
                            print(f"BackendService RSS {rss:,} bytes; process tree {tree:,} bytes")
                            assert rss < 32_000_000 and tree < 32_000_000
                            from zipfile import ZipFile
                            for ext, entry in (("docx", "word/document.xml"), ("xlsx", "xl/worksheets/sheet1.xml"),
                                               ("pptx", "ppt/slides/slide4.xml")):
                                with ZipFile(CONVERTED_DIR / (folder.name + "." + ext)) as archive:
                                    assert archive.testzip() is None
                                    assert (b"Studio sample" if ext != "pptx" else b"p:pic") in archive.read(entry)
                            subprocess.run([sys.executable, __file__, "pages", merged], check=True)
                            break
                        print(line.rstrip())
                    else:
                        raise AssertionError("Service exited before RSS check")
                finally:
                    if proc.poll() is None:
                        proc.communicate("quit\n", timeout=10)
                assert proc.returncode == 0
        finally:
            for root in (COMPRESSED_DIR, CONVERTED_DIR, STAGING_DIR / "shelf"):
                for path in root.glob(folder.name + "*"):
                    ensure_safe_write_path(path).unlink()
            with sqlite3.connect(ensure_safe_write_path(DATA_DIR / "state.db")) as db:
                db.execute("DELETE FROM context_items WHERE instr(text, ?) > 0", (folder.name,))


if __name__ != "__main__":
    # Keep test discovery out of the measured service subprocess.
    import unittest

    class TransformerChecks(unittest.TestCase):
        def test_worker_and_shelf(self):
            verify_live()
else:
    if len(sys.argv) == 1:
        verify_live()
    elif sys.argv[1] == "fixtures":
        fixtures(Path(sys.argv[2]))
    elif sys.argv[1] == "drive":
        drive(Path(sys.argv[2]))
    else:
        # Use the installed PyMuPDF CLI in a separate process to inspect the page tree.
        import re
        report = subprocess.check_output([sys.executable, "-m", "pymupdf", "show", sys.argv[2]], text=True)
        assert re.search(r"pages: 3,", report), report
