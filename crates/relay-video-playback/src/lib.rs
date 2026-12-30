//! Native virtual playback driver and preview gate.

pub mod debug_log;
pub mod decode;
pub mod engine;
pub mod gate;
pub mod perf;
pub mod probe;
pub mod stream_decode;
pub mod virtual_demux;

pub use decode::{decode_video_frame_at, DecodeError, DecodedFrame};
pub use debug_log::agent_log;
pub use engine::{MediaOpenRequest, PlaybackEngine, PlaybackError, PlaybackMetadata};
pub use gate::{PlaybackGate, PlaybackGateState};
pub use perf::PlaybackPerf;
pub use probe::{MediaProbe, ProbeError};
pub use virtual_demux::VirtualDemuxEngine;
pub use stream_decode::{preview_dimensions, FrameStream};
