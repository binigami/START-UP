//! Notch behavior: window geometry, top-center positioning, and expand/collapse state.
//!
//! The notch is a single transparent, frameless, always-on-top window pinned to the
//! top-center of the active monitor. Two visual states:
//!
//! * `idle`     — the collapsed 150x30 pill with a live clock.
//! * `expanded` — the 420x140 panel with a large clock, date, and brand hint.
//!
//! `behavior` is the single source of truth for the geometry. The frontend resizes the
//! OS window to match the current state through the built-in core:window commands, so
//! the click-through region always matches the visible notch.

pub mod behavior;
pub mod controller;
pub mod positioning;
