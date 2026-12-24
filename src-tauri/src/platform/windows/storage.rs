//! Reject remote, redirected, and reparse-backed paths before touching them.
use std::{
    fs::{self, File},
    io,
    path::{Component, Path},
};
#[cfg(test)]
pub(crate) fn test_download_entries(dir: &Path) {
    use std::os::windows::fs::{OpenOptionsExt, symlink_file};
    let hidden = dir.join("hidden.txt");
    fs::OpenOptions::new().write(true).create_new(true).attributes(2).open(&hidden).unwrap();
    assert!(crate::shelf::download_metadata(&hidden).is_none());
    let target = dir.join("visible.txt");
    fs::write(&target, "visible").unwrap();
    let link = dir.join("link.txt");
    match symlink_file(&target, &link) {
        Ok(()) => assert!(crate::shelf::download_metadata(&link).is_none()),
        Err(e) if e.raw_os_error() == Some(1314) => {
            // Creating links needs Developer Mode or elevation on some machines.
            assert!(linked_attributes(0x400));
        }
        Err(e) => panic!("{e}"),
    }
}

pub(crate) fn hidden_download(m: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_SYSTEM, FILE_ATTRIBUTE_TEMPORARY};
    m.file_attributes() & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM | FILE_ATTRIBUTE_TEMPORARY) != 0
}

pub(crate) fn linked(m: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    // A provider may mark a cloud file OFFLINE/RECALL before or without
    // REPARSE_POINT. Do not trigger background network activity just to
    // inspect a drop, choose an output, or detect an engine.
    linked_attributes(m.file_attributes()) || m.is_symlink()
}
fn linked_attributes(attributes: u32) -> bool {
    attributes & (0x400 | 0x1000 | 0x40000 | 0x400000) != 0
}
pub(crate) fn local_drive(path: &Path) -> Result<(), String> {
    use std::path::Prefix;
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
    let letter = match path.components().next() {
        Some(Component::Prefix(p)) => match p.kind() {
            Prefix::Disk(v) | Prefix::VerbatimDisk(v) => v,
            _ => return Err("Choose a local drive, not a network or device path.".into()),
        },
        _ => return Err("Choose an absolute path on a local drive.".into()),
    };
    let root = [u16::from(letter), 58, 92, 0];
    // GetDriveTypeW expects a null-terminated drive root, including its trailing slash.
    if !matches!(unsafe { GetDriveTypeW(root.as_ptr()) }, 2 | 3 | 5 | 6) {
        return Err("Unavailable or mapped network drives are not conversion locations.".into());
    }
    Ok(())
}

/// On Windows, deny DELETE sharing while the encoder has paths into this directory.
/// Hold each directory in the chain, not just the last component.
pub(crate) fn pin_dir(path: &Path) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    fs::OpenOptions::new()
        .read(true)
        .share_mode(3)
        .custom_flags(0x0200_0000 | 0x0020_0000)
        .open(path)
}

/// Resolve each local link explicitly. Canonicalizing an entire unchecked PATH
/// entry would first walk a junction, potentially contacting a remote share.
pub(crate) fn local_engine_path(path: &Path) -> Option<std::path::PathBuf> {
    use std::os::windows::fs::MetadataExt;
    use std::path::PathBuf;
    let mut todo = path.to_owned();
    for _ in 0..=8 {
        if !todo.is_absolute() || local_drive(&todo).is_err() {
            return None;
        }
        let mut done = PathBuf::new();
        let mut parts = todo.components();
        let mut needs_restart = None;
        while let Some(c) = parts.next() {
            if matches!(c, Component::ParentDir) {
                return None;
            }
            done.push(c);
            let Component::Normal(n) = c else { continue };
            if n.to_string_lossy().contains(':') {
                return None;
            }
            let m = fs::symlink_metadata(&done).ok()?;
            // Offline / recall-on-open / recall-on-data-access placeholders
            // are never opened merely to detect an optional engine.
            if m.file_attributes() & (0x1000 | 0x40000 | 0x400000) != 0 {
                return None;
            }
            if linked(&m) {
                let mut dest = fs::read_link(&done).ok()?;
                if !dest.is_absolute() {
                    dest = done.parent()?.join(dest);
                }
                if !parts.as_path().as_os_str().is_empty() {
                    dest.push(parts.as_path());
                }
                needs_restart = Some(dest);
                break;
            }
        }
        if let Some(next) = needs_restart {
            todo = next;
        } else {
            return Some(done);
        }
    }
    None
}

/// Conventional spelling of a verbatim drive/UNC path, but only when losing
/// verbatim parsing cannot change the file it names. Never transform devices.
///
/// This is not a locality or authorization check. A conventional UNC spelling
/// is still remote, and is still rejected by local_drive before filesystem use.
pub(crate) fn conventional_path(path: &Path) -> std::borrow::Cow<'_, Path> {
    use std::{
        borrow::Cow,
        ffi::OsStr,
        path::{PathBuf, Prefix},
    };
    fn normal(part: &OsStr) -> bool {
        let Some(part) = part.to_str() else {
            return false;
        };
        if part.is_empty()
            || part.ends_with(['.', ' '])
            || part
                .chars()
                .any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
        {
            return false;
        }
        let stem = part
            .split('.')
            .next()
            .unwrap_or_default()
            .trim_end()
            .to_ascii_uppercase();
        !matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CLOCK$" | "CONIN$" | "CONOUT$"
        ) && !["COM", "LPT"].iter().any(|prefix| {
            stem.strip_prefix(prefix).is_some_and(|s| {
                matches!(
                    s,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
        })
    }

    let mut parts = path.components();
    let Some(Component::Prefix(prefix)) = parts.next() else {
        return Cow::Borrowed(path);
    };
    let (mut result, unc) = match prefix.kind() {
        Prefix::VerbatimDisk(letter) => {
            (PathBuf::from(format!("{}:\\", char::from(letter))), false)
        }
        Prefix::VerbatimUNC(host, share) if normal(host) && normal(share) => (
            PathBuf::from(format!(
                r"\\{}\{}",
                host.to_string_lossy(),
                share.to_string_lossy()
            )),
            true,
        ),
        _ => return Cow::Borrowed(path),
    };
    if parts.next() != Some(Component::RootDir) {
        return Cow::Borrowed(path);
    }
    for part in parts {
        match part {
            Component::Normal(name) if normal(name) => result.push(name),
            _ => return Cow::Borrowed(path),
        }
    }
    // Path::components may remove separators or terminal dots. Refuse anything
    // except an exactly equivalent spelling (modulo a terminal root separator).
    let Some(input) = path.to_str().and_then(|p| p.strip_prefix(r"\\?\")) else {
        return Cow::Borrowed(path);
    };
    let expected = if unc {
        let Some(rest) = input
            .get(..4)
            .filter(|s| s.eq_ignore_ascii_case("UNC\\"))
            .and_then(|_| input.get(4..))
        else {
            return Cow::Borrowed(path);
        };
        format!(r"\\{rest}")
    } else {
        input.to_owned()
    };
    let equivalent = if unc {
        result.as_os_str() == OsStr::new(&expected)
            || expected
                .strip_suffix('\\')
                .is_some_and(|short| result.as_os_str() == OsStr::new(short))
    } else {
        // Drive letters may be returned in a different ASCII case by the
        // standard library's parser. All other characters must match exactly.
        result
            .to_str()
            .zip(expected.get(1..))
            .is_some_and(|(letter_path, rest)| {
                letter_path.as_bytes()[0].eq_ignore_ascii_case(&expected.as_bytes()[0])
                    && letter_path.get(1..) == Some(rest)
            })
    };
    if equivalent {
        Cow::Owned(PathBuf::from(expected))
    } else {
        Cow::Borrowed(path)
    }
}

/// Shell/child paths retain their long-path prefix when a receiver might need it.
pub(crate) fn conventional_external_path(path: &Path) -> std::borrow::Cow<'_, Path> {
    use std::{borrow::Cow, os::windows::ffi::OsStrExt};
    let regular = conventional_path(path);
    if regular.as_os_str().encode_wide().take(248).count() >= 248 {
        Cow::Borrowed(path)
    } else {
        regular
    }
}

#[cfg(test)]
mod path_spelling_tests {
    use super::*;
    #[test]
    fn verbatim_drive_and_unc_display_keep_normal_components() {
        for (original, expected) in [
            (
                r"\\?\D:\Videos and Photos\clip.mp4",
                r"D:\Videos and Photos\clip.mp4",
            ),
            (r"\\?\C:\", r"C:\"),
            (r"\\?\d:\file.txt", r"d:\file.txt"),
            (
                r"\\?\UNC\machine\share\sample.pdf",
                r"\\machine\share\sample.pdf",
            ),
        ] {
            assert_eq!(conventional_path(Path::new(original)).as_os_str(), expected);
        }
        for unsafe_to_strip in [
            r"\\?\Volume{12345678-1234-1234-1234-123456789012}\thing",
            r"\\.\C:\x",
            r"\\?\D:\trailing.\item",
            r"\\?\D:\NUL.png",
            r"\\?\D:\abc:alternate",
            r"\\?\D:\parent\..\file",
            r"\\?\D:\mixed/a",
        ] {
            assert_eq!(
                conventional_path(Path::new(unsafe_to_strip)).as_os_str(),
                unsafe_to_strip
            );
        }
    }
    #[test]
    fn external_open_keeps_verbatim_for_a_long_path() {
        let ordinary = format!(r"C:\{}\{}\file.png", "a".repeat(130), "b".repeat(130));
        let native = format!(r"\\?\{ordinary}");
        assert_eq!(
            conventional_path(Path::new(&native)).as_os_str(),
            ordinary.as_str()
        );
        assert_eq!(
            conventional_external_path(Path::new(&native)).as_os_str(),
            native.as_str()
        );
    }
}
