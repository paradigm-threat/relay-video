//! Patch baking, save transaction, optional Kdenlive export.

pub mod export;
pub mod ffmpeg_bake;
pub mod patch;
pub mod queue;
pub mod save;
pub mod staging;

pub use queue::RenderQueue;
pub use save::{SaveOptions, SaveProgress, SaveReport, SaveTransaction};
pub use staging::{commit_staging, discard_staging, has_staging, reset_staging, staging_root};
