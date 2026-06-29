use serde::{Deserialize, Serialize};

/// Output timeline event kind (virtual playback).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SegmentKind {
    Source,
    SeekJoin,
    VideoPatch,
    AudioPatch,
    AvPatch,
}

/// Join transition between consecutive source spans (editor + compiler).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JoinTransition {
    HardCut,
    SeekJoin,
    VideoFade,
    AudioFade,
    VideoDipBlack,
    AudioReplace,
    AvCrossfade,
}

impl JoinTransition {
    pub fn needs_patch(self) -> bool {
        !matches!(self, Self::HardCut | Self::SeekJoin)
    }
}

impl Default for JoinTransition {
    fn default() -> Self {
        Self::HardCut
    }
}
