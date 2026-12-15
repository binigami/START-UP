"""Four surface states, with manual navigation and expiring backend cards."""
import heapq
from itertools import count
from time import monotonic

from PySide6.QtCore import QObject, QTimer, Signal

SIZES = {"rest": (196, 30), "peek": (360, 74), "expanded": (560, 256), "drop_action": (560, 256)}


class StateMachine(QObject):
    changed = Signal(str, object)

    def __init__(self, parent):
        super().__init__(parent)
        self.notice_factor = 1
        self.pending = []
        self.job = None
        self.sequence = count()
        self.base = "rest"
        self.dragging = False
        self.active = ("rest", None)
        self.timer = QTimer(self, singleShot=True)
        self.timer.timeout.connect(self.refresh)

    def navigate(self, state):
        if self.job and self.job.status == "processing":
            return
        self.job = None
        self.pending.clear()
        self.base = state
        self.dragging = False
        self.refresh()

    def offer(self, card):
        if card.status in ("processing", "complete", "failed"):
            self.job = card
            self.base = "expanded"
            self.refresh()
            return
        if card.ttl_ms <= 0:
            return
        if card.status in ("volume", "brightness", "battery"):
            self.pending = [entry for entry in self.pending if entry[3].status != card.status]
            heapq.heapify(self.pending)
        if card.priority in (6, 7):
            self.pending = [entry for entry in self.pending if entry[3].priority not in (6, 7)]
            heapq.heapify(self.pending)
        heapq.heappush(self.pending, (-card.priority, next(self.sequence),
                                      monotonic() + card.ttl_ms * self.notice_factor / 1000, card))
        self.refresh()

    def preview(self, card):
        self.base = "rest"
        self.pending.clear()
        self.dragging = False
        self.offer(card)

    def drag(self, active):
        self.dragging = active
        self.refresh()

    def dismiss_focus(self):
        self.pending = [entry for entry in self.pending if entry[3].status != "focus"]
        heapq.heapify(self.pending)
        self.refresh()

    def refresh(self):
        now = monotonic()
        while self.pending and self.pending[0][2] <= now:
            heapq.heappop(self.pending)
        self.timer.stop()
        current = (self.base, None)
        if self.pending:
            _, _, expires, card = self.pending[0]
            self.timer.start(max(1, round((expires - now) * 1000)))
            current = ("peek", card)
        if self.job and not (self.pending and card.status == "focus"):
            current = ("expanded", self.job)
        if self.dragging:
            current = ("drop_action", None)
        if current != self.active:
            self.active = current
            self.changed.emit(*current)
