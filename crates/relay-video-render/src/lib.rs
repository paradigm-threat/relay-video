//! Patch baking, save transaction, optional Kdenlive export.

pub mod export;
pub mod ffmpeg_bake;
pub mod patch;
pub mod queue;
pub mod save;

pub use queue::RenderQueue;
pub use save::{SaveOptions, SaveReport, SaveTransaction};
