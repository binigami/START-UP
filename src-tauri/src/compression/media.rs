//! Media stays in its original container. Mapping every stream before overriding
//! individual encoders is intentional: a second language, cover image, subtitle,
//! commentary track or attachment must never disappear to meet a size target.
use crate::converter::optional::{executable, input_args, run_media_checked};
use serde_json::Value;
use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
type R<T> = Result<T, String>;

#[derive(Debug)]
struct Stream {
    index: usize,
    kind: String,
    codec: String,
    cover: bool,
    alpha: bool,
    language: String,
    channels: u64,
    rate: u64,
    width: u64,
    height: u64,
    fps: f64,
    duration: Option<f64>,
    frames: Option<u64>,
    rotation: i32,
    payload_hint: Option<u64>,
}
impl Stream {
    fn video(&self) -> bool {
        self.kind == "video" && !self.cover && !self.alpha
    }
    fn audio(&self) -> bool {
        self.kind == "audio"
    }
    fn min_rate(&self, ext: &str) -> f64 {
        if self.video() {
            return ((self.width * self.height) as f64 * self.fps.clamp(1., 120.) * 0.040)
                .clamp(110_000., 12_000_000.);
        }
        if self.audio() {
            if ext == "wav" {
                return (self.rate.min(16_000) * self.channels * self.wav_bits()) as f64;
            }
            return (self.channels * 32_000) as f64;
        }
        0.
    }
    fn wav_bits(&self) -> u64 {
        if self.codec == "pcm_u8" {
            8
        } else {
            16
        }
    }
}
struct Probe {
    streams: Vec<Stream>,
    seconds: f64,
    chapters: Vec<(f64, f64)>,
    original_bytes: Option<u64>,
}
fn number(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str()?.parse().ok())
        .filter(|n| n.is_finite())
}
fn bytes(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_str()?.parse().ok())
}
fn time_tag(v: &Value) -> Option<f64> {
    let mut parts = v.as_str()?.split(':');
    let h = parts.next()?.parse::<u64>().ok()?;
    let m = parts.next()?.parse::<u64>().ok()?;
    let s = parts.next()?.parse::<f64>().ok()?;
    (parts.next().is_none() && m < 60 && (0.0..60.).contains(&s))
        .then_some(h as f64 * 3600. + m as f64 * 60. + s)
}
fn parse(v: &Value) -> R<Probe> {
    let seconds = number(&v["format"]["duration"])
        .filter(|s| *s > 0.0 && *s <= 31_536_000.)
        .ok_or("The Media Engine could not measure a reliable duration. Nothing was changed.")?;
    let entries = v["streams"]
        .as_array()
        .filter(|s| !s.is_empty() && s.len() <= 128)
        .ok_or("Cannot safely enumerate the media tracks.")?;
    let mut streams = Vec::new();
    for (i, e) in entries.iter().enumerate() {
        if e["index"].as_u64() != Some(i as u64) {
            return Err("Unrecognized media track layout.".into());
        }
        let kind = e["codec_type"]
            .as_str()
            .ok_or("Unidentified track; the original was kept.")?
            .to_owned();
        let codec = e["codec_name"]
            .as_str()
            .ok_or("Unidentified track encoding; the original was kept.")?
            .to_owned();
        let w = e["width"].as_u64().unwrap_or(0);
        let h = e["height"].as_u64().unwrap_or(0);
        let channels = e["channels"].as_u64().unwrap_or(0);
        let rate = e["sample_rate"]
            .as_str()
            .and_then(|n| n.parse().ok())
            .unwrap_or(0);
        if kind == "audio" && (!(1..=64).contains(&channels) || !(1..=768000).contains(&rate))
            || kind == "video" && (!(1..=32768).contains(&w) || !(1..=32768).contains(&h))
        {
            return Err("Unknown or unsupported track dimensions. Nothing was changed.".into());
        }
        let fps = e["avg_frame_rate"]
            .as_str()
            .and_then(|s| s.split_once('/'))
            .and_then(|(a, b)| Some(a.parse::<f64>().ok()? / b.parse::<f64>().ok()?))
            .filter(|n| n.is_finite() && *n > 0.)
            .unwrap_or(24.);
        let fmt = e["pix_fmt"].as_str().unwrap_or("");
        let alpha = [
            "yuva", "gbrap", "rgba", "bgra", "argb", "abgr", "ya8", "ya16", "pal8",
        ]
        .iter()
        .any(|p| fmt.starts_with(p));
        let duration = number(&e["duration"])
            .or_else(|| time_tag(&e["tags"]["DURATION"]))
            .filter(|n| *n > 0.);
        // Prefer counted track bytes (common in Matroska), then fixed attachment
        // payloads. An untagged subtitle/cover must not be budgeted as free.
        let payload_hint = bytes(&e["tags"]["NUMBER_OF_BYTES"])
            .or_else(|| bytes(&e["tags"]["NUMBER_OF_BYTES-eng"]))
            .or_else(|| {
                (kind == "attachment")
                    .then(|| bytes(&e["extradata_size"]))
                    .flatten()
            })
            .or_else(|| {
                let bps = bytes(&e["bit_rate"]).filter(|n| *n > 0)?;
                Some((bps as f64 * duration.unwrap_or(seconds) / 8.).ceil() as u64)
            });
        streams.push(Stream {
            index: i,
            kind,
            codec,
            cover: e["disposition"]["attached_pic"].as_u64() == Some(1),
            alpha,
            language: e["tags"]["language"]
                .as_str()
                .unwrap_or("und")
                .to_lowercase(),
            channels,
            rate,
            width: w,
            height: h,
            fps,
            duration,
            payload_hint,
            frames: e["nb_frames"].as_str().and_then(|n| n.parse().ok()),
            rotation: e["side_data_list"]
                .as_array()
                .and_then(|l| l.iter().find_map(|d| d["rotation"].as_i64()))
                .unwrap_or(0)
                .rem_euclid(360) as i32,
        });
    }
    let mut chapters = Vec::new();
    if let Some(ch) = v["chapters"].as_array() {
        for c in ch {
            chapters.push((
                number(&c["start_time"]).ok_or("Unreadable chapter timing.")?,
                number(&c["end_time"]).ok_or("Unreadable chapter timing.")?,
            ));
        }
    }
    Ok(Probe {
        streams,
        seconds,
        chapters,
        original_bytes: bytes(&v["format"]["size"]),
    })
}
fn ext(input: &Path) -> R<String> {
    let e = input
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if matches!(e.as_str(), "mp4" | "mkv" | "mov" | "webm" | "wav" | "mp3") {
        Ok(e)
    } else {
        Err("Not a supported compression container.".into())
    }
}
fn bins(ffmpeg: &Path) -> R<(PathBuf, PathBuf)> {
    let bin =
        executable(ffmpeg, "ffmpeg").ok_or("Select the local Media Engine in Settings first.")?;
    let probe = bin.with_file_name(format!("ffprobe{}", std::env::consts::EXE_SUFFIX));
    let probe=executable(&probe,"ffprobe").ok_or("This Media Engine is missing its companion ffprobe. Locate the full package or reinstall it in Settings.")?;
    Ok((bin, probe))
}
fn strings(a: &[&str]) -> Vec<OsString> {
    a.iter().map(Into::into).collect()
}
fn probe(bin: &Path, p: &Path, ext: &str, cancel: &AtomicBool) -> R<Probe> {
    let mut args=strings(&["-v","error","-show_entries",
        "stream=index,codec_name,codec_type,width,height,pix_fmt,channels,sample_rate,avg_frame_rate,duration,nb_frames,bit_rate,extradata_size:stream_tags=language,DURATION,NUMBER_OF_BYTES,NUMBER_OF_BYTES-eng:stream_side_data=rotation:stream_disposition=attached_pic:format=duration,size:chapter=start_time,end_time","-of","json"]);
    args.extend(input_args(p, ext)?);
    let out = run_media_checked(
        bin,
        &args,
        Duration::from_secs(30),
        true,
        None,
        Some(cancel),
    )?;
    parse(
        &serde_json::from_slice(&out)
            .map_err(|_| "Unreadable media inventory; the original was kept.")?,
    )
}
fn source_probe(bin: &Path, path: &Path, ext: &str, cancel: &AtomicBool) -> R<Probe> {
    let mut scan = probe(bin, path, ext, cancel)?;
    // Small local files often omit byte counts for a few subtitle/cover tracks.
    // Count their packet lengths without decoding frames or copying file bytes.
    // Never scan an unbounded movie once per track just to populate the picker.
    if scan.original_bytes.is_some_and(|n| n <= 16 * 1024 * 1024) {
        for stream in scan
            .streams
            .iter_mut()
            .filter(|s| {
                !s.audio() && !s.video() && s.kind != "attachment" && s.payload_hint.is_none()
            })
            .take(3)
        {
            let mut args = strings(&["-v", "error", "-select_streams"]);
            args.push(stream.index.to_string().into());
            args.extend(strings(&["-show_entries", "packet=size", "-of", "csv=p=0"]));
            args.extend(input_args(path, ext)?);
            // run_media_checked bounds captured output at 64 KiB. A full buffer
            // could be truncated; keep the conservative reserve in that case.
            if let Ok(out) =
                run_media_checked(bin, &args, Duration::from_secs(3), true, None, Some(cancel))
            {
                if out.len() < 65_536 {
                    stream.payload_hint = std::str::from_utf8(&out).ok().and_then(|csv| {
                        csv.lines().try_fold(0_u64, |sum, line| {
                            sum.checked_add(line.trim().parse::<u64>().ok()?)
                        })
                    });
                }
            }
            if cancel.load(Ordering::Acquire) {
                return Err("Compression cancelled. The original was kept.".into());
            }
        }
    }
    Ok(scan)
}

const SIZE_MARGIN: f64 = 0.95;

impl Probe {
    fn copied_bytes(&self) -> u64 {
        // Covers, alpha video, subtitles, artwork, attachments and unknown
        // tracks are stream-copied. Reserve their budget before assigning bits
        // to the encoders. If the inventory is incomplete, err on the side of
        // a higher slider floor rather than promising to shrink opaque tracks.
        let mut unknown = false;
        let mut known = 0_u64;
        let mut reducible = 0_u64;
        for stream in &self.streams {
            if stream.video() || stream.audio() {
                reducible = reducible.saturating_add(stream.payload_hint.unwrap_or(0));
            } else if let Some(size) = stream.payload_hint {
                known = known.saturating_add(size);
            } else {
                unknown = true;
            }
        }
        if !unknown {
            return known.min(self.original_bytes.unwrap_or(u64::MAX));
        }
        known
            .max(
                self.original_bytes
                    .unwrap_or(known)
                    .saturating_sub(reducible),
            )
            .min(self.original_bytes.unwrap_or(u64::MAX))
    }

    fn min_bps(&self, ext: &str) -> f64 {
        self.streams.iter().map(|s| s.min_rate(ext)).sum()
    }
    fn floor(&self, ext: &str) -> u64 {
        let payload = self.min_bps(ext) * self.seconds / 8. / SIZE_MARGIN;
        self.copied_bytes()
            .saturating_add(payload.ceil() as u64)
            .max(1)
    }
    fn picker_floor(&self, ext: &str) -> u64 {
        // The bitrate floor is a codec limit, not a byte-perfect container.
        // Leave extra space in the picker for short-clip VBR startup and
        // per-track mux tables. On a miss the encoder is still allowed to try
        // that very same minimum bitrate rather than wasting this reserve.
        let floor = self.floor(ext);
        let variable = floor.saturating_sub(self.copied_bytes());
        let reserve = match ext {
            "wav" => 128,
            "mp3" => 1024,
            _ => 2048_u64
                .saturating_add(1024 * self.streams.len() as u64)
                .saturating_add(variable / 16),
        };
        floor.saturating_add(reserve)
    }
}
pub(super) fn estimate(
    input: &Path,
    ffmpeg: &Path,
    original: u64,
    cancel: &AtomicBool,
) -> R<(u64, u64, u64)> {
    let kind = ext(input)?;
    let (_, ffprobe) = bins(ffmpeg)?;
    let scan = source_probe(&ffprobe, input, &kind, cancel)?;
    // The encoder and estimator share the very same reserve and quality floors.
    let safe = scan.picker_floor(&kind).clamp(1, original.max(1));
    let balanced = (original / 5 * 3).max(safe).min(original);
    Ok((original, safe, balanced))
}
fn arg(args: &mut Vec<OsString>, key: &str, index: usize, value: impl ToString) {
    args.push(format!("-{key}:{index}").into());
    args.push(value.to_string().into());
}
fn make_args(
    src: &Path,
    out: &Path,
    ext: &str,
    scan: &Probe,
    requested: u64,
    lossless: bool,
) -> R<Vec<OsString>> {
    let mut a = strings(&[
        "-nostdin",
        "-hide_banner",
        "-v",
        "error",
        "-xerror",
        "-n",
        "-stats_period",
        "0.1",
        "-filter_threads",
        "2",
    ]);
    a.push("-noautorotate".into());
    a.extend(input_args(src, ext)?);
    a.extend(strings(&[
        "-map",
        "0",
        "-map_metadata",
        "0",
        "-map_chapters",
        "0",
        "-c",
        "copy",
        "-copy_unknown",
    ]));
    let min = scan.min_bps(ext);
    let variable_bytes = requested.saturating_sub(scan.copied_bytes());
    let total = (variable_bytes as f64 * 8. * SIZE_MARGIN / scan.seconds).max(min);
    let potential_audio = scan
        .streams
        .iter()
        .filter(|s| s.audio())
        .map(|s| (s.channels * 96_000) as f64)
        .sum::<f64>();
    let video_min = scan
        .streams
        .iter()
        .filter(|s| s.video())
        .map(|s| s.min_rate(ext))
        .sum::<f64>();
    let audio_min = min - video_min;
    let audio_pool = if video_min > 0. {
        (total * 0.18)
            .min(potential_audio)
            .max(audio_min)
            .min(total - video_min)
    } else {
        total
    };
    for s in &scan.streams {
        if lossless {
            continue;
        }
        let i = s.index;
        if s.video() {
            let rate = ((total - audio_pool) * s.min_rate(ext) / video_min)
                .clamp(s.min_rate(ext), 200_000_000.) as u64;
            let web = ext == "webm";
            arg(&mut a, "c", i, if web { "libvpx-vp9" } else { "libx264" });
            arg(&mut a, "b", i, rate);
            arg(&mut a, "threads", i, 2);
            arg(&mut a, "fps_mode", i, "passthrough");
            if web {
                arg(&mut a, "deadline", i, "realtime");
                arg(&mut a, "cpu-used", i, 6);
                arg(&mut a, "row-mt", i, 1);
            } else {
                arg(&mut a, "preset", i, "veryfast");
                arg(&mut a, "maxrate", i, rate);
                arg(&mut a, "bufsize", i, rate.saturating_mul(2));
            }
        } else if s.audio() {
            let rate = (audio_pool * s.min_rate(ext) / audio_min.max(1.)).max(s.min_rate(ext));
            match ext {
                "wav" => {
                    arg(
                        &mut a,
                        "c",
                        i,
                        if s.wav_bits() == 8 {
                            "pcm_u8"
                        } else {
                            "pcm_s16le"
                        },
                    );
                    let ideal = (rate / (s.channels * s.wav_bits()) as f64).round() as u64;
                    let floor = s.rate.min(16_000);
                    let new = [
                        8_000, 11_025, 16_000, 22_050, 24_000, 32_000, 44_100, 48_000, 88_200,
                        96_000, 192_000,
                    ]
                    .into_iter()
                    .chain([s.rate])
                    .filter(|r| *r <= ideal && *r <= s.rate && *r >= floor)
                    .max()
                    .unwrap_or(floor);
                    arg(&mut a, "ar", i, new);
                }
                "mp3" => {
                    // LAME accepts discrete CBR steps; never request an invalid arbitrary bitrate.
                    let rate = (rate / 1000.) as u32;
                    let n = [
                        32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
                    ]
                    .into_iter()
                    .filter(|n| *n <= rate)
                    .max()
                    .unwrap_or(32);
                    arg(&mut a, "c", i, "libmp3lame");
                    arg(&mut a, "b", i, n * 1000);
                }
                _ => {
                    let web = ext == "webm";
                    arg(&mut a, "c", i, if web { "libopus" } else { "aac" });
                    arg(
                        &mut a,
                        "b",
                        i,
                        rate.min(if web { 510_000. } else { 512_000. }) as u64,
                    );
                }
            }
        }
    }
    a.extend(strings(&[
        "-progress",
        "pipe:1",
        "-nostats",
        "-f",
        if ext == "mkv" { "matroska" } else { ext },
    ]));
    a.push(
        crate::converter::paths::external_path(out)
            .as_os_str()
            .into(),
    );
    Ok(a)
}
fn verify(before: &Probe, after: &Probe, lossless: bool) -> R<()> {
    let bad =
        "The result did not preserve the original tracks, chapters or duration. Nothing was saved.";
    if (before.seconds - after.seconds).abs() > 0.25
        || before.streams.len() != after.streams.len()
        || before.chapters.len() != after.chapters.len()
        || before
            .chapters
            .iter()
            .zip(&after.chapters)
            .any(|(a, b)| (a.0 - b.0).abs() > 0.25 || (a.1 - b.1).abs() > 0.25)
    {
        return Err(bad.into());
    }
    for (a, b) in before.streams.iter().zip(&after.streams) {
        if a.kind != b.kind
            || a.cover != b.cover
            || (a.alpha && !b.alpha)
            || a.language != b.language
            || (a.audio() && a.channels != b.channels)
            || ((lossless || (!a.video() && !a.audio())) && a.codec != b.codec)
            || (a.kind == "video"
                && (a.width != b.width || a.height != b.height || a.rotation != b.rotation))
            || (a.video() && a.frames.is_some() && a.frames != b.frames)
            || a.duration
                .is_some_and(|d| b.duration.is_none_or(|other| (d - other).abs() > 0.25))
        {
            return Err(bad.into());
        }
    }
    Ok(())
}
fn retry_budget(target: u64, budget: u64, measured: u64, copied: u64, floor: u64) -> u64 {
    // Scale the controllable part of the measured output, not the artwork,
    // captions or other immutable payload. A small allowance covers VBR noise.
    let ratio =
        target.saturating_sub(copied) as f64 / measured.saturating_sub(copied).max(1) as f64;
    let adjusted = ((budget.saturating_sub(copied) as f64) * ratio * SIZE_MARGIN) as u64;
    copied
        .saturating_add(adjusted)
        .min(budget.saturating_sub(1))
        .max(floor)
}

pub(super) fn encode(
    input: &Path,
    out: &Path,
    ffmpeg: &Path,
    target: u64,
    lossless: bool,
    cancel: &AtomicBool,
    report: &mut dyn FnMut(&str, Option<u8>),
) -> R<()> {
    let ext = ext(input)?;
    let (bin, probe_bin) = bins(ffmpeg)?;
    if fs::symlink_metadata(out).is_ok() {
        return Err("The compression output must be a new private file.".into());
    }
    report("Scanning file…", None);
    let scan = source_probe(&probe_bin, input, &ext, cancel)?;
    let folder = out.parent().ok_or("No temporary output folder.")?;
    let attempts = tempfile::tempdir_in(folder)
        .map_err(|e| format!("Cannot create a private encoding folder: {e}"))?;
    let floor = scan.floor(&ext);
    let mut budget = target;
    let mut best: Option<(u64, PathBuf)> = None;
    let mut previous_plan = Vec::new();
    let mut encodes = 0;
    for pass in 1..=3 {
        let dest = attempts.path().join(format!("pass-{pass}.{ext}"));
        let args = make_args(input, &dest, &ext, &scan, budget, lossless)?;
        // Compare effective encoder options, excluding the unique destination.
        // WAV/MP3 discrete rates or capped audio streams often yield the same
        // command for two different byte requests: never re-encode that plan.
        let plan = &args[..args.len() - 1];
        if plan == previous_plan {
            if pass == 2 && budget > floor {
                budget = floor;
                continue;
            }
            break;
        }
        previous_plan = plan.to_vec();
        encodes += 1;
        let label = format!("Encoding pass {encodes}…");
        report(&label, Some(0));
        let mut high_water = 0;
        run_media_checked(
            &bin,
            &args,
            Duration::from_secs(6 * 60 * 60),
            false,
            Some(((scan.seconds * 1e6) as u64, &mut |p| {
                // Interleaved tracks may report an earlier output timestamp.
                // Keep the genuine high-water mark within this pass only.
                if p > high_water {
                    high_water = p;
                    report(&label, Some(p));
                }
            })),
            Some(cancel),
        )?;
        report(&label, Some(100));
        report("Checking integrity…", None);
        verify(&scan, &probe(&probe_bin, &dest, &ext, cancel)?, lossless)?;
        let size = fs::metadata(&dest)
            .map_err(|e| format!("Cannot read verified media result: {e}"))?
            .len();
        if best.as_ref().is_none_or(|(n, _)| size < *n) {
            best = Some((size, dest));
        }
        if lossless || size <= target || budget <= floor {
            break;
        }
        // Usually one pass. Retry from measured bytes, and try the safe floor
        // only if distinct encoder settings could still improve an overshoot.
        budget = if pass == 1 {
            retry_budget(target, budget, size, scan.copied_bytes(), floor)
        } else {
            floor
        };
    }
    if cancel.load(Ordering::Acquire) {
        return Err("Compression cancelled. The original was kept.".into());
    }
    let (_, best) = best.ok_or("No safe media result was produced.")?;
    fs::rename(best, out).map_err(|e| format!("Cannot stage the verified result: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn inventory() -> Value {
        json!({
            "format":{"duration":"8.0"}, "chapters":[{"start_time":"0","end_time":"4"}],
            "streams":[
                {"index":0,"codec_type":"video","codec_name":"h264","width":640,"height":480,"avg_frame_rate":"30/1","duration":"8","nb_frames":"240"},
                {"index":1,"codec_type":"audio","codec_name":"aac","sample_rate":"48000","channels":2,"duration":"8","tags":{"language":"eng"}},
                {"index":2,"codec_type":"audio","codec_name":"aac","sample_rate":"48000","channels":1,"tags":{"language":"urd","DURATION":"00:00:07.800"}},
                {"index":3,"codec_type":"subtitle","codec_name":"ass","tags":{"language":"urd"}},
                {"index":4,"codec_type":"attachment","codec_name":"ttf"},
                {"index":5,"codec_type":"video","codec_name":"mjpeg","width":400,"height":400,"disposition":{"attached_pic":1}}
            ]
        })
    }
    fn all_flags(args: &[OsString], name: &str) -> Vec<String> {
        args.windows(2)
            .filter(|p| p[0] == name)
            .map(|p| p[1].to_string_lossy().into_owned())
            .collect()
    }
    #[test]
    fn target_bitrate_maps_every_track_and_uses_the_local_input_sandbox() {
        let b = parse(&inventory()).unwrap();
        let path = Path::new("clip original.mkv");
        let args = make_args(path, Path::new("staged.mkv"), "mkv", &b, 1_000_000, false).unwrap();
        assert_eq!(all_flags(&args, "-map"), ["0"]);
        assert_eq!(all_flags(&args, "-c"), ["copy"]);
        assert_eq!(all_flags(&args, "-map_chapters"), ["0"]);
        assert_eq!(all_flags(&args, "-protocol_whitelist"), ["file"]);
        assert_eq!(all_flags(&args, "-c:0"), ["libx264"]);
        assert_eq!(all_flags(&args, "-c:1"), ["aac"]);
        assert_eq!(all_flags(&args, "-c:2"), ["aac"]);
        assert!(
            all_flags(&args, "-c:3").is_empty()
                && all_flags(&args, "-c:4").is_empty()
                && all_flags(&args, "-c:5").is_empty()
        );
        let combined: u64 = (0..=2)
            .map(|n| {
                all_flags(&args, &format!("-b:{n}"))[0]
                    .parse::<u64>()
                    .unwrap()
            })
            .sum();
        assert!((949_995..=950_000).contains(&combined));
        let remux = make_args(path, Path::new("test.mov"), "mov", &b, 3, true).unwrap();
        assert_eq!(all_flags(&remux, "-map"), ["0"]);
        assert!(all_flags(&remux, "-c:0").is_empty());
        assert_eq!(all_flags(&remux, "-enable_drefs"), ["0"]);
        assert_eq!(all_flags(&remux, "-use_absolute_path"), ["0"]);
        assert!(args
            .iter()
            .all(|flag| flag != "-shortest" && flag != "-t" && flag != "-an" && flag != "-sn"));
    }
    #[test]
    fn verifier_rejects_missing_shortened_or_changed_tracks_even_if_overall_duration_matches() {
        let source = inventory();
        let before = parse(&source).unwrap();
        verify(&before, &parse(&source).unwrap(), false).unwrap();
        for case in 0..10 {
            let mut changed = source.clone();
            match case {
                0 => {
                    changed["streams"].as_array_mut().unwrap().pop();
                }
                1 => changed["format"]["duration"] = json!("7"),
                2 => changed["streams"][0]["nb_frames"] = json!("239"),
                3 => changed["streams"][2]["tags"]["DURATION"] = json!("00:00:06.00"),
                4 => changed["streams"][1]["channels"] = json!(1),
                5 => changed["streams"][2]["tags"]["language"] = json!("eng"),
                6 => changed["streams"][4]["codec_name"] = json!("other"),
                7 => changed["streams"][5]["disposition"]["attached_pic"] = json!(0),
                8 => changed["chapters"] = json!([]),
                _ => changed["streams"][0]["side_data_list"] = json!([{"rotation":90}]),
            }
            assert!(
                verify(&before, &parse(&changed).unwrap(), false).is_err(),
                "case {case}"
            );
        }
        let mut padded = source.clone();
        padded["format"]["duration"] = json!("8.015");
        verify(&before, &parse(&padded).unwrap(), false).unwrap();
    }
    #[test]
    fn impossible_target_has_nonzero_bitrate_floors_and_alpha_is_copied() {
        let mut v = inventory();
        v["streams"][0]["pix_fmt"] = json!("yuva444p10le");
        let alpha = parse(&v).unwrap();
        let args = make_args(
            Path::new("in.mkv"),
            Path::new("out.mkv"),
            "mkv",
            &alpha,
            1,
            false,
        )
        .unwrap();
        assert!(all_flags(&args, "-c:0").is_empty());
        assert_eq!(all_flags(&args, "-b:1"), ["64000"]);
        let mut stripped = v.clone();
        stripped["streams"][0]["pix_fmt"] = json!("yuv444p");
        assert!(verify(&alpha, &parse(&stripped).unwrap(), false).is_err());
        v["format"]["duration"] = json!("NaN");
        assert!(parse(&v).is_err());
    }
    #[test]
    fn copied_payload_and_quality_floor_are_shared_with_encoder() {
        let mut v = inventory();
        v["format"]["size"] = json!("5000000");
        v["streams"][3]["tags"]["NUMBER_OF_BYTES-eng"] = json!("4000");
        v["streams"][4]["extradata_size"] = json!(32000);
        v["streams"][5]["tags"]["NUMBER_OF_BYTES"] = json!("400000");
        let p = parse(&v).unwrap();
        assert_eq!(p.copied_bytes(), 436000);
        let target = 2_530_000;
        let args = make_args(
            Path::new("x.mkv"),
            Path::new("out.mkv"),
            "mkv",
            &p,
            target,
            false,
        )
        .unwrap();
        let total: u64 = (0..=2)
            .map(|i| {
                all_flags(&args, &format!("-b:{i}"))[0]
                    .parse::<u64>()
                    .unwrap()
            })
            .sum();
        assert!((total as f64 - (target - 436000) as f64 * SIZE_MARGIN).abs() <= 3.);
        assert_eq!(all_flags(&args, "-preset:0"), ["veryfast"]);
        assert_eq!(all_flags(&args, "-stats_period"), ["0.1"]);
        assert!(p.picker_floor("mkv") > p.floor("mkv"));
        assert_eq!(
            p.floor("mkv"),
            436000 + (p.min_bps("mkv") / SIZE_MARGIN).ceil() as u64
        );
    }

    #[test]
    fn vbr_retry_tracks_observed_overshoot_without_undershooting_safe_floor() {
        let reserve = 450_000;
        let budget = retry_budget(2_530_000, 2_530_000, 3_210_000, reserve, 800_000);
        assert!(budget > 800_000 && budget < 2_530_000);
        assert!(
            (reserve + (3_210_000 - reserve) * (budget - reserve) / (2_530_000 - reserve))
                <= 2_530_000
        );
        assert_eq!(retry_budget(20, 25, 100, 30, 40), 40);
        let mut v = inventory();
        v["format"]["size"] = json!("5000000");
        v["streams"][0]["bit_rate"] = json!("3600000");
        // Unknown bodies + extradata may consume the unaccounted portion.
        assert_eq!(parse(&v).unwrap().copied_bytes(), 1_400_000);
    }
}
