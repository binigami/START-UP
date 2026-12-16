"""Windows transport subscriptions owned by the visible media page."""
import base64
from contextlib import suppress

from backend.workers.media_controls import execute, resolve, timeline

MAX_ART = 512 * 1024

# Call / communication apps are never surfaced as controllable media.
CALL_TOKENS = ("teams", "zoom", "phone_link", "phonelink", "whatsapp", "discord",
               "skype", "signal", "messenger", "hangouts", "googletalk", "meet")

VLC_APP_ID = "VLC media player"


def is_call(app_id):
    probe = (app_id or "").casefold()
    probe = probe.replace(".", "_").replace("!", "_")
    return any(token in probe for token in CALL_TOKENS)


def playback(session):
    try:
        return session.get_playback_info().playback_status
    except Exception:
        return None


def vlc_present():
    """True when a visible VLC media player window is open on the desktop."""
    import ctypes
    user32 = ctypes.windll.user32
    found = []

    def probe(hwnd, _):
        if user32.IsWindowVisible(hwnd):
            length = user32.GetWindowTextLengthW(hwnd)
            if length:
                buf = ctypes.create_unicode_buffer(length + 1)
                user32.GetWindowTextW(hwnd, buf, length + 1)
                if "VLC" in buf.value:
                    found.append(buf.value)
        return True

    user32.EnumWindows(ctypes.WINFUNCTYPE(ctypes.c_int, ctypes.c_void_p, ctypes.c_void_p)(probe), None)
    return bool(found)


def artwork(reference):
    if not reference:
        return ""
    try:
        stream = resolve(reference.open_read_async())
        try:
            size = stream.size
            if not 0 < size <= MAX_ART:
                return ""
            from winrt.windows.storage.streams import DataReader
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
    def __init__(self, manager, notify, fetch=None):
        self.fetch = fetch
        self.revision = 0
        self.manager = manager
        self.notify = notify
        self.global_hooks = []
        self.track_hooks = []
        self.players = {}
        self.cached = metadata(None)
        self.active = None
        self.preferred = None
        self.vlc_active = False
        for event in ("sessions_changed", "current_session_changed"):
            self.listen(manager, event, self.global_hooks)

    def listen(self, source, event, hooks):
        with suppress(Exception):
            remove = getattr(source, "remove_"+event)
            def changed(*_):
                if self.fetch:
                    self.notify("tick" if event in ("timeline_properties_changed", "playback_info_changed") else "refresh")
                else:
                    self.notify()
            token = getattr(source, "add_"+event)(changed)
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

    def transport(self, action, value=None):
        if self.active is None and self.vlc_active:
            # VLC and other desktop players that expose no WinRT transport.
            from backend.workers.media_controls import media_key, KEYS
            if action in ("play_pause", "next_track", "previous_track"):
                return ("SendInput/%#x" % KEYS[action]) if media_key(KEYS[action]) else "SendInput failed"
            return "unsupported"
        return execute(self.active, action, value)

    def snapshot(self, fast=False):
        self.players = {}
        current = None
        with suppress(Exception):
            for session in self.manager.get_sessions():
                with suppress(Exception):
                    name = session.source_app_user_model_id or "Player"
                    if is_call(name):
                        continue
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
            if not selected or selected not in self.players:
                # No current session: prefer a PLAYING desktop player (Spotify, VLC, ...)
                # over paused browser sessions.
                playing = next((k for k, s in self.players.items()
                                if playback(s) == 4), None)
                selected = playing if playing is not None else (
                    selected if selected in self.players else next(iter(self.players), ""))
        session = self.players.get(selected)
        if self.active != session:
            self.clear(self.track_hooks)
            fast = False
            self.active = session
            self.cached = metadata(None)
            if session:
                for event in ("media_properties_changed", "playback_info_changed", "timeline_properties_changed"):
                    self.listen(session, event, self.track_hooks)
        state = dict(app_id=selected, sessions=list(self.players), playing=False,
                     can_toggle=False, can_next=False, can_previous=False, **metadata(None))
        if session:
            # Transport keys are available even when a browser omits capability bits.
            state.update(can_toggle=True, can_next=True, can_previous=True)
            with suppress(Exception):
                info = session.get_playback_info()
                state.update(playing=info.playback_status == 4, **timeline(session, info))
            if not fast:
                self.revision += 1
                if self.fetch:
                    self.fetch(session, self.revision)
                else:
                    with suppress(Exception):
                        self.cached = metadata(resolve(session.try_get_media_properties_async()))
            state.update(self.cached)
        self.vlc_active = self._vlc_fallback(state)
        return state

    def _vlc_fallback(self, state):
        # A visible VLC player surfaces when no WinRT session is actively playing.
        if state.get("playing"):
            return False
        try:
            present = vlc_present()
        except Exception:
            present = False
        if not present:
            return False
        state.update(app_id=VLC_APP_ID, playing=False, can_toggle=True,
                     can_next=True, can_previous=True, title="VLC media player")
        sessions = list(state.get("sessions") or [])
        if VLC_APP_ID not in sessions:
            sessions.append(VLC_APP_ID)
        state["sessions"] = sessions
        return True
