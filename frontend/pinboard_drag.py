"""Native copy drags. A file URL lets Windows negotiate CF_HDROP."""
from PySide6.QtCore import QMimeData, QUrl, Qt
from PySide6.QtGui import QDrag


def make_drag(source, kind, text):
    drag = QDrag(source)
    data = QMimeData()
    if kind == "file":
        data.setUrls([QUrl.fromLocalFile(text)])
    else:
        data.setText(text)
    drag.setMimeData(data)
    drag.setPixmap(source.grab().scaled(76,92,Qt.KeepAspectRatio,Qt.SmoothTransformation))
    drag.setHotSpot(drag.pixmap().rect().center())
    return drag
