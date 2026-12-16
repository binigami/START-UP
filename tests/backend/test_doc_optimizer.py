"""Verify the worker in its own interpreter."""
import subprocess
import sys
from tempfile import TemporaryDirectory
from backend.core.paths import STAGING_DIR, ensure_safe_write_path


def test_structure():
    with TemporaryDirectory(dir=ensure_safe_write_path(STAGING_DIR)) as folder:
        subprocess.run([sys.executable,"-c",
            "from backend.workers.audit_documents import audit_structure,Path,sys; audit_structure(Path(sys.argv[1]))",
            folder],check=True,timeout=90)
