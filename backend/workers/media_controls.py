"""GSMTC transport, system media keys and timeline snapshots."""
import ctypes as c
from datetime import timezone
import math
import time

KEYS = {"play_pause": 0xB3, "next_track": 0xB0, "previous_track": 0xB1}


class Keyboard(c.Structure):
    _fields_ = [("vk", c.c_ushort), ("scan", c.c_ushort), ("flags", c.c_uint),
                ("time", c.c_uint), ("extra", c.c_size_t)]


class Payload(c.Union):
    # INPUT reserves room for MOUSEINPUT even for keyboard events.
    _fields_ = [("keyboard", Keyboard), ("storage", c.c_byte * (32 if c.sizeof(c.c_void_p)==8 else 24))]


class Input(c.Structure):
    _fields_ = [("kind", c.c_uint), ("data", Payload)]


def media_key(vk):
    events = (Input*2)()
    for event, flags in zip(events, (1, 3)):
        event.kind = 1
        event.data.keyboard = Keyboard(vk, 0, flags)
    return c.windll.user32.SendInput(2, events, c.sizeof(Input)) == 2


def resolve(op):
    if hasattr(type(op), "wait") and op.wait(3.0) == 0:
        op.cancel()
        raise TimeoutError()
    return op.get()


def execute(session, action, value=None, send=media_key):
    if session is None:
        return "no session"

    def attempt(method, *args):
        try:
            op = getattr(session, "try_"+method+"_async")(*args)
            return bool(resolve(op))
        except Exception:
            return False

    if action == "play_pause":
        try:
            status = session.get_playback_info().playback_status
        except Exception:
            status = None
        verb = {4: "pause", 5: "play", 3: "play"}.get(status)
        if verb and attempt(verb):
            return verb
        if attempt("toggle_play_pause"):
            return "toggle_play_pause"
    elif action in ("next_track", "previous_track"):
        verb = "skip_next" if action == "next_track" else "skip_previous"
        if attempt(verb):
            return verb
    else:
        try:
            if action == "seek":
                ticks = max(0, round(float(value)*10_000_000))
                return "seek" if attempt("change_playback_position", ticks) else "rejected"
            if action == "shuffle":
                active = value if value is not None else not session.get_playback_info().is_shuffle_active
                return "shuffle" if attempt("change_shuffle_active", bool(active)) else "rejected"
            if action == "repeat":
                from winrt.windows.media import MediaPlaybackAutoRepeatMode as Repeat
                modes = (Repeat.NONE, Repeat.TRACK, Repeat.LIST)
                if value is None:
                    current = session.get_playback_info().auto_repeat_mode
                    value = {0: 2, 2: 1, 1: 0}.get(current, 2)
                mode = modes[value]
                return "repeat" if attempt("change_auto_repeat_mode", mode) else "rejected"
        except Exception:
            pass
        return "unsupported"
    key = KEYS[action]
    return f"SendInput/{key:#x}" if send(key) else "SendInput failed"


def timeline(session, info):
    data = dict(duration=0, position=0, rate=1, updated_at=0, can_seek=False,
                shuffle=None, repeat=None)
    try:
        if isinstance(info.is_shuffle_active, bool):
            data["shuffle"] = info.is_shuffle_active
        if info.auto_repeat_mode in (0, 1, 2):
            data["repeat"] = int(info.auto_repeat_mode)
    except Exception:
        pass
    try:
        props = session.get_timeline_properties()
        end = props.end_time.total_seconds()
        position = props.position.total_seconds()
        rate = info.playback_rate
        if rate is None or not math.isfinite(rate):
            rate = 1
        stamp = props.last_updated_time
        updated = (stamp if stamp.tzinfo else stamp.replace(tzinfo=timezone.utc)).timestamp()
        if updated <= 0:
            updated = time.time()
        if 0 < end < 1_000_000_000:
            data.update(duration=end, position=max(0, min(position, end)), rate=rate,
                        updated_at=updated, can_seek=bool(info.controls.is_playback_position_enabled))
    except Exception:
        pass
    return data
