"""Event-driven radial pages, sharing the desktop service's tool commands."""
from time import time
from pathlib import Path
from frontend.dock_popups import FullNoteViewer, CustomFocus, QuickNote
from frontend.theme_tokens import ThemeTokens as T

TOOLS = ("Shelf","OCR","Pin","Clipboard","Media","Focus","Notes","Settings","Eyedropper","Markup")
SYMBOLS = ("folder","ocr","pin","clipboard","media","timer","note","gear","eyedropper","capture")
TOOL_SYMBOLS = dict(zip(TOOLS,SYMBOLS))
LISTS = ("Clipboard","Shelf","Notes")


class RadialViews:
    def release_view(self):
        self.tick.stop()
        self.monitor.stop()
        self.turn.stop()
        for stop in self.stops:
            stop()
        self.stops.clear()
        if self.view=="Media":
            self.bus.publish("media.close",None)
        if self.view=="Audio":
            self.bus.publish("audio.close",None)
        self.pop.stop()
        self._set_pop(0.0)
        self.art = self.art_key = None
        self.rows = []
        self.hub = ""
        self.view = ""
        self.hot = -1

    def open_view(self,name):
        if name=="More":
            pinned = tuple(self.orb.store.get("dock.pinned_tools"))
            self.release_view()
            self.paths = ()
            self.page = 0
            self.hub = "more"
            self.view = "More"
            self.labels = tuple(t for t in TOOLS if t not in pinned) or ("Back",)
            self.rows = []
            self.thumbs = [None] * len(self.labels)
            self.update()
            if not self.isVisible():
                self.present(self.orb)
            return
        if name in ("OCR","Pin","Settings","Eyedropper","Markup","Mixer","Output"):
            if name in ("Mixer", "Output"):
                self.show_mixer(name)
                return
            self.hide()
            if name=="Settings":
                self.bus.publish("settings.open",None)
            elif name=="Eyedropper":
                self.bus.publish("capture.select","eyedrop")
            elif name=="Markup":
                self.bus.publish("capture.select","snip")
            else:
                self.bus.publish("capture.select",name.lower())
            return
        self.release_view()
        self.paths = ()
        self.page = 0
        self.view = name
        self.labels = self.main_labels() if name == "Main" else TOOLS
        if name in LISTS:
            self.hub = "notes" if name == "Notes" else ""
            if name == "Notes":
                self.stops.append(self.bus.subscribe("scratchpad.state",lambda _:self.updated.emit()))
            else:
                self.stops.append(self.bus.subscribe("pinboard.changed",lambda _:self.updated.emit()))
        elif name=="Media":
            self.stops.append(self.bus.subscribe("media.state",lambda _:self.updated.emit()))
            self.bus.publish("media.open",None)
        elif name=="Focus":
            self.stops.append(self.bus.subscribe("focus.state",lambda _:self.updated.emit()))
        self.refresh()
        if not self.isVisible():
            self.present(self.orb)

    def main_labels(self):
        pinned = tuple(self.orb.store.get("dock.pinned_tools"))
        extra = tuple(t for t in TOOLS if t not in pinned)
        return list(pinned) + (["More"] if extra else [])

    def symbols(self):
        return [TOOL_SYMBOLS.get(label,"hub" if label=="More" else "note") for label in self.labels]

    def refresh(self):
        if self.view in LISTS:
            if self.view == "Notes":
                state = self.bus.get_latest("scratchpad.state") or {}
                snippets = state.get("snippets", [])
                items = [{"id": s[0], "label": s[1], "content": s[2],
                          "kind": "text"} for s in snippets]
            else:
                items = self.orb.host.board.items()
                if self.view=="Clipboard":
                    items = [i for i in items if i.source=="pinboard"]+self.orb.host.history_items()
                    items = sorted(items,key=lambda i:i.created_at,reverse=True)
                    unique = {}
                    for item in items:
                        unique.setdefault((item.kind,item.text),item)
                    items = list(unique.values())
            wedges = self.orb.store.get("dock.visible_wedges", 6)
            self.pages = max(1,(len(items)+wedges-1)//wedges)
            self.page %= self.pages
            self.rows = items[self.page*wedges:self.page*wedges+wedges]
            if self.view == "Notes":
                self.labels = tuple(r.get("label") for r in self.rows)
                self.thumbs = [None] * len(self.rows)
            else:
                self.labels = tuple(Path(i.text).name if i.kind=="file" else i.text for i in self.rows)
                self.thumbs = [self.orb.host.board.preview(i.text) if i.kind=="file" else None for i in self.rows]
        elif self.view=="Focus":
            self.focus = self.bus.get_latest("focus.state") or {}
            status = self.focus.get("status")
            self.labels = ("15m","25m","45m","Custom",
                           {"running":"Pause","paused":"Resume"}.get(status,"Start"),"Reset")
        elif self.view=="Audio":
            a = self.audio = self.bus.get_latest("audio.state") or {}
            if getattr(self,"audio_page",0)==1:
                devices = a.get("devices") or []
                self.rows = devices
                self.labels = tuple(d.get("name") or "Output" for d in devices) or ("No output",)
            else:
                sessions = a.get("sessions") or []
                self.rows = sessions
                master = a.get("master")
                self.labels = tuple(
                    "%s %d%%" % (s.get("name") or "App", s.get("volume") or 0) for s in sessions) + (
                    "Master %s" % (("%d%%" % master) if master is not None else "n/a"),
                    "Outputs","Back")
        elif self.view=="Media":
            from frontend.media_view import cover_image
            m = self.media = self.bus.get_latest("media.state") or {}
            self.labels = ("Prev","Pause" if m.get("playing") else "Play","Next","Loop","Vol -","Vol +","Mixer","Output")
            if self.art is None or self.art_key!=m.get("art"):
                self.art_key = m.get("art")
                self.art = cover_image(self.art_key)
            if m.get("playing") and m.get("duration"):
                self.tick.start()
            else:
                self.tick.stop()
        self.update()

    def progress(self):
        if self.view=="Focus":
            return 1-self.focus.get("remaining",0)/max(1,self.focus.get("total",1))
        m = self.media
        elapsed = m.get("position") or 0
        if m.get("playing"):
            elapsed += max(0,time()-(m.get("updated_at") or time()))*(m.get("rate") or 1)
        return min(1,max(0,elapsed/(m.get("duration") or 1)))

    def activate(self,i):
        if self.view in ("Main","More"):
            self.open_view(self.labels[i])
        elif self.view in LISTS:
            item = self.rows[i]
            if self.view=="Shelf" and item.kind=="file":
                self.popup((item.text,),from_shelf=True)
            elif self.view == "Notes":
                if not hasattr(self.orb, "note_viewer") or self.orb.note_viewer is None:
                    self.orb.note_viewer = FullNoteViewer(self.bus)
                self.orb.note_viewer.set_item(item)
                super().hide()
                self.orb.note_viewer.popup(self.orb)
            else:
                self.bus.publish("history.copy",item)
                self.hide()
        elif self.view=="Media":
            if i>=6:
                self.open_view("Mixer" if i==6 else "Output")
                return
            action = ("previous_track","play_pause","next_track","loop","volume","volume")[i]
            value = None
            if action=="volume":
                current = self.media.get("volume")
                if current is None:
                    return
                value = max(0,min(100,current+(-5 if i==4 else 5)))
            elif not self.media.get("app_id"):
                return
            elif action=="loop":
                value = not self.media.get("loop_enabled")
            self.bus.publish("media."+action,value)
        elif self.view=="Audio":
            self.activate_audio(i)
        elif self.view=="Focus":
            if i==3:
                if not hasattr(self.orb, "custom_focus") or self.orb.custom_focus is None:
                    self.orb.custom_focus = CustomFocus(self.bus)
                self.hide()
                self.orb.custom_focus.popup(self.orb)
                return
            if i<3:
                cmd = ("set_preset","custom",(15,25,45)[i])
            else:
                cmd = (self.labels[i].lower(),)
            self.bus.publish("focus.command",cmd)
            self.refresh()
        elif self.view=="Files":
            self.orb.route(self.labels[i],self.paths)
            self.hide()

    def show_mixer(self,mode="Mixer"):
        self.release_view()
        self.paths = ()
        self.page = 0
        self.audio_page = 1 if mode=="Output" else 0
        self.view = "Audio"
        self.labels = TOOLS
        self.stops.append(self.bus.subscribe("audio.state",lambda _:self.updated.emit()))
        self.bus.publish("audio.open",None)
        self.refresh()
        if not self.isVisible():
            self.present(self.orb)

    def activate_audio(self,i):
        a = self.audio
        if getattr(self,"audio_page",0)==1:
            device = (a.get("devices") or [])[i] if i < len(a.get("devices") or []) else None
            if device:
                self.bus.publish("audio.set_device",device.get("id"))
            return
        sessions = a.get("sessions") or []
        if i < len(sessions):
            # Clicking an app cycles its volume in 10% steps (wheel adjusts the master).
            row = sessions[i]
            current = row.get("volume") or 0
            nxt = 100 if current>=100 else current+10
            self.bus.publish("audio.set_volume",[row.get("pid"),nxt])
        elif i==len(sessions):
            self.bus.publish("audio.toggle_master_mute",None)
        elif i==len(sessions)+1:
            self.audio_page = 1
            self.refresh()
        else:
            self.open_view("Media")

    def cycle(self,step):
        if self.view=="Audio" and getattr(self,"audio_page",0)==0:
            master = self.audio.get("master")
            if master is not None:
                delta = -5 if step>0 else 5
                self.bus.publish("audio.set_master",max(0,min(100,master+delta)))
            return
        if self.view in LISTS and self.pages>1:
            if self.orb.store.get("dock.scroll")=="Reversed":
                step = -step
            self.page = (self.page+step)%self.pages
            self.hot = -1
            self.refresh()
            if not self.orb.host.reduced:
                self.turn.stop()
                self.turn.setStartValue(12*step)
                self.turn.setEndValue(0.)
                self.turn.start()
