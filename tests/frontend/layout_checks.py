"""Shared checks for visible sibling geometry."""

class LayoutChecks:
    def _assert_clean(self, w, required):
        from PySide6.QtCore import QRect
        from PySide6.QtWidgets import QWidget
        widgets = [wd for wd in w.findChildren(QWidget) if wd.isVisible() and wd is not w]
        texts = [wd.text() or wd.accessibleName() for wd in widgets if hasattr(wd, "text")]
        for need in required:
            self.assertTrue(any(need in t for t in texts),
                            f"missing visible control {need!r}; have {texts}")
        win = QRect(0, 0, w.width(), w.height())

        def window_rect(wd):
            geo = wd.geometry()
            point = geo.topLeft()
            parent = wd.parentWidget()
            while parent is not None and parent is not w:
                point += parent.geometry().topLeft()
                parent = parent.parentWidget()
            return QRect(point, geo.size())

        for wd in widgets:
            rect = window_rect(wd)
            if any(root is wd or root.isAncestorOf(wd) for root in (getattr(w,"strip",None), getattr(w,"merge_grid_widget",None)) if root is not None):
                continue
            self.assertTrue(win.contains(rect),
                            f"{wd.__class__.__name__}({getattr(wd, 'text', lambda: '')()!r}) clipped: {rect} outside {win}")
        siblings = {}
        for wd in widgets:
            siblings.setdefault(id(wd.parentWidget()), []).append(wd)
        for group in siblings.values():
            for i, a in enumerate(group):
                for b in group[i + 1:]:
                    self.assertTrue(a.geometry().intersected(b.geometry()).isEmpty(),
                                    f"overlap {a.geometry()} vs {b.geometry()}")
