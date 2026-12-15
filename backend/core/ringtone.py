"""Short local timer sound with a generated two-partial fallback."""
from backend.core.paths import DATA_DIR, ensure_safe_write_path


def validate_wav(value):
    import wave
    path = ensure_safe_write_path(value)
    if path.suffix.lower() != ".wav" or not path.is_file():
        raise ValueError("Select an existing WAV file on D or E.")
    try:
        with wave.open(str(path), "rb") as sound:
            if not sound.readframes(1):
                raise ValueError("Empty WAV file")
    except (EOFError, wave.Error) as error:
        raise ValueError("Select a PCM WAV file.") from error
    return path


def bell():
    path = ensure_safe_write_path(DATA_DIR / "sounds/timer_ring.wav")
    if not path.exists():
        import math
        import struct
        import wave
        path.parent.mkdir(parents=True, exist_ok=True)
        rate = 22050
        frames = bytearray()
        for i in range(rate * 2):
            t = i / rate
            phase = math.tau * 660 * t
            amplitude = min(1, t * 80) * math.exp(-3.4 * t)
            tone = math.sin(phase) + .32 * math.sin(phase * 2)
            frames.extend(struct.pack("<h", round(13500 * amplitude * tone)))
        with wave.open(str(path), "wb") as out:
            out.setparams((1, 2, rate, 0, "NONE", "PCM"))
            out.writeframes(frames)
    return path


def play(custom=""):
    import winsound
    for value in ([custom, ""] if custom and custom != "builtin" else [""]):
        try:
            path = validate_wav(value) if value else bell()
            winsound.PlaySound(str(path), winsound.SND_FILENAME | winsound.SND_ASYNC | winsound.SND_NODEFAULT)
            return path
        except (ValueError, OSError, RuntimeError):
            continue
    winsound.MessageBeep()
    return None
