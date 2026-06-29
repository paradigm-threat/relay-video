//! Fan-edit project model, compiler, and render stamps.

pub mod compile;
pub mod ffmpeg_cli;
pub mod hardware;
pub mod project;
pub mod segment;
pub mod stamps;
pub mod subs;
pub mod timeline;
pub mod verify;

pub use verify::{verify_project_dir, VerifyError};
pub use ffmpeg_cli::{
    ffmpeg_on_path, ffprobe_media, ffprobe_on_path, generate_noise_source, patch_is_media_file,
    FfprobeResult, FfmpegCliError,
};
pub use hardware::HardwareReport;
pub use compile::{
    compile_patch_recipes, compile_project, compile_timeline, is_playback_ready, needs_patch,
    stale_join_ids, CompiledProject, PatchRecipe, COMPILER_VERSION,
};
pub use project::{ExportOptions, JoinSpec, Project, SourceRef, Span, SubtitlesRef};
pub use segment::JoinTransition;
pub use stamps::{PatchStamp, RenderStamps};
pub use subs::{remap_subtitles, SubtitleCue};
pub use timeline::{EditTimeline, TimelineEvent};
