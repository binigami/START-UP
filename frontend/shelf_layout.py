"""Layout construction for the three shelf pages."""
from PySide6.QtCore import Qt
from PySide6.QtWidgets import QButtonGroup, QHBoxLayout, QSlider, QVBoxLayout, QWidget
from frontend.shelf_widgets import StripScroll, TILE_H, _btn, _lab
from frontend.tool_pages import ToolPages
from frontend.themes import EMERALD, MUTED, font

PRESETS = {"500 KB": 500000, "1 MB": 1000000, "2 MB": 2000000}


class ShelfLayout:
    def toggle_overflow(self):
        self._overflow_open = not getattr(self, "_overflow_open", False)
        self.overflow_bar.setVisible(self._overflow_open)
        from frontend.icons import icon
        self.more_btn.setIcon(icon("chevron_up" if self._overflow_open else "hub", "#D7E7FA"))
        self.more_btn.setToolTip("Less" if self._overflow_open else "More")

    def sync_pinned(self, pinned):
        head = self.header.layout()
        for name, button in self.tool_buttons.items():
            if name in pinned:
                head.insertWidget(head.indexOf(self.more_btn), button)
            else:
                self.overflow_layout.addWidget(button)
            button.show()
        self.more_btn.setVisible(bool(set(self.tool_buttons)-set(pinned)))
        self._pinned_bar_tools = tuple(pinned)

    def _build_studio(self):
        host = self
        root = QVBoxLayout(host)
        host.setStyleSheet("QToolTip{color:#F8FAFC;background:#1C2330;border:1px solid #344256;padding:4px}")
        root.setSizeConstraint(root.SizeConstraint.SetNoConstraint)
        self.root_layout = root
        root.setContentsMargins(14, 12, 14, 12)
        root.setSpacing(8)
        self.header = QWidget()
        self.header.setFixedHeight(38)
        head = QHBoxLayout(self.header)
        head.setContentsMargins(0, 0, 0, 0)
        head.setSpacing(4)
        self.title_label = _lab("Shelf · 0", 13, True)
        self.title_label.setFixedWidth(56)
        head.addWidget(self.title_label)
        self.tools = ToolPages(self)
        self.tools.badge(head)
        head.addStretch(1)
        self.tool_buttons = {}
        all_tools = (("Grab Text", "ocr", "ocr"),
                     ("Pin Screen", "pin", "pin"),
                     ("Eyedropper", "eyedrop", "eyedropper"),
                     ("Markup Snip", "snip", "capture"))
        pinned = tuple(self.settings.get("island.pinned_tools")) if self.settings else tuple(t for t, _, _ in all_tools)
        for name, mode, symbol in all_tools:
            button = _btn(name, symbol=symbol, compact=True)
            button.clicked.connect(lambda _, m=mode: self._publish("capture.select", m))
            key = {"Grab Text": "OCR", "Pin Screen": "Pin", "Eyedropper": "Eyedropper",
                   "Markup Snip": "Markup"}[name]
            self.tool_buttons[key] = button
            if key in pinned:
                head.addWidget(button)
        self.media_panel = None
        self.media_btn = _btn("Media", symbol="media", compact=True)
        self.media_btn.clicked.connect(self.toggle_media)
        self.tool_buttons["Media"] = self.media_btn
        if "Media" in pinned:
            head.addWidget(self.media_btn)
        history = _btn("Clipboard", symbol="clipboard", compact=True)
        history.clicked.connect(self.show_history)
        self.tool_buttons["Clipboard"] = history
        if "Clipboard" in pinned:
            head.addWidget(history)
        self.tools.buttons(head)
        for key in ("Focus", "Notes"):
            widget = getattr(self.tools, "_pinned_buttons", {}).get(key)
            if widget is not None:
                self.tool_buttons[key] = widget
        ALL = ("Shelf","Media","Focus","Clipboard","OCR","Pin","Notes","Eyedropper","Markup","Settings")
        self.more_btn = _btn("More", symbol="hub", compact=True)
        self.more_btn.clicked.connect(self.toggle_overflow)
        self.more_btn.setVisible(any(t not in pinned for t in ALL))
        head.addWidget(self.more_btn)
        head.addStretch(1)
        self.orb_btn = _btn("Switch to Dock", symbol="hub", compact=True)
        self.orb_btn.clicked.connect(self.collapse_to_dock)
        head.addWidget(self.orb_btn)
        self.settings_btn = _btn("Settings", symbol="gear", compact=True)
        self.settings_btn.clicked.connect(lambda: self._publish("settings.open", None))
        self.tool_buttons["Settings"] = self.settings_btn
        if "Settings" in pinned:
            head.addWidget(self.settings_btn)
        self.clear_btn = _btn("Clear", symbol="trash", compact=True)
        self.collapse_btn = _btn("Collapse", symbol="chevron_up", compact=True)
        self.clear_btn.clicked.connect(self._on_clear)
        self.collapse_btn.clicked.connect(lambda: self.rest())
        head.addWidget(self.clear_btn)
        head.addWidget(self.collapse_btn)
        self._overflow_open = False
        root.addWidget(self.header)
        self.overflow_bar = QWidget(host)
        self.overflow_layout = QHBoxLayout(self.overflow_bar)
        self.overflow_layout.setContentsMargins(14, 0, 14, 6)
        self.overflow_layout.setSpacing(4)
        self.overflow_bar.setVisible(False)
        root.addWidget(self.overflow_bar)
        self.tool_buttons["Shelf"] = _btn("Shelf",symbol="folder",compact=True)
        self.tool_buttons["Shelf"].clicked.connect(self.drawer)
        self.sync_pinned(pinned)
        self.strip_scroll = StripScroll(host)
        self.strip_scroll.setWidgetResizable(False)
        self.strip_scroll.setHorizontalScrollBarPolicy(Qt.ScrollBarAsNeeded)
        self.strip_scroll.setVerticalScrollBarPolicy(Qt.ScrollBarAlwaysOff)
        self.strip_scroll.setFixedHeight(TILE_H + 12)
        self.strip_scroll.setStyleSheet(
            "QScrollArea{border:none;background:transparent;}"
            "QScrollBar::add-page,QScrollBar::sub-page{background:transparent;}QScrollBar::add-line:horizontal,QScrollBar::sub-line:horizontal{width:0;}QScrollBar:horizontal{height:6px;background:transparent;}"
            "QScrollBar::handle:horizontal{background:rgba(255,255,255,60);border-radius:3px;min-width:20px;}")
        self.strip = QWidget()
        self.strip_layout = QHBoxLayout(self.strip)
        self.strip_layout.setContentsMargins(2, 2, 2, 2)
        self.strip_layout.setSpacing(8)
        self.strip_scroll.setWidget(self.strip)
        self.strip.setAutoFillBackground(False)
        self.strip_scroll.viewport().setAutoFillBackground(False)
        root.addWidget(self.strip_scroll)
        self.status_label = _lab("", 12, False, MUTED)
        self.ready_label = _lab("Ready to Paste (Ctrl+V)", 11, True, EMERALD)
        self.ready_label.setVisible(False)
        st = QHBoxLayout()
        self.status_label.setMinimumWidth(0)
        st.addWidget(self.status_label)
        st.addWidget(self.ready_label)
        st.addStretch(1)
        root.addLayout(st)
        self.action_bar = QWidget(host)
        ab = QHBoxLayout(self.action_bar)
        ab.setContentsMargins(0, 0, 0, 0)
        ab.setSpacing(8)
        self.compress_btn = _btn("Compress", symbol="compress")
        self.convert_btn = _btn("Convert", symbol="convert")
        self.merge_open = _btn("Merge PDF", symbol="merge")
        self.copy_btn = _btn("Copy", symbol="copy", primary=True)
        self.compress_btn.clicked.connect(lambda: self.show_view("compress"))
        self.convert_btn.clicked.connect(lambda: self.show_view("convert"))
        self.merge_open.clicked.connect(self.open_merge)
        self.copy_btn.clicked.connect(self._on_copy)
        for b in (self.compress_btn, self.convert_btn, self.merge_open, self.copy_btn):
            ab.addWidget(b, 1)
        root.addWidget(self.action_bar)
        self.compress_panel = QWidget(host)
        cb = QVBoxLayout(self.compress_panel)
        cb.setContentsMargins(0, 0, 0, 0)
        cb.setSpacing(8)
        top = QHBoxLayout()
        self.c_name = _lab("", 13, True)
        self.c_back = _btn("Back", symbol="chevron_left")
        self.c_back.clicked.connect(lambda: self.show_view("shelf"))
        top.addWidget(self.c_name)
        top.addStretch(1)
        top.addWidget(self.c_back)
        cb.addLayout(top)
        mid = QHBoxLayout()
        self.c_sizes = _lab("", 12, False, MUTED)
        mid.addWidget(self.c_sizes)
        mid.addStretch(1)
        self.c_preset_group = QButtonGroup(host)
        self.c_preset_group.setExclusive(True)
        for name in PRESETS:
            pb = _btn(name)
            pb.setCheckable(True)
            pb.clicked.connect(lambda _=False, n=name: self._set_preset(n))
            self.c_preset_group.addButton(pb)
            mid.addWidget(pb)
        cb.addLayout(mid)
        bot = QHBoxLayout()
        self.c_slider = QSlider(Qt.Horizontal, host)
        from frontend.themes import SLIDER
        self.c_slider.setStyleSheet(SLIDER)
        self.c_sizes.setStyleSheet("color:#BEE8FF;background:#17293A;border-radius:10px;padding:5px")
        self.c_sizes.setFont(font(11))
        self.c_slider.setRange(10, 95)
        self.c_slider.setValue(50)
        self.c_slider.setFixedHeight(24)
        self.c_pct = _lab("50%")
        self.c_now = _btn("Compress Now", primary=True)
        self.c_slider.valueChanged.connect(self._on_slider)
        self.c_now.clicked.connect(self._on_compress_now)
        bot.addWidget(self.c_slider, 1)
        bot.addWidget(self.c_pct)
        bot.addWidget(self.c_now)
        cb.addLayout(bot)
        self.compress_panel.setVisible(False)
        root.addWidget(self.compress_panel)
        self.convert_panel = QWidget(host)
        vb = QVBoxLayout(self.convert_panel)
        vb.setContentsMargins(0, 0, 0, 0)
        vb.setSpacing(8)
        vtop = QHBoxLayout()
        self.v_name = _lab("", 13, True)
        self.v_back = _btn("Back", symbol="chevron_left")
        self.v_back.clicked.connect(lambda: self.show_view("shelf"))
        vtop.addWidget(self.v_name)
        vtop.addStretch(1)
        vtop.addWidget(self.v_back)
        vb.addLayout(vtop)
        self.v_row = QHBoxLayout()
        self.v_row.setSpacing(8)
        vb.addLayout(self.v_row)
        self.convert_panel.setVisible(False)
        root.addWidget(self.convert_panel)
        self.hint_label = _lab("Drop files here to get started", 14, True)
        self.hint_label.setStyleSheet("background:#161B24;color:#BCD1E5;border:1px dashed #33455C;border-radius:16px")
        self.hint_label.setAlignment(Qt.AlignCenter)
        self.hint_label.setVisible(False)
        root.addWidget(self.hint_label)
        self.root_layout = root


    def toggle_media(self):
        if self.orb_rest():
            wheel = self.orb.wheel
            if wheel.view=="Media":
                wheel.hide()
            else:
                wheel.open_view("Media")
            return
        if self.capture_active or (self.machine.job and self.machine.job.status == "processing"):
            return
        self.reveal()
        if self.media_panel is not None and not self.media_panel.isHidden():
            self.rest()
            return
        self.tools.hide()
        self.drawer()
        if self.history_panel:
            self.history_panel.hide()
        self.merge_mode = False
        self.shelf_view = "shelf"
        self._hide_studio(None)
        if self.media_panel is None:
            from frontend.media_view import MediaView
            self.media_panel = MediaView(self)
            self.root_layout.addWidget(self.media_panel)
        self.media_panel.show()
        self.frame_rate()
        self.scale_controls()
        self.last_tab = "Media"

    def close_media(self):
        self.last_tab = "Shelf"
        self.media_panel.hide()
        self._sync_mode(None)
        self.hint_label.setVisible(not self.items)

    def show_history(self):
        from frontend.clipboard_view import ClipboardView
        self._hide_studio(None)
        if self.history_panel is None:
            self.history_panel = ClipboardView(self)
            self.root_layout.addWidget(self.history_panel)
        self.history_panel.refresh()
        self.history_panel.show()
        self.scale_controls()
        self.last_tab = "Clipboard"

    def close_history(self):
        self.last_tab = "Shelf"
        self.history_panel.hide()
        self._sync_mode(None)
        self.hint_label.setVisible(not self.items)
