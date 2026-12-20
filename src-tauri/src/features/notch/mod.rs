//! Transparent notch geometry, native hover policy, and UI synchronization.
pub mod behavior;
pub mod controller;
#[cfg(any(windows, test))]
pub mod hover;
pub mod positioning;
