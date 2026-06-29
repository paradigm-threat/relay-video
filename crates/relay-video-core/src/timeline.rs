use crate::segment::{JoinTransition, SegmentKind};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceSpan {
    pub id: String,
    pub source_in_sec: f64,
    pub source_out_sec: f64,
    pub out_start_sec: f64,
    pub out_end_sec: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimelineEvent {
    pub id: String,
    pub kind: SegmentKind,
    pub out_start_sec: f64,
    pub out_end_sec: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_in_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_out_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub patch_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub join_after: Option<JoinTransition>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditTimeline {
    pub schema: String,
    pub events: Vec<TimelineEvent>,
}

impl EditTimeline {
    pub fn new_v1() -> Self {
        Self {
            schema: "relay-video.timeline.v1".into(),
            events: Vec::new(),
        }
    }
}
