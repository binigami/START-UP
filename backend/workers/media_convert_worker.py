"""Isolated FFmpeg conversion with the file worker JSON contract."""
import json
from pathlib import Path
import shutil
import subprocess
import sys

from backend.core.artifacts import new_artifact
from backend.core.paths import CONVERTED_DIR


def progress(percent, stage):
    print(json.dumps(dict(type="progress", percent=int(percent), stage=stage)), flush=True)


def duration_seconds(exe, src):
    probe = shutil.which("ffprobe")
    if not probe:
        return None
    try:
        out = subprocess.run([probe, "-v", "error", "-show_entries", "format=duration",
                              "-of", "default=noprint_wrappers=1:nokey=1", str(src)],
                             capture_output=True, text=True, timeout=10)
        value = float(out.stdout.strip().splitlines()[0])
        return value if value > 0 else None
    except Exception:
        return None


def execute(job):
    exe = shutil.which("ffmpeg")
    if not exe:
        from imageio_ffmpeg import get_ffmpeg_exe
        exe = get_ffmpeg_exe()
    src = Path(job["input_path"]).resolve(strict=True)
    fmt = job["target_format"].lower()
    if fmt not in {"mp4", "mkv", "webm", "mov", "mp3", "gif"}:
        raise ValueError("Unsupported media format")
    options = {"mp3": ["-vn", "-c:a", "libmp3lame"],
               "gif": ["-an", "-vf", "fps=12,scale=640:-1:flags=lanczos"],
               "webm": ["-c:v", "libvpx-vp9", "-c:a", "libopus"]}
    args = options.get(fmt, ["-c:v", "libx264", "-c:a", "aac", "-pix_fmt", "yuv420p"])
    if fmt == "gif" and src.suffix.lower() in (".wav", ".mp3"):
        args = ["-filter_complex","showwaves=s=480x120:mode=line:rate=12:colors=0x38BDF8","-an"]
    mux = "matroska" if fmt == "mkv" else fmt
    total = duration_seconds(exe, src)
    progress(5, "Converting")
    with new_artifact(CONVERTED_DIR, CONVERTED_DIR, src.stem+"."+fmt) as (temp, published):
        proc = subprocess.Popen([exe, "-nostdin", "-y", "-loglevel", "error", "-i", str(src),
                                 *args, "-progress", "pipe:2", "-f", mux, str(temp)],
                                stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
        error_lines = []
        for line in proc.stderr:
            line = line.strip()
            if line.startswith("out_time_ms="):
                try:
                    used = int(line.split("=", 1)[1]) / 1_000_000
                except ValueError:
                    continue
                pct = 99 if total is None else max(5, min(99, round(used / total * 100)))
                progress(pct, "Converting")
            elif line and not line.startswith(("frame=", "out_time", "fps=", "bitrate=", "total_size=", "speed=", "progress=")):
                error_lines.append(line)
        proc.wait()
        if proc.returncode or not temp.stat().st_size:
            raise ValueError(" ".join(error_lines)[:180] or "No compatible stream")
    progress(100, "Done")
    return dict(ok=True, output_path=str(published[0]), original_bytes=src.stat().st_size,
                final_bytes=published[0].stat().st_size, error=None)


if __name__ == "__main__":
    try:
        result = execute(json.load(sys.stdin))
    except Exception as exc:
        result = dict(ok=False, error=str(exc), output_path=None, original_bytes=0, final_bytes=0)
    print(json.dumps(result))
    sys.exit(0 if result["ok"] else 1)
