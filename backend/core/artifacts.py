"""Publish completed artifacts without replacing another job's output."""
from contextlib import contextmanager
import os
from pathlib import Path

from backend.core.paths import ensure_safe_write_path


def inside(root, path):
    resolved = ensure_safe_write_path(path)
    if not resolved.is_relative_to(root.absolute()):
        raise PermissionError(f"Output must stay under {root}")
    return resolved


@contextmanager
def new_artifact(root, directory, name):
    directory = inside(root, directory)
    directory.mkdir(parents=True, exist_ok=True)
    if Path(name).name != name or ":" in name:
        raise ValueError("Expected a file name")
    token = os.environ.get("FIRST_STARTUP_JOB") or os.urandom(12).hex()
    if not token.isalnum():
        raise ValueError("Invalid job identifier")
    temp = inside(root, directory / (".pending-" + token))
    with temp.open("xb"):
        pass
    published = []
    try:
        yield temp, published
        base = Path(name)
        number = 0
        while True:
            filename = name if number == 0 else f"{base.stem} ({number}){base.suffix}"
            destination = inside(root, directory / filename)
            try:
                # Windows rename fails atomically if the destination already exists.
                temp.rename(destination)
                published.append(destination)
                break
            except FileExistsError:
                number += 1
    finally:
        temp.unlink(missing_ok=True)
