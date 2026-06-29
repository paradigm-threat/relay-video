//! Native virtual playback driver and preview gate.

pub mod engine;
pub mod gate;
pub mod probe;
pub mod virtual_demux;

pub use engine::{MediaOpenRequest, PlaybackEngine, PlaybackError, PlaybackMetadata};
pub use gate::{PlaybackGate, PlaybackGateState};
pub use probe::{MediaProbe, ProbeError};
pub use virtual_demux::VirtualDemuxEngine;
