"""Progressive-disclosure shelf container: header, strip, action bar, panels."""
from pathlib import Path

from PySide6.QtCore import Qt
from frontend.shelf_layout import ShelfLayout, PRESETS
from backend.core.paths import ensure_safe_write_path
from frontend.shelf_widgets import ShelfTile, _btn
from frontend.thumbnails import IMAGES, MEDIA, thumbnail_image




def formats_for(path, multiple=False):
    suffix = Path(path).suffix.lower()
    if suffix == ".pdf":
        return ["DOCX", "PPTX", "XLSX", "JPG", "PNG", "TXT"]
    if suffix in IMAGES:
        return ["JPG", "PNG", "WEBP", "PDF", "BMP", "ICO"] + (["Merge PDF"] if multiple else [])
    if suffix in (".pptx", ".xlsx"):
        return ["PDF"]
    if suffix == ".docx":
        return ["PDF"]
    if suffix in MEDIA:
        return ["MP4", "MKV", "WEBM", "MOV", "MP3", "GIF"]
    return []


def size_text(n):
    return f"{n/1e6:.2f} MB" if n >= 1000000 else f"{n/1000:.1f} KB"


class Studio(ShelfLayout):
    """Shelf container: builds its layout inside the host window."""

    def init_studio(self):
        self.items = []
        self.batch = ()
        self.history_panel = None
        self.holding = ""
        self.index = 0
        self.note = ""
        self.value = 50
        self.preset = None
        self.size = 0
        self.formats = []
        self.thumbnails = {}
        self.file = None
        self.shelf_view = "shelf"
        self.ready_badge = False
        self._build_studio()

    def _current(self):
        return self.items[self.index] if self.items else None

    def _publish(self, topic, payload):
        bus = getattr(self, "bus", None)
        if bus is not None:
            bus.publish(topic, payload)

    def formats_for_file(self, path):
        return formats_for(path)

    def target_bytes(self):
        wanted = PRESETS.get(self.preset, max(1, self.size * self.value // 100))
        return min(self.size,max(getattr(self,"safe_floor",1),wanted))

    def show_view(self, view):
        self.shelf_view = view
        if view == "compress":
            from frontend.compression_bounds import inspect_bounds
            inspect_bounds(self)
            self._set_preset(self.settings.get("tools.shelf_preset_kb") if self.settings else "2 MB")
        elif view == "convert":
            self._refresh_convert()
        self._apply_view()

    def _apply_view(self):
        shelf = self.shelf_view == "shelf"
        self.action_bar.setVisible(shelf and bool(self.items))
        self.compress_panel.setVisible(self.shelf_view == "compress" and bool(self.items))
        self.convert_panel.setVisible(self.shelf_view == "convert" and bool(self.items))
        self.strip_scroll.setVisible(bool(self.items) and shelf)
        self.status_label.setVisible(shelf and bool(self.items))
        self.ready_label.setVisible(shelf and self.ready_badge)
        mp = getattr(self, "merge_panel", None)
        if mp is not None:
            mp.setVisible(bool(getattr(self, "merge_mode", False)))

    def _refresh_compress(self):
        if not self.items or self.file is None:
            return
        if self.c_now.isEnabled() and hasattr(self,"safe_floor"):
            self.c_name.setText(f"Safe range  {size_text(self.safe_floor)} – {size_text(self.size)}")
        else:
            self.c_name.setText("Estimating safe range…")
        self.c_sizes.setText(f"Before  {size_text(self.size)}  →  Target  {size_text(self.target_bytes())}")
        self.c_slider.blockSignals(True)
        self.value = min(100,max(self.c_slider.minimum(),self.value))
        self.c_slider.setValue(self.value)
        self.c_slider.blockSignals(False)
        self.c_pct.setText(self.preset or f"{self.value}%")
        for b in self.c_preset_group.buttons():
            b.setChecked(self.preset == b.text())

    def _refresh_convert(self):
        if not self.items or self.file is None:
            return
        self.v_name.setText(self.v_name.fontMetrics().elidedText(self.file.name, Qt.ElideMiddle, 300))
        while self.v_row.count():
            item = self.v_row.takeAt(0)
            wd = item.widget()
            if wd is not None:
                wd.setParent(None)
                wd.deleteLater()
        for name in self.formats_for_file(self.file):
            b = _btn(name)
            b.setStyleSheet(b.styleSheet()+"QPushButton{padding:0 4px}")
            b.clicked.connect(lambda _=False, n=name: self._on_convert(n))
            self.v_row.addWidget(b, 1)
        self.v_row.addStretch(0)

    def _set_preset(self, name):
        self.preset = name
        if self.size:
            self.value = min(100, max(self.c_slider.minimum(),round(self.target_bytes()*100/self.size)))
        self._refresh_compress()

    def _on_slider(self, v):
        self.preset = None
        self.value = v
        for b in self.c_preset_group.buttons():
            b.setChecked(False)
        self.c_pct.setText(f"{v}%")
        self.c_sizes.setText(f"Before  {size_text(self.size)}  →  Target  {size_text(self.target_bytes())}")

    def _on_compress_now(self):
        if self.file is not None:
            self._publish("file.compress", dict(input_path=str(self.file), target_bytes=self.target_bytes()))

    def _on_convert(self, name):
        if self.file is not None:
            self._publish("file.convert", dict(input_path=str(self.file), target_format=name.lower()))
        self.show_view("shelf")

    def _on_copy(self):
        cur = self._current()
        if cur is not None:
            self._publish("shelf.copy", cur)
            bus = getattr(self, "bus", None)
            self.note = "Copied" if (bus is not None and bus.get_latest("shelf.copied")) else "Clipboard unavailable"
            self.ready_badge = self.note == "Copied"
            self.ready_label.setVisible(self.ready_badge)

    def _on_clear(self):
        owned = [it.text for it in self.items if it.source == "pinboard" and it.kind == "file"]
        self._publish("shelf.clear", None)
        if owned:
            self.board.remove_files(owned)
        self.batch = ()
        if hasattr(self, "drawer"):
            self.drawer()
        self.load_studio(None)

    def _on_save(self, path):
        self.save_as_file(Path(path))

    def _on_remove(self, path):
        cur = next((it for it in self.items if it.text == path), None)
        if cur is not None:
            self._publish("shelf.remove", cur)
            if cur.source == "pinboard" and cur.kind == "file":
                self.board.remove_files([cur.text])
        self.batch = ()
        if hasattr(self, "drawer"):
            self.drawer()
        self.load_studio(None)

    def save_as_file(self, src):
        from PySide6.QtWidgets import QFileDialog
        from shutil import copyfile
        from tempfile import NamedTemporaryFile
        dest, _ = QFileDialog.getSaveFileName(self, "Save As", str(src))
        if dest:
            try:
                dest_path = ensure_safe_write_path(dest)
                if dest_path != src:
                    with NamedTemporaryFile(dir=dest_path.parent, delete=False) as tmp:
                        staged = ensure_safe_write_path(tmp.name)
                    try:
                        copyfile(src, staged)
                        staged.replace(dest_path)
                    finally:
                        staged.unlink(missing_ok=True)
                self.note = "Saved"
            except OSError as exc:
                self.note = str(exc)

    def save_as(self):
        if self.file is not None:
            self.save_as_file(self.file)

    def load_studio(self, card):
        self.items = self.recent_shelf()
        preview = self.board.preview if hasattr(self,"board") else thumbnail_image
        self.thumbnails = {it.text: preview(it.text) for it in self.items if it.kind == "file"}
        self.select(0)
        self._rebuild_strip()
        if card and card.status == "complete":
            self.status_label.setText(self.status_label.fontMetrics().elidedText(card.subtitle, Qt.ElideRight, 260))
            self.ready_badge = card.title.startswith("Ready")
            self.ready_label.setVisible(self.ready_badge)

    def select(self, index):
        self.note = ""
        self.index = index % max(1, len(self.items))
        self.preset = None
        self.value = 50
        self.formats = []
        self.ready_badge = False
        self.ready_label.setVisible(False)
        if not self.items:
            self.file = None
            self.size = 0
            self.title_label.setText("Shelf · 0")
            self.status_label.setText("")
            self.hint_label.setText(self.holding or "Drop files here")
            self.hint_label.setVisible(True)
            self._apply_view()
            return
        self.hint_label.setVisible(False)
        current = self.items[self.index]
        self.file = Path(current.text) if current.kind == "file" else None
        self.compress_btn.setVisible(bool(self.file and self.file.suffix.lower() in IMAGES | {".pdf",".pptx",".docx",".xlsx"}))
        self.convert_btn.setVisible(bool(self.file and formats_for(self.file)))
        if not self.file:
            self.title_label.setText(f"Shelf \u00b7 {len(self.items)}")
            self.status_label.setText(self.status_label.fontMetrics().elidedText(" ".join(current.text.split()), Qt.ElideRight, 400))
            self._apply_view()
            return
        try:
            self.size = self.file.stat().st_size
        except OSError:
            self.size = 0
            self.note = "File unavailable"
        self.formats = self.formats_for_file(self.file)
        n = len(self.items)
        self.title_label.setText(f"Shelf \u00b7 {n}")
        self.status_label.setText(self.status_label.fontMetrics().elidedText(self.file.name, Qt.ElideMiddle, 225) + f"  {size_text(self.size)}")
        for i in range(self.strip_layout.count()):
            tile = self.strip_layout.itemAt(i).widget()
            if tile:
                tile.set_selected(i == self.index)
        self._apply_view()
        if self.shelf_view == "compress":
            self._refresh_compress()
        elif self.shelf_view == "convert":
            self._refresh_convert()

    def _rebuild_strip(self):
        while self.strip_layout.count():
            item = self.strip_layout.takeAt(0)
            wd = item.widget()
            if wd is not None:
                wd.setParent(None)
                wd.deleteLater()
        for i, item in enumerate(self.items):
            tile = ShelfTile(item.text, self.thumbnails.get(item.text), i == self.index, self.strip, item.kind)
            tile.clicked.connect(self._on_tile_click)
            if item.kind == "file":
                tile.save_requested.connect(self._on_save)
            else:
                tile.save_requested.connect(lambda _, it=item: self._publish("shelf.copy", it))
            if hasattr(self,"board"):
                tile.ocr_requested.connect(self.board.ocr)
            tile.remove_requested.connect(self._on_remove)
            self.strip_layout.addWidget(tile)
        self.strip.setFixedSize(max(1, len(self.items)*84), 96)
        img_count = sum(1 for it in self.items if it.kind == "file" and Path(it.text).suffix.lower() in IMAGES)
        self.merge_open.setVisible(img_count >= 2)

    def _on_tile_click(self, path):
        idx = next((i for i, it in enumerate(self.items) if it.text == path), -1)
        if idx >= 0:
            self.select(idx)
