use serde::{Deserialize, Serialize};

/// Segment kinds aligned with FanEdits `docs/FANEDIT-VIRTUAL-PLAYBACK-PLAN.md`.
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum JoinTransition {
    #[default]
    HardCut,
    SeekJoin,
    VideoFade,
    AudioFade,
    VideoDipBlack,
    AudioReplace,
    AvCrossfade,
}
