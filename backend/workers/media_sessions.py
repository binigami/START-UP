"""Windows transport subscriptions owned by the visible media page."""
import base64
from contextlib import suppress

MAX_ART = 512 * 1024


def resolve(op):
    if hasattr(type(op), "wait") and op.wait(3.0) == 0:
        op.cancel()
        raise TimeoutError()
    return op.get()


def artwork(reference):
    if not reference:
        return ""
    try:
        from winrt.windows.storage.streams import DataReader
        stream = resolve(reference.open_read_async())
        try:
            size = stream.size
            if not 0 < size <= MAX_ART:
                return ""
            reader = DataReader(stream)
            try:
                if resolve(reader.load_async(size)) != size:
                    return ""
                buf = bytearray(size)
                reader.read_bytes(buf)
                if buf.startswith((b"\xff\xd8\xff", b"\x89PNG\r\n\x1a\n")):
                    return base64.b64encode(buf).decode("ascii")
            finally:
                reader.close()
        finally:
            stream.close()
    except Exception:
        pass
    return ""


def metadata(props):
    def text(field):
        return " ".join((getattr(props, field, None) or "").split())[:512]
    return dict(title=text("title"), artist=text("artist"),
                art=artwork(getattr(props, "thumbnail", None)))


class Sessions:
    def __init__(self, manager, notify):
        self.manager = manager
        self.notify = notify
        self.global_hooks = []
        self.track_hooks = []
        self.players = {}
        self.active = None
        self.preferred = None
        for event in ("sessions_changed", "current_session_changed"):
            self.listen(manager, event, self.global_hooks)

    def listen(self, source, event, hooks):
        with suppress(Exception):
            remove = getattr(source, "remove_"+event)
            token = getattr(source, "add_"+event)(lambda *_: self.notify())
            hooks.append((remove, token))

    @staticmethod
    def clear(hooks):
        while hooks:
            remove, token = hooks.pop()
            with suppress(Exception):
                remove(token)

    def close(self):
        self.clear(self.track_hooks)
        self.clear(self.global_hooks)
        self.players.clear()
        self.active = None
        self.manager = None

    def select(self, app_id):
        if app_id in self.players:
            self.preferred = app_id

    def transport(self, action):
        if self.active is None:
            return
        with suppress(Exception):
            methods = {"next_track": "skip_next", "previous_track": "skip_previous",
                       "play_pause": "toggle_play_pause"}
            ok = resolve(getattr(self.active, "try_"+methods[action]+"_async")())
            if not ok and action == "play_pause":
                playing = self.active.get_playback_info().playback_status == 4
                resolve(self.active.try_pause_async() if playing else self.active.try_play_async())

    def snapshot(self):
        self.players = {}
        current = None
        with suppress(Exception):
            for session in self.manager.get_sessions():
                with suppress(Exception):
                    name = session.source_app_user_model_id or "Player"
                    key = name
                    i = 2
                    while key in self.players:
                        key = f"{name} ({i})"
                        i += 1
                    self.players[key] = session
            current = self.manager.get_current_session()
        if self.preferred not in self.players:
            self.preferred = None
        selected = self.preferred
        if not selected:
            selected = next((k for k, v in self.players.items() if v == current), None)
            if not selected:
                with suppress(Exception):
                    selected = current.source_app_user_model_id
            if selected not in self.players:
                selected = next(iter(self.players), "")
        session = self.players.get(selected)
        if self.active != session:
            self.clear(self.track_hooks)
            self.active = session
            if session:
                for event in ("media_properties_changed", "playback_info_changed"):
                    self.listen(session, event, self.track_hooks)
        state = dict(app_id=selected, sessions=list(self.players), playing=False,
                     can_toggle=False, can_next=False, can_previous=False, **metadata(None))
        if session:
            with suppress(Exception):
                info = session.get_playback_info()
                ctrl = info.controls
                playing = info.playback_status == 4
                state.update(playing=playing, can_next=bool(ctrl.is_next_enabled),
                             can_previous=bool(ctrl.is_previous_enabled),
                             can_toggle=bool(ctrl.is_play_pause_toggle_enabled or
                                             (ctrl.is_pause_enabled if playing else ctrl.is_play_enabled)))
            with suppress(Exception):
                state.update(metadata(resolve(session.try_get_media_properties_async())))
        return state
