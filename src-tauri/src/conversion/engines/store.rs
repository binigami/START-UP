//! Publish a verified engine generation with a same-volume atomic pointer change.
//! No archive pathname is ever used as an output path.
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};
use tempfile::{NamedTempFile, TempDir};
const MARK: &str = ".startup-managed-v1";
const PROOF: &[u8] = b"START-UP media engine storage v1\n";
const PTR: &str = "current";
pub(super) const MAX_ARCHIVE: u64 = 340 * 1024 * 1024;
const MAX_BINARY: u64 = 340 * 1024 * 1024;
const NAMES: [&str; 2] = ["ffmpeg.exe", "ffprobe.exe"];
pub(super) type R<T> = Result<T, String>;
fn err(e: io::Error) -> String {
    format!("Windows could not access the engine files: {e}. Close any running conversions and check the folder permissions.")
}
pub(super) fn cancelled(c: &AtomicBool) -> R<()> {
    if c.load(Ordering::Acquire) {
        Err("Cancelled.".into())
    } else {
        Ok(())
    }
}
pub(super) fn link(m: &fs::Metadata) -> bool {
    crate::platform::storage::linked(m)
}
pub(super) fn safe_dir(p: &Path, create: bool) -> R<()> {
    if !p.is_absolute() {
        return Err("Choose an absolute local folder.".into());
    }
    #[cfg(windows)]
    crate::platform::storage::local_drive(p)?;
    let mut d = PathBuf::new();
    for c in p.components() {
        d.push(c);
        if matches!(c, Component::ParentDir) {
            return Err("Choose a folder without parent traversal.".into());
        }
        let Component::Normal(name) = c else { continue };
        #[cfg(windows)]
        if name.to_string_lossy().contains(':') {
            return Err("Alternate file streams are not engine folders.".into());
        }
        #[cfg(not(windows))]
        let _ = name;
        if create && !d.exists() {
            match fs::create_dir(&d) {
                Ok(()) => (),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
                Err(e) => return Err(err(e)),
            }
        }
        let m = fs::symlink_metadata(&d).map_err(err)?;
        if !m.is_dir() || link(&m) {
            return Err("Choose a normal local folder, not a link or a junction.".into());
        }
    }
    Ok(())
}
/// Prevent a Windows junction/directory from being swapped while another
/// process receives an archive path. Keep each ancestor pinned, not just root.
pub(super) fn pin_existing_dirs(p: &Path) -> R<Vec<File>> {
    safe_dir(p, false)?;
    #[cfg(windows)]
    {
        let mut d = PathBuf::new();
        let mut pins = Vec::new();
        for c in p.components() {
            d.push(c);
            if !matches!(c, Component::Normal(_)) {
                continue;
            }
            let f = crate::platform::storage::pin_dir(&d).map_err(err)?;
            let metadata = f.metadata().map_err(err)?;
            if !metadata.is_dir() || link(&metadata) {
                return Err("Engine folder changed or became a link.".into());
            }
            pins.push(f);
        }
        Ok(pins)
    }
    #[cfg(not(windows))]
    Ok(Vec::new())
}
fn plain(path: &Path) -> R<u64> {
    let m = fs::symlink_metadata(path).map_err(err)?;
    if !m.is_file() || link(&m) {
        return Err("An engine file is a link or is not a regular file.".into());
    }
    Ok(m.len())
}
fn marker(path: &Path) -> R<()> {
    if plain(path)? != PROOF.len() as u64 || fs::read(path).map_err(err)? != PROOF {
        return Err("This folder was not created by the engine manager.".into());
    }
    Ok(())
}
fn root(base: &Path, create: bool) -> R<PathBuf> {
    safe_dir(base, create)?;
    let r = base.join("ffmpeg");
    if create {
        match fs::create_dir(&r) {
            Ok(()) => {
                File::create_new(r.join(MARK))
                    .and_then(|mut f| {
                        f.write_all(PROOF)?;
                        f.sync_all()
                    })
                    .map_err(err)?;
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
            Err(e) => return Err(err(e)),
        }
    }
    safe_dir(&r, false)?;
    marker(&r.join(MARK))?;
    Ok(r)
}
fn current(r: &Path) -> R<Option<PathBuf>> {
    read_pointer(r, false)
}
fn recover(r: &Path) -> R<Option<PathBuf>> {
    read_pointer(r, true)
}
fn read_pointer(r: &Path, repair: bool) -> R<Option<PathBuf>> {
    let invalid = || {
        if !repair {
            return Err("The engine manifest is invalid.".into());
        }
        let quarantine = tempfile::Builder::new()
            .prefix("invalid-pointer-")
            .tempdir_in(r)
            .map_err(err)?;
        fs::rename(r.join(PTR), quarantine.path().join(PTR)).map_err(err)?;
        let _ = quarantine.keep();
        Ok(None)
    };
    let p = r.join(PTR);
    match fs::symlink_metadata(&p) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(err(e)),
        Ok(_) => (),
    }
    if plain(&p)? > 80 {
        return invalid();
    }
    let v = match fs::read_to_string(p) {
        Ok(v) => v,
        Err(e) if e.kind() == io::ErrorKind::InvalidData => return invalid(),
        Err(e) => return Err(err(e)),
    };
    let id = v.trim_end();
    if !id.strip_prefix("gen-").is_some_and(|s| {
        s.len() >= 6
            && s.len() <= 64
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    }) {
        return invalid();
    }
    let p = r.join(id);
    for path in std::iter::once(p.clone())
        .chain(std::iter::once(p.join(MARK)))
        .chain(NAMES.map(|n| p.join(n)))
    {
        let m = match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return invalid(),
            Err(e) => return Err(err(e)),
            Ok(m) => m,
        };
        if link(&m) || if path == p { !m.is_dir() } else { !m.is_file() } {
            return invalid();
        }
        if path == p.join(MARK)
            && (m.len() != PROOF.len() as u64 || fs::read(&path).map_err(err)? != PROOF)
        {
            return invalid();
        }
    }
    Ok(Some(p))
}
pub(super) fn active(base: &Path) -> Option<PathBuf> {
    current(&root(base, false).ok()?).ok().flatten()
}
// Counts actual managed-file lengths, including a prior generation that Windows
// still has open. Never count arbitrary files in the engine or output folder.
pub(super) fn disk_bytes(base: &Path) -> Option<u64> {
    let r = root(base, false).ok()?;
    let mut total = plain(&r.join(MARK)).ok()?;
    if let Ok(n) = plain(&r.join(PTR)) {
        total = total.checked_add(n)?;
    }
    for item in fs::read_dir(&r).ok()? {
        let e = item.ok()?;
        if !e.file_name().to_string_lossy().starts_with("gen-") {
            continue;
        }
        let p = e.path();
        if safe_dir(&p, false).is_err() || marker(&p.join(MARK)).is_err() {
            continue;
        }
        total = total.checked_add(plain(&p.join(MARK)).ok()?)?;
        for n in NAMES {
            if let Ok(v) = plain(&p.join(n)) {
                total = total.checked_add(v)?
            }
        }
    }
    Some(total)
}
fn validate_gen(p: &Path) -> R<()> {
    safe_dir(p, false)?;
    marker(&p.join(MARK))?;
    // Never recursively remove an arbitrary tree, even inside a managed folder.
    for entry in fs::read_dir(p).map_err(err)? {
        let e = entry.map_err(err)?;
        let name = e.file_name();
        if name != MARK && !NAMES.iter().any(|n| name == *n) {
            return Err(
                "Extra files were found in the engine folder; they were left untouched.".into(),
            );
        }
        plain(&e.path())?;
    }
    Ok(())
}
fn wipe_gen(p: &Path) -> R<()> {
    validate_gen(p)?;
    for n in NAMES {
        let f = p.join(n);
        if f.exists() {
            fs::remove_file(f).map_err(err)?
        }
    }
    fs::remove_file(p.join(MARK)).map_err(err)?;
    fs::remove_dir(p).map_err(err)
}
fn publish(r: &Path, stage: TempDir, c: &AtomicBool) -> R<()> {
    let prev = recover(r)?;
    File::create_new(stage.path().join(MARK))
        .and_then(|mut m| {
            m.write_all(PROOF)?;
            m.sync_all()
        })
        .map_err(err)?;
    let name = stage
        .path()
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("Bad storage folder name.")?
        .to_owned();
    let mut ptr = NamedTempFile::new_in(r).map_err(err)?;
    ptr.write_all(name.as_bytes())
        .and_then(|_| ptr.as_file().sync_all())
        .map_err(err)?;
    cancelled(c)?;
    let published = stage.keep();
    if let Err(e) = ptr.persist(r.join(PTR)) {
        let _ = wipe_gen(&published);
        return Err(err(e.error));
    }
    if let Some(old) = prev {
        let _ = wipe_gen(&old);
    } // In-use old generations can be swept by Uninstall.
    Ok(())
}
fn safe_entry(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('/')
        && !name.contains(['\\', ':'])
        && !name.chars().any(char::is_control)
        && name
            .trim_end_matches('/')
            .split('/')
            .all(|v| !v.is_empty() && v != "." && v != ".." && !v.ends_with(['.', ' ']))
}
pub(super) fn checksum(text: &str) -> R<[u8; 32]> {
    let v = text.trim();
    if v.len() != 64 || !v.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("The publisher's checksum is not valid. Try again later.".into());
    }
    let mut out = [0; 32];
    for (i, n) in out.iter_mut().enumerate() {
        *n = u8::from_str_radix(&v[i * 2..i * 2 + 2], 16).map_err(|_| "Invalid checksum.")?
    }
    Ok(out)
}
pub(super) fn verify(pkg: &Path, expected: [u8; 32], c: &AtomicBool) -> R<File> {
    plain(pkg)?;
    let mut f = crate::platform::engine_install::archive_handle(pkg).map_err(err)?;
    let n = f.metadata().map_err(err)?.len();
    if n == 0 || n > MAX_ARCHIVE {
        return Err("The download size is outside the supported range.".into());
    }
    let mut hash = Sha256::new();
    let mut buf = [0; 65536];
    loop {
        cancelled(c)?;
        let n = f.read(&mut buf).map_err(err)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    let got: [u8; 32] = hash.finalize().into();
    if got != expected {
        return Err(
            "The download did not match the publisher's SHA-256. Nothing was installed. Retry."
                .into(),
        );
    }
    use std::io::Seek;
    f.rewind().map_err(err)?;
    Ok(f)
}
fn pe(path: &Path) -> R<()> {
    use std::io::{Seek, SeekFrom};
    let mut f = File::open(path).map_err(err)?;
    let mut b = [0u8; 64];
    f.read_exact(&mut b).map_err(err)?;
    if &b[..2] != b"MZ" {
        return Err("An engine executable was not a Windows program.".into());
    }
    let off = u32::from_le_bytes(b[60..64].try_into().unwrap());
    f.seek(SeekFrom::Start(u64::from(off))).map_err(err)?;
    let mut p = [0; 6];
    f.read_exact(&mut p).map_err(err)?;
    if &p[..4] != b"PE\0\0" || p[4..] != [0x64, 0x86] {
        return Err("The engine was not a Windows x64 program.".into());
    }
    Ok(())
}
pub(super) fn install(pkg: File, base: &Path, c: &AtomicBool) -> R<()> {
    install_checked(pkg, base, c, |stage| {
        #[cfg(windows)]
        for n in NAMES {
            cancelled(c)?;
            if crate::platform::engine_install::version(&stage.join(n), true).is_none() {
                return Err("Windows could not run one of the verified engine files. Check security notifications. The old engine was kept.".into());
            }
        }
        #[cfg(not(windows))]
        let _ = stage;
        Ok(())
    })
}
fn install_checked(
    pkg: File,
    base: &Path,
    c: &AtomicBool,
    check: impl FnOnce(&Path) -> R<()>,
) -> R<()> {
    cancelled(c)?;
    let mut z =
        zip::ZipArchive::new(pkg).map_err(|_| "The publisher archive could not be opened.")?;
    if z.len() > 8192 {
        return Err("The publisher archive has too many entries.".into());
    }
    // Validate every member first; the only extracted files have constant names.
    let mut ids = [None; 2];
    let mut root_name: Option<String> = None;
    let mut members = std::collections::HashSet::new();
    for i in 0..z.len() {
        cancelled(c)?;
        let e = z
            .by_index(i)
            .map_err(|_| "Unsupported entry in publisher archive.")?;
        let n = e.name();
        if !safe_entry(n)
            || e.unix_mode().is_some_and(|m| {
                let t = m & 0o170000;
                t != 0 && t != 0o100000 && t != 0o040000
            })
        {
            return Err("Unsafe path or link in engine archive. Nothing was installed.".into());
        }
        if !members.insert(n.trim_end_matches('/').to_ascii_lowercase()) {
            return Err("Duplicate archive member.".into());
        }
        let parts = n.split('/').collect::<Vec<_>>();
        let known_bin = parts.len() == 3
            && parts[0].starts_with("ffmpeg-")
            && parts[0].ends_with("-essentials_build")
            && parts[1] == "bin"
            && matches!(parts[2], "ffmpeg.exe" | "ffprobe.exe" | "ffplay.exe");
        // Official essentials ZIPs include ffplay.exe. It is recognised but never
        // extracted. Reject executable payloads elsewhere, including Windows aliases.
        let executable = !e.is_dir()
            && n.rsplit_once('.').is_some_and(|(_, ext)| {
                matches!(
                    ext.to_ascii_lowercase().as_str(),
                    "exe"
                        | "com"
                        | "dll"
                        | "scr"
                        | "bat"
                        | "cmd"
                        | "ps1"
                        | "msi"
                        | "msp"
                        | "cpl"
                        | "ocx"
                        | "sys"
                        | "lnk"
                )
            });
        if executable && !known_bin {
            return Err("Unexpected executable in engine archive.".into());
        }
        if !known_bin {
            continue;
        }
        if root_name.as_deref().is_some_and(|r| r != parts[0]) {
            return Err("Engine binaries came from different archive roots.".into());
        }
        root_name.get_or_insert_with(|| parts[0].to_owned());
        if e.is_dir() || e.size() == 0 || e.size() > MAX_BINARY {
            return Err("Unexpected engine binary size or type.".into());
        }
        if let Some(j) = NAMES.iter().position(|s| *s == parts[2]) {
            if ids[j].replace(i).is_some() || e.size() == 0 || e.size() > MAX_BINARY {
                return Err("Unexpected size or duplicate engine binary.".into());
            }
        }
    }
    let r = root(base, true)?;
    let _pins = pin_existing_dirs(&r)?;
    let stage = tempfile::Builder::new()
        .prefix("gen-")
        .tempdir_in(&r)
        .map_err(err)?;
    let stage_pins = pin_existing_dirs(stage.path())?;
    for (name, i) in NAMES.into_iter().zip(ids) {
        let ix = i.ok_or("The archive is missing FFmpeg or FFprobe.")?;
        let mut entry = z
            .by_index(ix)
            .map_err(|_| "Could not read the engine binary.")?;
        let dest = stage.path().join(name);
        let mut f = File::create_new(&dest).map_err(err)?;
        let mut sum = 0u64;
        let mut buf = [0; 65536];
        loop {
            cancelled(c)?;
            let n = entry.read(&mut buf).map_err(err)?;
            if n == 0 {
                break;
            }
            sum += n as u64;
            if sum > entry.size() || sum > MAX_BINARY {
                return Err("The uncompressed size was not valid.".into());
            }
            f.write_all(&buf[..n]).map_err(err)?
        }
        if sum != entry.size() {
            return Err("The extracted file is incomplete.".into());
        }
        f.sync_all().map_err(err)?;
        drop(f);
        pe(&dest)?;
    }
    check(stage.path())?;
    drop(stage_pins);
    publish(&r, stage, c)
}
pub(super) fn migrate(from: &Path, to: &Path, c: &AtomicBool) -> R<bool> {
    let Some(src) = active(from) else {
        return Ok(false);
    };
    let _source_pins = pin_existing_dirs(&src)?;
    let dest = root(to, true)?;
    let _destination_pins = pin_existing_dirs(&dest)?;
    if recover(&dest)?.is_some() {
        return Err(
            "There is already a managed engine in that folder. Choose an empty location.".into(),
        );
    }
    let stage = tempfile::Builder::new()
        .prefix("gen-")
        .tempdir_in(&dest)
        .map_err(err)?;
    let stage_pins = pin_existing_dirs(stage.path())?;
    for n in NAMES {
        cancelled(c)?;
        let source = src.join(n);
        let sz = plain(&source)?;
        let d = stage.path().join(n);
        let mut input = crate::platform::engine_install::archive_handle(&source).map_err(err)?;
        let mut output = File::create_new(&d).map_err(err)?;
        let mut copied = 0u64;
        let mut buf = [0; 65536];
        loop {
            cancelled(c)?;
            let n = input.read(&mut buf).map_err(err)?;
            if n == 0 {
                break;
            }
            copied += n as u64;
            if copied > sz || copied > MAX_BINARY {
                return Err("Engine changed while moving; old engine was kept.".into());
            }
            output.write_all(&buf[..n]).map_err(err)?;
        }
        if copied != sz {
            return Err("Incomplete copy; old engine was kept.".into());
        }
        output.sync_all().map_err(err)?;
        drop(output);
        pe(&d)?;
    }
    drop(stage_pins);
    publish(&dest, stage, c)?;
    Ok(true)
}
/// A disabled installation may still contain files locked by Windows; keep the
/// manager able to retry Free Space without ever resolving a partial generation.
pub(super) fn has_managed_files(base: &Path) -> bool {
    root(base, false)
        .ok()
        .and_then(|r| fs::read_dir(&r).ok())
        .is_some_and(|entries| {
            entries.filter_map(Result::ok).any(|e| {
                e.file_name().to_string_lossy().starts_with("gen-")
                    && safe_dir(&e.path(), false).is_ok()
                    && marker(&e.path().join(MARK)).is_ok()
            })
        })
}
pub(super) fn uninstall(base: &Path) -> R<()> {
    let r = root(base, false)?;
    let _pins = pin_existing_dirs(&r)?;
    // Validate before deactivating, including extra files. A cleanup failure can
    // never point "current" at a half-deleted active generation.
    let current = recover(&r)?;
    if let Some(gen) = &current {
        validate_gen(gen)?;
        fs::remove_file(r.join(PTR)).map_err(err)?;
    }
    for item in fs::read_dir(&r).map_err(err)? {
        let e = item.map_err(err)?;
        if e.file_name().to_string_lossy().starts_with("gen-")
            && safe_dir(&e.path(), false).is_ok()
            && marker(&e.path().join(MARK)).is_ok()
        {
            wipe_gen(&e.path()).map_err(|e| {
                format!("Managed engine disabled, but some files remain. Close programs using FFmpeg and retry Free Space: {e}")
            })?;
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {

    use super::*;
    // Synthetic PE headers verify archive mechanics without running test fixture bytes.
    fn install(pkg: &Path, base: &Path, c: &AtomicBool) -> R<()> {
        install_checked(File::open(pkg).map_err(err)?, base, c, |_| Ok(()))
    }

    fn fixture(pkg: &Path, lost: bool, extra: Option<&str>, marker: u8) {
        let f = File::create(pkg).unwrap();
        let mut z = zip::ZipWriter::new(f);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let mut pe = vec![marker; 220];
        pe[..2].copy_from_slice(b"MZ");
        pe[60..64].copy_from_slice(&80u32.to_le_bytes());
        pe[80..86].copy_from_slice(b"PE\0\0\x64\x86");
        for name in if lost { &NAMES[..1] } else { &NAMES[..] } {
            z.start_file(format!("ffmpeg-9.1-essentials_build/bin/{name}"), options)
                .unwrap();
            z.write_all(&pe).unwrap();
        }
        if let Some(n) = extra {
            z.start_file(n, options).unwrap();
            z.write_all(b"bad").unwrap();
        }
        z.finish().unwrap();
    }
    #[test]
    fn corrupt_or_stale_pointer_is_quarantined_only_on_mutation() {
        let d = tempfile::tempdir().unwrap();
        let r = root(d.path(), true).unwrap();
        for v in [b"../../other".as_slice(), b"gen-absent", b"\xff"] {
            fs::write(r.join(PTR), v).unwrap();
            assert!(active(d.path()).is_none());
            assert!(r.join(PTR).exists());
            uninstall(d.path()).unwrap();
            assert!(!r.join(PTR).exists());
        }
    }
    #[test]
    fn matches_publisher_checksum_rejects_mismatch() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("abc");
        fs::write(&file, b"abc").unwrap();
        let hash =
            checksum("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad\n").unwrap();
        let c = AtomicBool::new(false);
        verify(&file, hash, &c).unwrap();
        assert!(verify(&file, [0; 32], &c).unwrap_err().contains("SHA-256"));
        assert!(checksum("oops").is_err());
    }
    #[test]
    fn reject_traversal_even_when_only_unrelated_member_is_unsafe() {
        let d = tempfile::tempdir().unwrap();
        let z = d.path().join("pkg.zip");
        fixture(&z, false, Some("../other.txt"), 3);
        let r = d.path().join("engines");
        let e = install(&z, &r, &AtomicBool::new(false)).unwrap_err();
        assert!(e.contains("Unsafe"));
        assert!(!r.exists());
        assert!(!d.path().join("other.txt").exists());
        for n in [
            "c:/evil",
            "/etc/passwd",
            "ok/../evil",
            r"ok\evil",
            "ok/./b",
            "p:.stream",
        ] {
            assert!(!safe_entry(n));
        }
    }
    #[test]
    fn official_ffplay_is_skipped_but_unexpected_executables_rejected() {
        let d = tempfile::tempdir().unwrap();
        let z = d.path().join("pkg.zip");
        let r = d.path().join("engines");
        let c = AtomicBool::new(false);
        for name in [
            "ffmpeg-9.1-essentials_build/bin/evil.exe",
            "doc/evil.DLL",
            "other/ffprobe.exe",
            "ffmpeg-9.1-essentials_build/bin/FFMPEG.EXE",
        ] {
            fixture(&z, false, Some(name), 3);
            assert!(install(&z, &r, &c).is_err(), "{name}");
            assert!(!r.exists());
        }
        fixture(
            &z,
            false,
            Some("ffmpeg-9.1-essentials_build/bin/ffplay.exe"),
            3,
        );
        install(&z, &r, &c).unwrap();
        assert!(!active(&r).unwrap().join("ffplay.exe").exists());
    }
    #[test]
    fn atomic_upgrade_rollback_move_and_uninstall_preserve_user_outputs() {
        let d = tempfile::tempdir().unwrap();
        let z = d.path().join("pkg.zip");
        fixture(&z, false, None, 3);
        let r = d.path().join("engines");
        let c = AtomicBool::new(false);
        install(&z, &r, &c).unwrap();
        let p = active(&r).unwrap();
        assert!(disk_bytes(&r).unwrap() >= 440);
        assert_eq!(fs::read(p.join(NAMES[0])).unwrap()[200], 3);
        fixture(&z, true, None, 4);
        assert!(install(&z, &r, &c).is_err());
        assert_eq!(active(&r).unwrap(), p);
        assert_eq!(fs::read_dir(r.join("ffmpeg")).unwrap().count(), 3);
        fixture(&z, false, None, 4);
        assert!(install_checked(File::open(&z).unwrap(), &r, &c, |_| Err(
            "execution blocked".into()
        ))
        .is_err());
        assert_eq!(active(&r).unwrap(), p);
        install(&z, &r, &c).unwrap();
        let new = active(&r).unwrap();
        assert_ne!(new, p);
        assert!(!p.exists());
        assert_eq!(fs::read(new.join(NAMES[1])).unwrap()[200], 4);
        let dest = d.path().join("moved");
        assert!(migrate(&r, &dest, &c).unwrap());
        assert!(active(&r).is_some());
        assert!(active(&dest).is_some());
        fs::write(dest.join("user-result.jpg"), b"keep").unwrap();
        let private = dest.join("ffmpeg/gen-personal");
        fs::create_dir(&private).unwrap();
        fs::write(private.join("ffmpeg.exe"), b"not managed").unwrap();
        uninstall(&dest).unwrap();
        assert!(active(&dest).is_none());
        assert_eq!(
            fs::read(private.join("ffmpeg.exe")).unwrap(),
            b"not managed"
        );
        assert_eq!(fs::read(dest.join("user-result.jpg")).unwrap(), b"keep");
        fs::write(new.join("family.jpg"), b"keep this too").unwrap();
        assert!(uninstall(&r).is_err());
        assert!(new.join("family.jpg").is_file());
        assert_eq!(active(&r).unwrap(), new);
    }
    #[test]
    fn does_not_adopt_user_folder_or_install_after_cancel() {
        let d = tempfile::tempdir().unwrap();
        let base = d.path();
        fs::create_dir(base.join("ffmpeg")).unwrap();
        fs::write(base.join("ffmpeg/keep.txt"), b"mine").unwrap();
        let z = base.join("pkg.zip");
        fixture(&z, false, None, 1);
        let c = AtomicBool::new(false);
        assert!(install(&z, base, &c).is_err());
        assert!(uninstall(base).is_err());
        c.store(true, Ordering::Release);
        assert_eq!(
            install(&z, &base.join("unused"), &c).unwrap_err(),
            "Cancelled."
        );
        assert!(!base.join("unused").exists());
        assert_eq!(fs::read(base.join("ffmpeg/keep.txt")).unwrap(), b"mine");
    }
}
