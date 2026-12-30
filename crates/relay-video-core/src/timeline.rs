use crate::segment::SegmentKind;
use serde::{Deserialize, Serialize};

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
    pub join_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditTimeline {
    pub schema: String,
    pub events: Vec<TimelineEvent>,
}

impl EditTimeline {
    pub const SCHEMA: &'static str = "relay-video.timeline.v1";

    pub fn output_duration_sec(&self) -> f64 {
        self.events
            .iter()
            .map(|e| e.out_end_sec)
            .fold(0.0_f64, f64::max)
    }

    /// Event active at output timeline position `t_sec`.
    pub fn event_at(&self, t_sec: f64) -> Option<&TimelineEvent> {
        self.events.iter().find(|e| t_sec >= e.out_start_sec && t_sec < e.out_end_sec)
    }
}
