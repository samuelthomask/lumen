//! Přehrávání videa přes libmpv a věci kolem něj, které umí jen Windows (okno pod rozhraním, HDR).

#[cfg(windows)]
mod hdr;
mod mpv;
#[cfg(windows)]
mod window;

#[cfg(windows)]
pub use hdr::HdrSwitch;
pub use mpv::{Event, Media, Player, PlayerError, Track, TrackKind, is_hdr};
#[cfg(windows)]
pub use window::{VideoWindow, keep_display_on};
