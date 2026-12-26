//! A waiting conversion is a single native drop, never a filename from Settings.
use super::{PathBuf, Shell};
use serde::Serialize;
use std::{fs, time::SystemTime};

struct Source {
    path: PathBuf,
    bytes: u64,
    modified: Option<SystemTime>,
}
impl Source {
    fn capture(path: PathBuf) -> Result<Self, String> {
        super::pickers::local_path(&path)?;
        let md =
            fs::symlink_metadata(&path).map_err(|_| "The dropped file is no longer available.")?;
        if !md.is_file() || crate::platform::storage::linked(&md) || md.len() == 0 {
            return Err("Drop a non-empty local file.".into());
        }
        Ok(Self {
            bytes: md.len(),
            modified: md.modified().ok(),
            path,
        })
    }
    fn current(self) -> Result<PathBuf, String> {
        let now = Self::capture(self.path)?;
        if now.bytes != self.bytes || now.modified != self.modified {
            return Err(
                "The dropped file changed. Drop it again to convert the new version.".into(),
            );
        }
        Ok(now.path)
    }
}
pub(super) struct Job {
    pub token: u64,
    pub shell: Shell,
    pub target: String,
    pub engine: &'static str,
    sources: Vec<Source>,
}
#[derive(Clone, Serialize)]
pub struct PendingView {
    pub id: String,
    source_name: String,
    count: usize,
    pub target: String,
    pub engine: &'static str,
    auto_popup: bool,
}
impl Job {
    pub fn capture(
        token: u64,
        shell: Shell,
        paths: Vec<PathBuf>,
        target: String,
        engine: &'static str,
    ) -> Result<Self, String> {
        if paths.is_empty() || paths.len() > super::BATCH {
            return Err("Invalid file count.".into());
        }
        let sources = paths
            .into_iter()
            .map(Source::capture)
            .collect::<Result<_, _>>()?;
        Ok(Self {
            token,
            shell,
            target,
            engine,
            sources,
        })
    }
    pub fn view(&self, auto_popup: bool) -> PendingView {
        PendingView {
            id: self.token.to_string(),
            source_name: if crate::safe_mode::active() {
                "Hidden file".into()
            } else {
                self.sources[0]
                    .path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            },
            count: self.sources.len(),
            target: self.target.clone(),
            engine: self.engine,
            auto_popup,
        }
    }
    pub fn paths(self) -> Result<Vec<PathBuf>, String> {
        self.sources.into_iter().map(Source::current).collect()
    }
}
#[derive(Default)]
pub(super) struct Waiting(Option<Job>);
impl Waiting {
    pub(super) fn owner(&self, id: &str) -> Option<Shell> {
        let token = id.parse::<u64>().ok()?;
        self.0
            .as_ref()
            .filter(|j| j.token == token)
            .map(|j| j.shell)
    }
    pub(super) fn cancel_owned(&mut self, k: Shell, id: &str) -> bool {
        self.owner(id) == Some(k) && self.take(id).is_ok()
    }
    pub fn set(&mut self, job: Job) -> Result<(), String> {
        if self.0.is_some() {
            return Err(
                "Another drop is waiting in Settings. Convert it or choose Not Now first.".into(),
            );
        }
        self.0 = Some(job);
        Ok(())
    }
    pub fn view(&self, auto_popup: bool) -> Option<PendingView> {
        self.0.as_ref().map(|x| x.view(auto_popup))
    }
    // A canceled or failed install is not a conversion. Keep the native ticket
    // until both the engine and the user's current consent are present.
    pub fn claim(
        &mut self,
        id: &str,
        ready: bool,
        automatic: bool,
        consent: bool,
    ) -> Result<Option<Job>, String> {
        if !ready {
            return Err("Install or locate the required engine first.".into());
        }
        if automatic && !consent {
            return Ok(None);
        }
        self.take(id).map(Some)
    }
    pub fn take(&mut self, id: &str) -> Result<Job, String> {
        if self
            .0
            .as_ref()
            .is_some_and(|j| Some(j.token) == id.parse().ok())
        {
            self.0
                .take()
                .ok_or_else(|| "This drop has already finished.".into())
        } else {
            Err("This drop is no longer waiting.".into())
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn put(p: &std::path::Path, id: u64) -> Job {
        Job::capture(id, Shell::Dock, vec![p.into()], "mp3".into(), "ffmpeg").unwrap()
    }
    #[test]
    fn escape_only_cancels_owned_ticket() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a.mp4");
        std::fs::write(&p, b"sample").unwrap();
        let mut w = Waiting::default();
        w.set(put(&p, 1)).unwrap();
        assert!(!w.cancel_owned(Shell::Bar, "1"));
        assert!(!w.cancel_owned(Shell::Dock, "2"));
        assert!(w.cancel_owned(Shell::Dock, "1"));
        assert!(w.view(false).is_none());
    }
    #[test]
    fn one_ticket_one_resume_and_not_now_clears() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a.mp4");
        std::fs::write(&p, b"sample").unwrap();
        let mut w = Waiting::default();
        w.set(put(&p, 1)).unwrap();
        assert!(w.set(put(&p, 2)).is_err());
        assert!(w.take("2").is_err());
        let v = w.view(true).unwrap();
        assert_eq!(v.id, "1");
        assert_eq!(v.source_name, "a.mp4");
        assert_eq!(v.engine, "ffmpeg");
        assert_eq!(
            w.take("1").unwrap().paths().unwrap().as_slice(),
            std::slice::from_ref(&p)
        );
        assert!(w.take("1").is_err());
        w.set(put(&p, 3)).unwrap();
        drop(w.take("3").unwrap());
        assert!(w.view(false).is_none());
    }
    #[test]
    fn deleted_or_changed_source_is_never_converted_after_install() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a.mp4");
        std::fs::write(&p, b"first").unwrap();
        let j = put(&p, 1);
        std::fs::remove_file(&p).unwrap();
        assert!(j.paths().is_err());
        std::fs::write(&p, b"another").unwrap();
        let j = put(&p, 2);
        std::fs::write(&p, b"changed size").unwrap();
        assert!(j.paths().is_err());
    }
    #[test]
    fn cancel_install_retry_and_auto_consent_do_not_duplicate_a_drop() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("صوت.mp4");
        fs::write(&p, b"pending").unwrap();
        let mut q = Waiting::default();
        q.set(put(&p, 9)).unwrap();
        assert!(q.claim("9", false, true, true).is_err()); // canceled first install
        assert!(q.claim("9", true, true, false).unwrap().is_none()); // auto off while the retry ran
        assert_eq!(q.view(false).unwrap().id, "9");
        let job = q.claim("9", true, false, false).unwrap().unwrap();
        assert_eq!(job.paths().unwrap(), [p]);
        assert!(q.claim("9", true, true, true).is_err()); // duplicate completed/ready notifications
    }
}
