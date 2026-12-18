//! The transparent 520×190 surface is never clipped or resized. Windows changes only
//! pointer hit testing. Future Settings: configurable hover-expand delay (ms) and a
//! collapsed click-through mode; neither setting is implemented here.
pub mod behavior;
pub mod controller;
pub mod positioning;
