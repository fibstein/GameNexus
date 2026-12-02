//! Session tracking (ANA-01). Phase 0: process identity, start/exit detection by polling.

pub mod tracker;

#[cfg(windows)]
pub mod controlled;
