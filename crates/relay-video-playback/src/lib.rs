//! Native virtual playback driver (Direction B).
//!
//! Presents a single output timeline from source file + optional patch files.
//! See `docs/ARCHITECTURE.md` and `docs/CONSOLIDATION.md`.

pub mod engine;
pub mod virtual_demux;

pub use engine::{MediaOpenRequest, PlaybackEngine, PlaybackMetadata};
pub use virtual_demux::VirtualDemuxEngine;
