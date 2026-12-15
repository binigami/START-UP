"""Project and runtime storage paths."""
from pathlib import Path
import os

ROOT_DIR = Path(__file__).resolve().parents[2]
DATA_DIR = ROOT_DIR / "data"
CERTS_DIR = DATA_DIR / "certs"
STAGING_DIR = DATA_DIR / "staging"
WORKSPACE_DIR = ROOT_DIR / "workspace"
COMPRESSED_DIR = WORKSPACE_DIR / "Compressed"
CONVERTED_DIR = WORKSPACE_DIR / "Converted"
SCANS_DIR = WORKSPACE_DIR / "Scans"
SHOTS_DIR = WORKSPACE_DIR / "Screenshots"
TEMP_DIR = Path(r"D:\Caches\tmp")


def ensure_safe_write_path(path):
    resolved = Path(path).expanduser().resolve()
    native = os.path.normcase(str(resolved)).removeprefix("\\\\?\\")
    if native.startswith("c:") or resolved.drive.lower() not in ("d:", "e:"):
        raise PermissionError(f"Storage must resolve to D: or E: {resolved}")
    return resolved
