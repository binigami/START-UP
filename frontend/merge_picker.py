"""Merge PDF picker: pinned header/footer, scrollable three-column grid (State D)."""
from pathlib import Path

from PySide6.QtCore import Qt
from PySide6.QtWidgets import (QGridLayout, QHBoxLayout, QScrollArea,
                               QVBoxLayout, QWidget)

from frontend.shelf_widgets import MergeCell, _btn, _lab
from frontend.thumbnails import IMAGES, thumbnail_image

MERGE_IMAGES = IMAGES


class MergePicker:
    """Mixin for Studio; owns State D widgets, all state on the host window."""

    def init_merge(self):
        self.merge_mode = False
        self.merge_images = []
        self.merge_selected = set()
        self._merge_cells = {}
        self._build_merge()

    def _build_merge(self):
        panel = QWidget(self)
        panel.setObjectName("mergePanel")
        lay = QVBoxLayout(panel)
        lay.setContentsMargins(0, 0, 0, 0)
        lay.setSpacing(8)
        top = QHBoxLayout()
        self.merge_label = _lab("Select Images (0 of 0 selected)", 13, True)
        self.merge_toggle_btn = _btn("Select All")
        self.merge_cancel_btn = _btn("Cancel")
        self.merge_toggle_btn.clicked.connect(self.toggle_merge_all)
        self.merge_cancel_btn.clicked.connect(self.close_merge)
        top.addWidget(self.merge_label)
        top.addStretch(1)
        lay.addLayout(top)
        self.merge_scroll = QScrollArea()
        self.merge_scroll.setWidgetResizable(True)
        self.merge_scroll.setHorizontalScrollBarPolicy(Qt.ScrollBarAlwaysOff)
        self.merge_scroll.setVerticalScrollBarPolicy(Qt.ScrollBarAsNeeded)
        self.merge_scroll.setStyleSheet("QScrollArea{border:none;background:transparent;} QScrollBar::add-page,QScrollBar::sub-page{background:transparent;}QScrollBar::add-line:vertical,QScrollBar::sub-line:vertical{height:0;}QScrollBar:vertical{background:transparent;width:6px} QScrollBar::handle:vertical{background:#40516A;border-radius:3px;min-height:16px}")
        self.merge_grid_widget = QWidget()
        self.merge_grid_widget.setStyleSheet("background:transparent;")
        self.merge_grid = QGridLayout(self.merge_grid_widget)
        self.merge_grid.setContentsMargins(2, 2, 2, 2)
        self.merge_grid.setSpacing(8)
        self.merge_scroll.setWidget(self.merge_grid_widget)
        lay.addWidget(self.merge_scroll, 1)
        self.merge_btn = _btn("Merge into PDF (0)", primary=True)
        self.merge_btn.setFixedHeight(30)
        self.merge_btn.clicked.connect(self._merge_now)
        footer = QHBoxLayout()
        footer.setSpacing(8)
        footer.addWidget(self.merge_toggle_btn)
        footer.addWidget(self.merge_cancel_btn)
        footer.addWidget(self.merge_btn, 1)
        lay.addLayout(footer)
        panel.setVisible(False)
        self.merge_panel = panel
        self.root_layout.addWidget(panel)

    def open_merge(self):
        self.merge_images = [it.text for it in self.items
                             if it.kind == "file" and Path(it.text).suffix.lower() in MERGE_IMAGES]
        if not self.merge_images:
            return
        order = [p for p in self.batch if p in self.merge_images]
        self.merge_images = order + [p for p in self.merge_images if p not in order]
        self.merge_selected = set(self.merge_images)
        self.merge_mode = True
        self.shelf_view = "merge"
        self._rebuild_merge_grid()
        self.merge_panel.setVisible(True)
        self.header.hide()
        self.ready_label.hide()
        self.strip_scroll.setVisible(False)
        self.status_label.setVisible(False)
        self.action_bar.setVisible(False)
        self.compress_panel.setVisible(False)
        self.convert_panel.setVisible(False)
        self._refresh_merge_bar()

    def close_merge(self):
        self.merge_mode = False
        self.merge_panel.setVisible(False)
        self.shelf_view = "shelf"
        self.header.show()
        self.status_label.setVisible(True)
        self._apply_view()
        self.update()

    def _rebuild_merge_grid(self):
        while self.merge_grid.count():
            item = self.merge_grid.takeAt(0)
            wd = item.widget()
            if wd is not None:
                wd.setParent(None)
                wd.deleteLater()
        self._merge_cells = {}
        for i, path in enumerate(self.merge_images):
            img = self.thumbnails.get(path) or thumbnail_image(path)
            cell = MergeCell(path, img, path in self.merge_selected, self.merge_grid_widget)
            cell.toggled.connect(self._toggle_cell)
            self._merge_cells[path] = cell
            self.merge_grid.addWidget(cell, i // 3, i % 3)

    def _refresh_merge_bar(self):
        k, n = len(self.merge_selected), len(self.merge_images)
        self.merge_label.setText(f"Select Images ({k} of {n} selected)")
        self.merge_toggle_btn.setText("Deselect All" if k == n and n else "Select All")
        self.merge_btn.setText(f"Merge into PDF ({k})")
        self.merge_btn.setEnabled(k > 0)
        for path, cell in self._merge_cells.items():
            cell.set_selected(path in self.merge_selected)

    def _toggle_cell(self, path):
        self.merge_selected.symmetric_difference_update({path})
        self._refresh_merge_bar()

    def toggle_merge_all(self):
        if len(self.merge_selected) == len(self.merge_images):
            self.merge_selected.clear()
        else:
            self.merge_selected = set(self.merge_images)
        self._refresh_merge_bar()

    def _merge_now(self):
        chosen = [p for p in self.merge_images if p in self.merge_selected]
        if not chosen:
            return
        self.close_merge()
        self._publish("file.merge_pdf", dict(input_paths=chosen))

    def activate_merge(self, name):
        if name in ("Select All", "Deselect All"):
            self.toggle_merge_all()
        elif name == "Cancel":
            self.close_merge()
        elif name.startswith("Merge into PDF"):
            self._merge_now()
        elif name.startswith("mergecell:"):
            self._toggle_cell(self.merge_images[int(name.split(":", 1)[1])])
