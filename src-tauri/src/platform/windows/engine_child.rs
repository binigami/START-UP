//! Own the conversion process and its descendant helpers, not other user processes.
use std::{ffi::c_void, io, os::windows::io::AsRawHandle, process::Child};
type Handle = *mut c_void;
#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateJobObjectW(attributes: *const c_void, name: *const u16) -> Handle;
    fn AssignProcessToJobObject(job: Handle, process: Handle) -> i32;
    fn TerminateJobObject(job: Handle, exit: u32) -> i32;
    fn CloseHandle(handle: Handle) -> i32;
}
pub(crate) struct Tree(Handle);
impl Tree {
    pub(crate) fn attach(child: &Child) -> io::Result<Self> {
        // No inherited handle or globally named job. Manage descendants of
        // this conversion only (e.g. soffice.bin), never other user processes.
        let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if job.is_null() {
            return Err(io::Error::last_os_error());
        }
        let tree = Self(job);
        if unsafe { AssignProcessToJobObject(job, child.as_raw_handle()) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(tree)
    }
    pub(crate) fn stop(&self) {
        unsafe {
            TerminateJobObject(self.0, 1);
        }
    }
}
impl Drop for Tree {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
pub(crate) fn configure(cmd: &mut std::process::Command) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
}
