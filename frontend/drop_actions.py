"""Translate explicit shell destinations to queue jobs."""
from pathlib import Path

def jobs(label, paths, budget):
    if label=="Merge PDF":
        yield "file.merge_pdf", dict(input_paths=paths)
    elif label=="Add to Shelf":
        yield "shelf.hold", dict(paths=paths)
    else:
        for path in paths:
            if label=="Compress":
                yield "file.compress", dict(input_path=path,target_bytes=budget)
            else:
                yield "file.convert", dict(input_path=path,target_format=label.lower())


def local_files(event):
    return tuple(str(Path(u.toLocalFile())) for u in event.mimeData().urls() if u.isLocalFile())
