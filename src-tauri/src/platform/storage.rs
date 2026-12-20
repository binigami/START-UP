//! Capability boundary for directory identity and local filesystem validation.
#[cfg(windows)]
pub(crate) use super::windows::storage::{linked, local_drive, pin_dir};
#[cfg(not(windows))]
pub(crate) fn linked(m: &std::fs::Metadata) -> bool {
    m.is_symlink()
}
