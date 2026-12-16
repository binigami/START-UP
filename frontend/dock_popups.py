"""Popups for the radial Dock: full note viewer, custom focus, quick note, snippet."""
from PySide6.QtCore import Qt, QPoint, QEvent
from PySide6.QtWidgets import QWidget, QVBoxLayout, QHBoxLayout, QPlainTextEdit, QLabel, QApplication
from frontend.themes import font
from frontend.shelf_widgets import _btn


class SnippetPopup(QWidget):
    def hideEvent(self, event):
        super().hideEvent(event)
        if getattr(self, "orb", None) and self.orb.isVisible():
            self.orb.wheel.open_view("Notes")


class FullNoteViewer(SnippetPopup):
    def __init__(self, bus):
        super().__init__(None, Qt.Popup | Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint)
        self.bus = bus
        self.item = {}
        self.setFixedSize(300, 240)
        self.setStyleSheet("background:#10151E;color:#E2E8F0;border-radius:12px")
        layout = QVBoxLayout(self)
        layout.setContentsMargins(14, 12, 14, 12)
        self.editor = QPlainTextEdit()
        self.editor.setStyleSheet("background:#1B2432;padding:8px")
        layout.addWidget(self.editor)
        h = QHBoxLayout()
        copy = _btn("Copy", symbol="copy")
        copy.clicked.connect(self.copy)
        save = _btn("Save", symbol="check")
        save.clicked.connect(self.save)
        delete = _btn("Delete", symbol="close")
        delete.clicked.connect(self.delete)
        h.addWidget(copy)
        h.addWidget(save)
        h.addWidget(delete)
        cancel = _btn("Cancel",symbol="close",compact=True)
        cancel.clicked.connect(self.hide)
        h.addWidget(cancel)
        layout.addLayout(h)

    def set_item(self, item):
        self.item = item or {}
        self.editor.setPlainText(self.item.get("content", "") or "")

    def copy(self):
        QApplication.clipboard().setText(self.editor.toPlainText())
        self.hide()

    def save(self):
        content = self.editor.toPlainText()
        label = (self.item.get("label") or content.split("\n", 1)[0] or "Note")[:60]
        self.bus.publish("scratchpad.command",
                         ("update_snippet", self.item.get("id"), label, content))
        self.hide()

    def delete(self):
        self.bus.publish("scratchpad.command", ("delete_snippet", self.item.get("id")))
        self.hide()

    def popup(self, orb):
        self.orb = orb
        self.move(orb.mapToGlobal(QPoint(orb.width() + 8, 0)))
        self.show()
        self.activateWindow()


class CustomFocus(QWidget):
    def __init__(self, bus):
        super().__init__(None, Qt.Popup | Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint)
        self.bus = bus
        self.setFixedSize(220, 140)
        self.setStyleSheet("background:#10151E;color:#E2E8F0;border-radius:12px")
        layout = QVBoxLayout(self)
        layout.setContentsMargins(14, 12, 14, 12)
        h = QHBoxLayout()
        self.m = QPlainTextEdit("25")
        self.m.setPlaceholderText("Min")
        self.s = QPlainTextEdit("0")
        self.s.setPlaceholderText("Sec")
        for e in (self.m, self.s):
            e.setFixedSize(60, 30)
            e.setStyleSheet("background:#1B2432;padding:4px")
        h.addWidget(QLabel("Min"))
        h.addWidget(self.m)
        h.addWidget(QLabel("Sec"))
        h.addWidget(self.s)
        layout.addLayout(h)
        row = QHBoxLayout()
        start = _btn("Start")
        start.clicked.connect(self.start)
        cancel = _btn("Cancel")
        cancel.clicked.connect(self.cancel)
        row.addWidget(start)
        row.addWidget(cancel)
        layout.addLayout(row)
        self._frame = self

    def cancel(self):
        self.hide()

    def start(self):
        try:
            m = max(0, int(self.m.toPlainText()))
            s = max(0, min(59, int(self.s.toPlainText())))
        except (TypeError, ValueError):
            return
        self.bus.publish("focus.command", ("start", m, None, s))
        self.hide()

    def keyPressEvent(self,event):
        if event.key()==Qt.Key_Escape:
            self.cancel()
        else:
            super().keyPressEvent(event)

    def popup(self, orb):
        self.orb = orb
        self.move(orb.mapToGlobal(QPoint(orb.width() + 8, 0)))
        self.show()
        self.activateWindow()
        self.m.setFocus()


class QuickNote(QWidget):
    def __init__(self, bus):
        super().__init__(None, Qt.Popup | Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint)
        self.bus = bus
        self.setFixedSize(292, 178)
        self.setStyleSheet("background:#10151E;color:#E2E8F0;border-radius:12px")
        layout = QVBoxLayout(self)
        layout.setContentsMargins(14, 12, 14, 12)
        layout.setSpacing(8)
        title = QLabel("Quick Note")
        title.setFont(font(13, True))
        layout.addWidget(title)
        self.editor = QPlainTextEdit()
        self.editor.setPlaceholderText("Write a note…")
        self.editor.setStyleSheet("background:#1B2432;padding:8px")
        f = font(13)
        f.setFamilies(["Segoe UI Variable", "Segoe UI", "Segoe UI Emoji"])
        self.editor.setFont(f)
        layout.addWidget(self.editor)
        self.editor.textChanged.connect(self.save)

    def save(self):
        self.bus.publish("scratchpad.command", ("save_note", self.editor.toPlainText()))

    def popup(self, orb):
        self.orb = orb
        from frontend.dock_orb import bounded
        area = (QApplication.screenAt(orb.geometry().center()) or QApplication.primaryScreen()).availableGeometry()
        pos = orb.pos() + QPoint(orb.width() + 8, 0)
        if pos.x() + self.width() > area.right():
            pos.setX(orb.x() - self.width() - 8)
        self.move(bounded(pos, self.size(), area))
        self.editor.blockSignals(True)
        self.editor.setPlainText((self.bus.get_latest("scratchpad.state") or {}).get("note", ""))
        self.editor.blockSignals(False)
        self.show()
        self.activateWindow()
        self.editor.setFocus()


class AddSnippet(SnippetPopup):
    def __init__(self, bus):
        super().__init__(None, Qt.Tool | Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint)
        self.bus = bus
        self.setFixedSize(292, 210)
        self.setStyleSheet("background:#10151E;color:#E2E8F0;border-radius:12px")
        layout = QVBoxLayout(self)
        layout.setContentsMargins(14, 12, 14, 12)
        layout.setSpacing(8)
        title = QLabel("Add Snippet")
        title.setFont(font(13, True))
        layout.addWidget(title)
        self.label_edit = QPlainTextEdit()
        self.label_edit.setPlaceholderText("Title")
        self.label_edit.setFixedHeight(30)
        self.label_edit.setStyleSheet("background:#1B2432;padding:4px")
        layout.addWidget(self.label_edit)
        self.body = QPlainTextEdit()
        self.body.setPlaceholderText("Snippet Text")
        self.body.setStyleSheet("background:#1B2432;padding:8px")
        layout.addWidget(self.body)
        row = QHBoxLayout()
        save = _btn("Save", symbol="check")
        save.clicked.connect(self.save)
        cancel = _btn("Cancel", symbol="close")
        cancel.clicked.connect(self.hide)
        row.addWidget(save)
        row.addWidget(cancel)
        layout.addLayout(row)

    def save(self):
        label = self.label_edit.toPlainText().strip()
        text = self.body.toPlainText()
        if not label or not text.strip():
            return
        self.bus.publish("scratchpad.command", ("add_snippet", label, text))
        self.hide()

    def popup(self, orb):
        self.orb = orb
        from frontend.dock_orb import bounded
        area = (QApplication.screenAt(orb.geometry().center()) or QApplication.primaryScreen()).availableGeometry()
        pos = orb.pos() + QPoint(orb.width() + 8, 0)
        if pos.x() + self.width() > area.right():
            pos.setX(orb.x() - self.width() - 8)
        self.move(bounded(pos, self.size(), area))
        self.label_edit.clear()
        self.body.clear()
        self.show()
        self.activateWindow()
        self.label_edit.setFocus()

    def keyPressEvent(self,event):
        if event.key()==Qt.Key_Escape:
            self.hide()
        elif event.key()==Qt.Key_Return and (event.modifiers() & Qt.ControlModifier or not self.body.hasFocus()):
            self.save()
        else:
            super().keyPressEvent(event)
