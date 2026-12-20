//! Isolate a conversion command so a timeout also stops its helper processes.
#[cfg(windows)]
pub(crate) use super::windows::engine_child::{configure, Tree};
#[cfg(not(windows))]
pub(crate) struct Tree(u32);
#[cfg(not(windows))]
impl Tree {
    pub(crate) fn attach(child: &std::process::Child) -> std::io::Result<Self> {
        if child.id() == 0 {
            return Err(std::io::Error::other("Child has no process ID."));
        }
        Ok(Self(child.id()))
    }
    pub(crate) fn stop(&self) {
        #[cfg(unix)]
        {
            unsafe extern "C" {
                fn kill(pid: i32, sig: i32) -> i32;
            }
            // configure() put this child alone into a new group with its PID.
            if let Ok(pid) = i32::try_from(self.0) {
                unsafe {
                    kill(-pid, 9);
                }
            }
        }
    }
}
#[cfg(not(windows))]
pub(crate) fn configure(cmd: &mut std::process::Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
}
