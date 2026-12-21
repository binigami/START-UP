//! One ordinary DEFLATE member; verification reopens the ZIP and compares every source byte.
use std::{
    fs::{File, OpenOptions},
    io::{self as stdio, BufReader, Read, Seek, SeekFrom, Write},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

fn io(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn check(c: &AtomicBool) -> Result<(), String> {
    if c.load(Ordering::Relaxed) {
        Err("Compression cancelled.".into())
    } else {
        Ok(())
    }
}
fn label(input: &Path) -> Result<&str, String> {
    input
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty() && !n.contains(['/', '\\', ':']) && *n != "." && *n != "..")
        .ok_or_else(|| "The filename cannot be stored safely in a ZIP.".into())
}
// A seekable counting sink gives the real lossless ZIP size, headers included,
// without writing a temporary file or assuming all parts compress like the first 64 KiB.
#[derive(Default)]
struct Count {
    pos: u64,
    end: u64,
}
impl Write for Count {
    fn write(&mut self, data: &[u8]) -> stdio::Result<usize> {
        self.pos = self
            .pos
            .checked_add(data.len() as u64)
            .ok_or_else(|| stdio::Error::other("ZIP size overflow"))?;
        self.end = self.end.max(self.pos);
        Ok(data.len())
    }
    fn flush(&mut self) -> stdio::Result<()> {
        Ok(())
    }
}
impl Seek for Count {
    fn seek(&mut self, to: SeekFrom) -> stdio::Result<u64> {
        self.pos = match to {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(n) => self.pos.checked_add_signed(n),
            SeekFrom::End(n) => self.end.checked_add_signed(n),
        }
        .ok_or_else(|| stdio::Error::other("Invalid ZIP seek"))?;
        Ok(self.pos)
    }
}
fn pack<W: Write + Seek>(
    input: &Path,
    size: u64,
    sink: W,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u8),
) -> Result<W, String> {
    check(cancel)?;
    if size == 0 {
        return Err("The file is empty.".into());
    }
    let mut src = BufReader::new(File::open(input).map_err(io)?).take(size.saturating_add(1));
    let mut z = ZipWriter::new(sink);
    z.start_file(
        label(input)?,
        SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .compression_level(Some(3))
            .large_file(size >= u64::from(u32::MAX)),
    )
    .map_err(io)?;
    let mut buf = [0u8; 65536];
    let mut seen = 0u64;
    loop {
        check(cancel)?;
        let n = src.read(&mut buf).map_err(io)?;
        if n == 0 {
            break;
        }
        seen = seen.saturating_add(n as u64);
        if seen > size {
            return Err("The source grew during compression.".into());
        }
        z.write_all(&buf[..n]).map_err(io)?;
        progress((seen.saturating_mul(100) / size).min(100) as u8);
    }
    if seen != size {
        return Err("The source changed during compression.".into());
    }
    check(cancel)?;
    z.finish().map_err(io)
}
pub(super) fn estimate(
    input: &Path,
    original: u64,
    cancel: &AtomicBool,
) -> Result<(u64, u64, u64), String> {
    let n = pack(input, original, Count::default(), cancel, |_| {})?
        .end
        .clamp(1, original);
    Ok((n, n, n))
}
pub(super) fn encode(
    input: &Path,
    output: &Path,
    _target: u64,
    _lossless: bool,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(&str, Option<u8>),
) -> Result<(), String> {
    check(cancel)?;
    let name = label(input)?;
    let size = input.metadata().map_err(io)?.len();
    progress("Packing ZIP…", Some(0));
    let out = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(output)
        .map_err(io)?;
    pack(input, size, out, cancel, |p| {
        progress("Packing ZIP…", Some(p))
    })?;
    check(cancel)?;
    progress("Checking integrity…", Some(0));
    let mut buf = [0u8; 65536];
    let mut archive = ZipArchive::new(File::open(output).map_err(io)?).map_err(io)?;
    if archive.len() != 1 {
        return Err("The archive did not pass its integrity check.".into());
    }
    let mut entry = archive.by_index(0).map_err(io)?;
    if entry.name() != name || entry.size() != size {
        return Err("The archive entry is incomplete.".into());
    }
    let mut source = File::open(input).map_err(io)?;
    let mut compare = [0u8; 65536];
    let mut seen = 0u64;
    loop {
        check(cancel)?;
        let n = entry.read(&mut buf).map_err(io)?;
        if n == 0 {
            break;
        }
        source.read_exact(&mut compare[..n]).map_err(io)?;
        if compare[..n] != buf[..n] {
            return Err("The restored bytes did not match the original.".into());
        }
        seen += n as u64;
        progress(
            "Checking integrity…",
            Some((seen.saturating_mul(100) / size).min(100) as u8),
        );
    }
    if seen != size || source.read(&mut buf[..1]).map_err(io)? != 0 {
        return Err("The source changed during compression.".into());
    }
    check(cancel)
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn txt_csv_json_log_and_markdown_round_trip_exactly() {
        let dir = tempfile::tempdir().unwrap();
        for ext in ["txt", "csv", "json", "log", "md"] {
            let p = dir.path().join(format!("hello.{ext}"));
            let out = dir.path().join("out.zip");
            let src = "hello,اردو,\\r\\n,\0\n".repeat(700);
            fs::write(&p, &src).unwrap();
            File::create(&out).unwrap();
            let c = AtomicBool::new(false);
            let (lf, s, r) = estimate(&p, src.len() as u64, &c).unwrap();
            assert!(lf > 0 && lf == s && s == r);
            encode(&p, &out, 1, true, &c, &mut |_, _| {}).unwrap();
            let mut z = ZipArchive::new(File::open(&out).unwrap()).unwrap();
            let mut restored = Vec::new();
            z.by_index(0).unwrap().read_to_end(&mut restored).unwrap();
            assert_eq!(restored, src.as_bytes());
            assert_eq!(out.metadata().unwrap().len(), lf);
            assert!(lf < src.len() as u64);
        }
    }
    #[test]
    fn exact_floor_includes_headers_and_incompressible_tail() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("log.txt");
        let o = d.path().join("out.zip");
        let mut data = vec![b'a'; 128 << 10];
        let mut bits = 1_u32;
        for _ in 0..(96 << 10) {
            bits ^= bits << 13;
            bits ^= bits >> 17;
            bits ^= bits << 5;
            data.push(bits as u8);
        }
        fs::write(&p, &data).unwrap();
        let c = AtomicBool::new(false);
        let guess = estimate(&p, data.len() as u64, &c).unwrap();
        let mut stages = Vec::new();
        encode(&p, &o, 1, false, &c, &mut |s, n| {
            stages.push((s.to_owned(), n))
        })
        .unwrap();
        let actual = o.metadata().unwrap().len();
        assert_eq!(guess, (actual, actual, actual));
        assert!(stages.contains(&("Packing ZIP…".into(), Some(100))));
        assert!(stages.contains(&("Checking integrity…".into(), Some(100))));
    }

    #[test]
    fn cancel_during_stream_and_empty_rejected() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a.txt");
        let o = d.path().join("o");
        File::create(&o).unwrap();
        fs::write(&p, []).unwrap();
        let c = AtomicBool::new(false);
        assert!(estimate(&p, 0, &c).is_err());
        fs::write(&p, vec![b'A'; 150000]).unwrap();
        assert!(encode(&p, &o, 1000, true, &c, &mut |_, _| c
            .store(true, Ordering::Relaxed))
        .is_err());
    }

    #[test]
    fn growing_file_aborts_cleanly_at_initial_size_cap() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("growing.log");
        // File on disk is 100 KiB, but initial_size passed to pack/estimate is 10 KiB
        // (simulating a log file that grew mid-compression).
        fs::write(&p, vec![b'x'; 100 * 1024]).unwrap();
        let c = AtomicBool::new(false);
        let err = estimate(&p, 10 * 1024, &c).unwrap_err();
        assert!(err.contains("grew"));
    }
}
