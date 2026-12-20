//! Reserve names before an encoder runs; publish only complete files, without replacement.
#[cfg(windows)]
use std::fs::File;
use std::{
    borrow::Cow,
    collections::HashSet,
    fs,
    io::ErrorKind,
    path::{Component, Path, PathBuf},
    sync::{Mutex, OnceLock},
};
use tempfile::{Builder, TempDir, TempPath};

pub(crate) fn sanitize(name: &str) -> String {
    let mut s = String::new();
    let mut units = 0;
    for c in name.trim().chars() {
        if units + c.len_utf16() > 125 {
            break;
        }
        if c.is_control() || "<>:\"/\\|?*".contains(c) {
            s.push('_');
        } else {
            s.push(c);
        }
        units += c.len_utf16();
    }
    let s = s.trim_end_matches(['.', ' ']);
    let first = s
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    let device = matches!(
        first.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CLOCK$" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|prefix| {
        first.strip_prefix(prefix).is_some_and(|v| {
            matches!(
                v,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    });
    if s.is_empty() {
        "file".into()
    } else if device {
        format!("_{s}")
    } else {
        s.into()
    }
}

/// Display/IPC spelling only. Keep verified directory handles and all scope
/// comparisons on the canonical native path.
pub(crate) fn presentation_path(path: &Path) -> Cow<'_, Path> {
    #[cfg(windows)]
    {
        crate::platform::windows::storage::conventional_path(path)
    }
    #[cfg(not(windows))]
    Cow::Borrowed(path)
}

/// Use at the boundary of a native UI or local child program, not to grant
/// access to a path. Keep extended paths which cannot safely be shortened.
pub(crate) fn external_path(path: &Path) -> Cow<'_, Path> {
    #[cfg(windows)]
    {
        crate::platform::windows::storage::conventional_external_path(path)
    }
    #[cfg(not(windows))]
    Cow::Borrowed(path)
}

pub(super) use crate::platform::storage::linked as is_link;
#[cfg(windows)]
pub(super) use crate::platform::storage::local_drive;
#[cfg(windows)]
use crate::platform::storage::pin_dir;
struct Scope {
    root: PathBuf,
    #[cfg(windows)]
    _pins: Vec<File>,
    #[cfg(unix)]
    identity: (u64, u64),
}
impl Scope {
    fn new(path: &Path) -> Result<Self, String> {
        if !path.is_absolute() || path.components().any(|c| matches!(c, Component::ParentDir)) {
            return Err("Choose an absolute output folder without parent traversals.".into());
        }
        #[cfg(windows)]
        local_drive(path)?;
        let mut dir = PathBuf::new();
        #[cfg(windows)]
        let mut pins = Vec::new();
        for c in path.components() {
            dir.push(c);
            if !matches!(c, Component::Normal(_)) {
                continue;
            }
            match fs::symlink_metadata(&dir) {
                Ok(_) => (),
                Err(e) if e.kind() == ErrorKind::NotFound => match fs::create_dir(&dir) {
                    Ok(()) => (),
                    Err(e) if e.kind() == ErrorKind::AlreadyExists => (),
                    Err(e) => return Err(e.to_string()),
                },
                Err(e) => return Err(e.to_string()),
            }
            #[cfg(windows)]
            {
                let f = pin_dir(&dir).map_err(|e| e.to_string())?;
                if is_link(&f.metadata().map_err(|e| e.to_string())?) {
                    return Err("Output folder contains a link or junction.".into());
                }
                pins.push(f);
            }
            let m = fs::symlink_metadata(&dir).map_err(|e| e.to_string())?;
            if !m.is_dir() || is_link(&m) {
                return Err("Output folder contains a link, junction, or non-directory.".into());
            }
        }
        let root = fs::canonicalize(path).map_err(|e| e.to_string())?;
        Ok(Self {
            #[cfg(unix)]
            identity: {
                use std::os::unix::fs::MetadataExt;
                let m = fs::metadata(&root).map_err(|e| e.to_string())?;
                (m.dev(), m.ino())
            },
            root,
            #[cfg(windows)]
            _pins: pins,
        })
    }
    fn verify(&self) -> Result<(), String> {
        let p = fs::canonicalize(&self.root).map_err(|e| e.to_string())?;
        if p != self.root {
            return Err("Output folder changed during conversion.".into());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let m = fs::metadata(&p).map_err(|e| e.to_string())?;
            if (m.dev(), m.ino()) != self.identity {
                return Err("Output folder was replaced.".into());
            }
        }
        Ok(())
    }
}

fn names() -> &'static Mutex<HashSet<PathBuf>> {
    static NAMES: OnceLock<Mutex<HashSet<PathBuf>>> = OnceLock::new();
    NAMES.get_or_init(|| Mutex::new(HashSet::new()))
}
struct Name(PathBuf);
impl Drop for Name {
    fn drop(&mut self) {
        names()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.0);
    }
}
fn choose(
    root: &Path,
    stem: &str,
    ext: &str,
    duplicates: bool,
) -> Result<Result<Name, PathBuf>, String> {
    let mut claimed = names().lock().unwrap_or_else(|e| e.into_inner());
    for i in 0..10000 {
        let filename = if i == 0 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem}-{i}.{ext}")
        };
        let p = root.join(filename);
        let exists = match fs::symlink_metadata(&p) {
            Ok(m) if is_link(&m) || !m.is_file() => {
                return Err("Output name points to a link, junction, or non-file.".into())
            }
            Ok(_) => true,
            Err(e) if e.kind() == ErrorKind::NotFound => false,
            Err(e) => return Err(e.to_string()),
        };
        if !exists && claimed.insert(p.clone()) {
            return Ok(Ok(Name(p)));
        }
        if !duplicates {
            return if exists {
                Ok(Err(p))
            } else {
                Err("A conversion with this output name is already running.".into())
            };
        }
    }
    Err("Too many outputs with this name. Choose a different output folder.".into())
}
pub(crate) enum Resolution {
    Skipped(PathBuf),
    Reserved(Reservation),
}
pub(crate) struct Reservation {
    scope: Scope,
    name: Name,
    stem: String,
    ext: String,
    duplicates: bool,
}
pub(crate) enum Commit {
    Saved(PathBuf, u64),
    Skipped(PathBuf),
}
pub(crate) fn resolve_output_path(
    dir: &Path,
    stem: &str,
    ext: &str,
    save_duplicates: bool,
) -> Result<Resolution, String> {
    if ext.is_empty()
        || ext.len() > 8
        || !ext
            .bytes()
            .all(|v| v.is_ascii_lowercase() || v.is_ascii_digit())
    {
        return Err("Invalid output format.".into());
    }
    let scope = Scope::new(dir)?;
    let stem = sanitize(stem);
    match choose(&scope.root, &stem, ext, save_duplicates)? {
        Ok(name) => Ok(Resolution::Reserved(Reservation {
            scope,
            name,
            stem,
            ext: ext.to_owned(),
            duplicates: save_duplicates,
        })),
        Err(p) => Ok(Resolution::Skipped(external_path(&p).into_owned())),
    }
}
impl Reservation {
    pub(crate) fn write(
        self,
        encode: impl FnOnce(&Path) -> Result<(), String>,
    ) -> Result<Commit, String> {
        self.write_checked(encode, || Ok(()))
    }

    pub(crate) fn write_checked(
        self,
        encode: impl FnOnce(&Path) -> Result<(), String>,
        before_publish: impl Fn() -> Result<(), String>,
    ) -> Result<Commit, String> {
        let mut reservation = self;
        reservation.scope.verify()?;
        let stage: TempDir = Builder::new()
            .prefix(".startup-convert-")
            .tempdir_in(&reservation.scope.root)
            .map_err(|e| e.to_string())?;
        let temp: TempPath = Builder::new()
            .prefix("output-")
            .suffix(&format!(".{}", reservation.ext))
            .tempfile_in(stage.path())
            .map_err(|e| e.to_string())?
            .into_temp_path();
        // LibreOffice and FFmpeg need a nonexistent filename; the staging directory is unique and private.
        fs::remove_file(&temp).map_err(|e| e.to_string())?;
        #[cfg(windows)]
        let _stage_pin = pin_dir(stage.path()).map_err(|e| e.to_string())?;
        encode(&temp)?;
        reservation.scope.verify()?;
        let m = fs::symlink_metadata(&temp).map_err(|e| e.to_string())?;
        if !m.is_file() || is_link(&m) || m.len() == 0 {
            return Err("Encoder returned an empty or invalid output.".into());
        }
        let expected_parent = fs::canonicalize(stage.path()).map_err(|e| e.to_string())?;
        if expected_parent.parent() != Some(reservation.scope.root.as_path())
            || fs::canonicalize(&temp).map_err(|e| e.to_string())?.parent()
                != Some(expected_parent.as_path())
        {
            return Err("Output escaped the chosen folder.".into());
        }
        fs::OpenOptions::new()
            .write(true)
            .open(&temp)
            .and_then(|f| f.sync_all())
            .map_err(|e| e.to_string())?;
        let mut tmp = temp;
        loop {
            reservation.scope.verify()?;
            before_publish()?;
            match tmp.persist_noclobber(&reservation.name.0) {
                Ok(()) => {
                    return Ok(Commit::Saved(
                        external_path(&reservation.name.0).into_owned(),
                        m.len(),
                    ));
                }
                Err(e) if e.error.kind() == ErrorKind::AlreadyExists => {
                    tmp = e.path;
                    match choose(
                        &reservation.scope.root,
                        &reservation.stem,
                        &reservation.ext,
                        reservation.duplicates,
                    )? {
                        Ok(n) => reservation.name = n,
                        Err(p) => return Ok(Commit::Skipped(external_path(&p).into_owned())),
                    }
                }
                Err(e) => return Err(format!("Could not safely publish output: {}", e.error)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_names_and_no_paths() {
        assert_eq!(sanitize("CON ."), "_CON");
        assert_eq!(sanitize("NuL.txt"), "_NuL.txt");
        assert_eq!(sanitize("LPT²"), "_LPT²");
        assert_eq!(sanitize("a<b:c|d. "), "a_b_c_d");
        assert_eq!(sanitize(".."), "file");
        assert!(!sanitize("a/b\\c").contains(['/', '\\']));
    }
    fn put(dir: &Path, ext: &str, dup: bool) -> Commit {
        match resolve_output_path(dir, "hi", ext, dup).unwrap() {
            Resolution::Reserved(r) => r
                .write(|p| fs::write(p, b"ok").map_err(|e| e.to_string()))
                .unwrap(),
            Resolution::Skipped(p) => Commit::Skipped(p),
        }
    }
    #[test]
    fn duplicate_names_depend_on_target_and_failure_cleans_temp() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("new");
        assert!(matches!(put(&p, "docx", false), Commit::Saved(_, 2)));
        assert!(matches!(put(&p, "pptx", false), Commit::Saved(_, 2)));
        fs::write(p.join("hi.docx"), b"original").unwrap();
        assert!(matches!(put(&p, "docx", false), Commit::Skipped(_)));
        assert_eq!(fs::read(p.join("hi.docx")).unwrap(), b"original");
        for expected in ["hi-1.docx", "hi-2.docx"] {
            assert!(
                matches!(put(&p,"docx",true),Commit::Saved(path,_) if path.ends_with(expected))
            );
        }
        let Resolution::Reserved(r) = resolve_output_path(&p, "failed", "txt", false).unwrap()
        else {
            panic!()
        };
        assert!(r
            .write(|f| {
                fs::write(f, b"partial").unwrap();
                Err("simulated timeout".into())
            })
            .is_err());
        assert_eq!(fs::read_dir(&p).unwrap().count(), 4);
    }
    #[test]
    fn cancel_before_atomic_publication_discards_synced_staging() {
        let folder = tempfile::tempdir().unwrap();
        let Resolution::Reserved(reservation) =
            resolve_output_path(folder.path(), "file-compressed", "png", false).unwrap()
        else {
            panic!();
        };
        let error = reservation
            .write_checked(
                |temp| fs::write(temp, b"completed encoder output").map_err(|e| e.to_string()),
                || Err("Cancelled before publishing.".into()),
            )
            .err()
            .expect("publication should be refused");
        assert_eq!(error, "Cancelled before publishing.");
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
    }

    #[test]
    fn late_creation_does_not_overwrite() {
        let d = tempfile::tempdir().unwrap();
        for dup in [false, true] {
            let stem = if dup { "race2" } else { "race1" };
            let Resolution::Reserved(r) = resolve_output_path(d.path(), stem, "txt", dup).unwrap()
            else {
                panic!()
            };
            let existing = d.path().join(format!("{stem}.txt"));
            let out = r
                .write(|p| {
                    fs::write(&existing, b"theirs").unwrap();
                    fs::write(p, b"ours").map_err(|e| e.to_string())
                })
                .unwrap();
            assert_eq!(fs::read(&existing).unwrap(), b"theirs");
            assert!(if dup {
                matches!(out,Commit::Saved(ref p,_) if p.ends_with("race2-1.txt"))
            } else {
                matches!(out, Commit::Skipped(_))
            });
        }
    }
    #[test]
    #[cfg(unix)]
    fn symlinks_are_rejected() {
        use std::os::unix::fs::symlink;
        let d = tempfile::tempdir().unwrap();
        let far = tempfile::tempdir().unwrap();
        symlink(far.path(), d.path().join("outside")).unwrap();
        assert!(resolve_output_path(&d.path().join("outside/newdir"), "hi", "txt", true).is_err());
        assert!(!far.path().join("newdir").exists());
        symlink(far.path().join("gone"), d.path().join("hi.txt")).unwrap();
        assert!(resolve_output_path(d.path(), "hi", "txt", true).is_err());
    }
}
