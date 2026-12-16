"""Live Notch transfer pipeline including the subprocess boundary."""
import subprocess
import sys
from threading import Event
from time import monotonic
from zipfile import ZipFile

from backend.core.paths import ensure_safe_write_path
from tests.frontend.test_settings_functional import isolated_service


def sample(folder):
    path = ensure_safe_write_path(folder/"Notch sample.pdf")
    subprocess.run([sys.executable,"-c",
        "from backend.workers.audit_documents import progress_fixture, Path, sys; progress_fixture(Path(sys.argv[1]))",
        str(path)],check=True,timeout=30)
    assert 5_000_000 < path.stat().st_size < 5_200_000
    return path


def test_real_pdf():
    with isolated_service() as svc:
        svc.settings.set("tools.shelf_auto_copy",False)
        source = sample(svc.db.path.parent)
        finished = Event()
        cards = []
        svc.bus.subscribe("shell.card",cards.append)
        for topic in ("file.transformed","file.failed"):
            svc.bus.subscribe(topic,lambda _:finished.set())
        for fmt in ("docx","pptx","xlsx","txt","png","jpg","compress"):
            finished.clear()
            cards.clear()
            start = monotonic()
            action = "file.compress" if fmt=="compress" else "file.convert"
            svc.bus.publish(action,dict(input_path=str(source),target_format=fmt,target_bytes=2000000))
            assert finished.wait(45),fmt
            assert cards[-1].status=="complete",cards[-1]
            result = ensure_safe_write_path(svc.bus.get_latest("file.transformed").text)
            try:
                values = [c.progress for c in cards if c.progress is not None]
                print(fmt,round(monotonic()-start,2),values)
                assert values == sorted(values) and values[-1]==100
                assert len(set(v for v in values if 5<v<100)) >= 5
                if fmt in ("docx","pptx","xlsx"):
                    with ZipFile(result) as archive:
                        assert archive.testzip() is None
                        assert "[Content_Types].xml" in archive.namelist()
                elif fmt=="txt":
                    assert "Notch sample 5" in result.read_text(encoding="utf8")
                elif fmt=="compress":
                    assert result.read_bytes().startswith(b"%PDF") and result.stat().st_size<=2000000
                else:
                    assert result.read_bytes().startswith(bytes.fromhex("89504e47" if fmt=="png" else "ffd8"))
            finally:
                result.unlink()


def test_deadline_and_queue_recovery():
    with isolated_service() as svc:
        source = sample(svc.db.path.parent)
        svc.settings.set("tools.shelf_auto_copy",False)
        plugin = svc.registry.owners["file_transformer"][0]
        plugin.timeout_seconds = .01
        failed = Event()
        done = Event()
        svc.bus.subscribe("file.failed",lambda _:failed.set())
        svc.bus.subscribe("file.transformed",lambda _:done.set())
        job = dict(input_path=str(source),target_format="txt")
        svc.bus.publish("file.convert",job)
        assert failed.wait(8)
        assert "timed out" in svc.bus.get_latest("file.failed")
        plugin.timeout_seconds = 120
        svc.bus.publish("file.convert",job)
        assert done.wait(15)
        result = ensure_safe_write_path(svc.bus.get_latest("file.transformed").text)
        try:
            assert "Notch sample 5" in result.read_text(encoding="utf8")
        finally:
            result.unlink()


def test_cancel_mid_export():
    from backend.core.paths import CONVERTED_DIR
    with isolated_service() as svc:
        source = sample(svc.db.path.parent)
        pending = set(CONVERTED_DIR.glob(".pending-*"))
        failed = Event()
        def interrupt(card):
            if card.status=="processing" and card.progress >= 10:
                svc.bus.publish("file.cancel",None)
        svc.bus.subscribe("shell.card",interrupt)
        svc.bus.subscribe("file.failed",lambda _:failed.set())
        svc.bus.publish("file.convert",dict(input_path=str(source),target_format="pptx"))
        assert failed.wait(10)
        error = svc.bus.get_latest("shell.card")
        assert error.status=="failed" and error.progress is None
        assert error.title=="Cancelled" and error.ttl_ms==3000
        assert not svc.bus.get_latest("file.transformed")
        assert not set(CONVERTED_DIR.glob(".pending-*"))-pending
