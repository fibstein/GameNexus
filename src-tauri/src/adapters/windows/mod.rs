//! Read-only Windows adapters. Nothing in this module mutates system state.

pub mod displays;
pub mod hardware;
pub mod process;
pub mod registry;

pub(crate) fn wide_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}
