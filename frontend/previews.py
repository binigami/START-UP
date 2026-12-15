"""Short-lived tray and surface previews."""
from backend.core.models import CardAction, SurfaceCard


class Previews:
    def preview(self, kind):
        if kind == "transfer":
            self.start_preview("Sample transfer")
            return
        cards = {
            "media": SurfaceCard("Media preview", "Now playing  ·  Ambient session",
                                 actions=(CardAction("Preview Call", "ui.preview.call"),)),
            "call": SurfaceCard("Call preview", "Voice call in progress"),
            "shelf": SurfaceCard("Shelf preview", "Sample document held for later"),
        }
        self.machine.preview(cards[kind])

    def start_preview(self, name):
        self.machine.preview(SurfaceCard("Transfer preview", name, 0, ttl_ms=4000))
        self.demo = name
        self.progress = 0.0
        self.fill.setDuration(1150)
        self.tween(self.fill, 0.0, 100.0)

    def finish_preview(self):
        if self.demo is not None:
            name = self.demo
            self.machine.preview(SurfaceCard("Ready (UI Preview)", name, 100, ttl_ms=2200))
