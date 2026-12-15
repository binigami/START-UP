"""One local draft and a separate, scrollable list of reusable text."""
from PySide6.QtCore import Qt, QTimer, Signal, QSignalBlocker
from PySide6.QtWidgets import (QWidget, QVBoxLayout, QHBoxLayout, QLineEdit,
                               QPlainTextEdit, QScrollArea)
from frontend.shelf_widgets import _lab, _btn
from frontend.themes import MUTED, CYAN, font


class NoteEditor(QPlainTextEdit):
    def mousePressEvent(self, event):
        host = self.window()
        host.activateWindow()
        host.setFocus(Qt.MouseFocusReason)
        self.setFocus(Qt.MouseFocusReason)
        super().mousePressEvent(event)


class ScratchpadView(QWidget):
    changed = Signal(object)

    def __init__(self, window):
        super().__init__(window)
        self.bus = window.bus
        self.setStyleSheet("""
            QPlainTextEdit,QLineEdit {background:#161B24;color:#F8FAFC;padding:6px;
                border:1px solid #2E3947;border-radius:10px;selection-background-color:#175379}
            QPlainTextEdit:focus,QLineEdit:focus {border-color:#38BDF8}
            QScrollArea {border:0;background:transparent}
            QScrollBar:vertical {width:6px;background:transparent}
            QScrollBar::handle:vertical {background:#52657A;min-height:18px;border-radius:3px}
            QScrollBar::add-line:vertical,QScrollBar::sub-line:vertical {height:0}
        """)
        root = QVBoxLayout(self)
        root.setContentsMargins(0, 0, 0, 0)
        root.setSpacing(8)
        head = QHBoxLayout()
        head.setSpacing(8)
        self.back = _btn("Back", symbol="chevron_left")
        self.back.clicked.connect(window.tools.back)
        head.addWidget(self.back)
        window.tools.badge(head)
        head.addStretch()
        self.quick = _btn("Quick Note")
        self.pins = _btn("Snippets")
        for button in (self.quick, self.pins):
            button.setCheckable(True)
            button.clicked.connect(lambda _, b=button: self.mode(b == self.pins))
            head.addWidget(button)
        root.addLayout(head)
        self.editor = self.area("Jot down a thought…")
        self.editor.textChanged.connect(self.edit)
        root.addWidget(self.editor, 1)
        self.scroll = QScrollArea()
        self.scroll.setWidgetResizable(True)
        self.scroll.setHorizontalScrollBarPolicy(Qt.ScrollBarAlwaysOff)
        root.addWidget(self.scroll, 1)
        self.form = QWidget()
        fields = QVBoxLayout(self.form)
        fields.setContentsMargins(0, 0, 0, 0)
        fields.setSpacing(8)
        self.label = QLineEdit()
        self.label.setPlaceholderText("Label")
        self.label.setFont(font(12))
        self.label.setFixedHeight(30)
        self.value = self.area("Snippet text")
        fields.addWidget(self.label)
        fields.addWidget(self.value)
        root.addWidget(self.form, 1)
        footer = QHBoxLayout()
        footer.setSpacing(8)
        root.addLayout(footer)
        self.message = _lab("", 11, True, CYAN)
        self.counter = _lab("", 11, False, MUTED)
        footer.addWidget(self.message, 1)
        footer.addWidget(self.counter)
        self.copy = _btn("Copy Note", symbol="copy")
        self.clear = _btn("Clear", symbol="trash", compact=True)
        self.add = _btn("Add Snippet", symbol="add")
        self.cancel = _btn("Cancel")
        self.save = _btn("Save", primary=True)
        for b in (self.copy, self.clear, self.add, self.cancel, self.save):
            footer.addWidget(b)
        self.copy.clicked.connect(lambda: self.send("copy_note"))
        self.clear.clicked.connect(self.editor.clear)
        self.add.clicked.connect(lambda: self.form_mode())
        self.cancel.clicked.connect(lambda: self.mode(True))
        self.save.clicked.connect(self.submit)
        self.linger = QTimer(self, singleShot=True, interval=1800)
        self.linger.timeout.connect(self.status)
        self.rows = None
        self.changed.connect(self.render)
        self.stop = self.bus.subscribe("scratchpad.state", self.changed.emit)
        self.mode(False)
        self.render(self.bus.get_latest("scratchpad.state"))

    @staticmethod
    def area(prompt):
        field = NoteEditor()
        field.setPlaceholderText(prompt)
        field.setFont(font(13))
        field.setTabChangesFocus(True)
        return field

    def mode(self, pins):
        self.quick.setChecked(not pins)
        self.pins.setChecked(pins)
        for widget in (self.editor, self.counter, self.copy, self.clear):
            widget.setVisible(not pins)
        for widget in (self.form, self.cancel, self.save):
            widget.hide()
        self.add.setVisible(pins)
        self.scroll.setVisible(pins)
        self.status()
        if not pins:
            self.editor.setFocus()

    def form_mode(self, key=None, name="", text=""):
        self.key = key
        self.label.setText(name)
        self.value.setPlainText(text)
        self.add.hide()
        self.scroll.hide()
        self.form.show()
        self.cancel.show()
        self.save.show()
        self.label.setFocus()

    def send(self, *command):
        self.bus.publish("scratchpad.command", command)

    def submit(self):
        self.send("update_snippet", self.key, self.label.text(), self.value.toPlainText())

    def edit(self):
        self.send("save_note", self.editor.toPlainText())

    def status(self):
        state = self.bus.get_latest("scratchpad.state") or {}
        if self.pins.isChecked():
            self.message.setText(f'{len(state.get("snippets", ()))} pinned')
        else:
            self.message.setText("Saved" if state.get("saved") else "Saving…")

    def render(self, state):
        if not state or self.bus.get_latest("scratchpad.state") is not state:
            return
        note = state["note"]
        if self.editor.toPlainText() != note:
            with QSignalBlocker(self.editor):
                self.editor.setPlainText(note)
                self.editor.moveCursor(self.editor.textCursor().MoveOperation.End)
        self.counter.setText(f"{len(note):,} / 10,000")
        self.copy.setEnabled(bool(note))
        self.clear.setEnabled(bool(note))
        if state["snippets"] != self.rows:
            self.rows = state["snippets"]
            self.rebuild()
        message = state["message"]
        if message == "Updated" and not self.form.isHidden():
            self.mode(True)
        if message:
            self.message.setText(message)
            self.linger.start()
        elif not self.linger.isActive():
            self.status()

    def rebuild(self):
        body = QWidget()
        body.setStyleSheet("background:transparent")
        box = QVBoxLayout(body)
        box.setContentsMargins(0, 0, 8, 0)
        box.setSpacing(8)
        if not self.rows:
            box.addWidget(_lab("Pin text you often reuse, like a link or a reply.", 12, False, MUTED))
        for key, name, text in self.rows:
            line = QHBoxLayout()
            line.setSpacing(8)
            title = _lab("", 12, True)
            title.setText(title.fontMetrics().elidedText(" ".join(name.split()), Qt.ElideRight, 124))
            title.setFixedWidth(128)
            line.addWidget(title)
            summary = _lab("", 11, False, MUTED)
            summary.setText(summary.fontMetrics().elidedText(" ".join(text.split()), Qt.ElideRight, 178))
            line.addWidget(summary, 1)
            for label, symbol, fn in (
                ("Copy", "copy", lambda _, k=key: self.send("copy_snippet", k)),
                ("Edit", "note", lambda _, args=(key, name, text): self.form_mode(*args)),
                ("Delete", "trash", lambda _, k=key: self.send("delete_snippet", k)),
            ):
                button = _btn(label, symbol=symbol, compact=True)
                button.clicked.connect(fn)
                line.addWidget(button)
            box.addLayout(line)
        box.addStretch()
        old = self.scroll.takeWidget()
        if old:
            old.hide()
            old.deleteLater()
        self.scroll.setWidget(body)

    def showEvent(self, event):
        if self.quick.isChecked():
            self.editor.setFocus()

    def detach(self):
        self.stop()
        self.linger.stop()
