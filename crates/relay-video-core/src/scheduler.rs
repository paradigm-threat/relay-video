use crate::segment::SegmentKind;
use crate::timeline::{EditTimeline, TimelineEvent};
use std::path::{PathBuf};

/// Resolved playback target at a point on the output timeline.
#[derive(Debug, Clone, PartialEq)]
pub struct ActiveSegment {
    pub event_id: String,
    pub kind: SegmentKind,
    pub media_path: PathBuf,
    /// Time within `media_path` (seconds from file start).
    pub media_time_sec: f64,
    /// Exclusive end time within `media_path` for stream decode.
    pub media_end_sec: f64,
    pub output_start_sec: f64,
    pub output_end_sec: f64,
}

/// Maps output timeline position → file path + media timestamp.
#[derive(Debug, Clone)]
pub struct SegmentScheduler {
    timeline: EditTimeline,
    source_path: PathBuf,
    project_dir: PathBuf,
}

impl SegmentScheduler {
    pub fn new(
        timeline: EditTimeline,
        source_path: impl Into<PathBuf>,
        project_dir: impl Into<PathBuf>,
    ) -> Self {
        Self {
            timeline,
            source_path: source_path.into(),
            project_dir: project_dir.into(),
        }
    }

    pub fn timeline(&self) -> &EditTimeline {
        &self.timeline
    }

    pub fn output_duration_sec(&self) -> f64 {
        self.timeline.output_duration_sec()
    }

    /// Resolve output playhead position to the active segment.
    pub fn resolve(&self, output_t_sec: f64) -> Option<ActiveSegment> {
        let t = output_t_sec.max(0.0);
        let event = self.timeline.event_at(t)?;
        Some(self.segment_from_event(event, t))
    }

    fn segment_from_event(&self, event: &TimelineEvent, output_t_sec: f64) -> ActiveSegment {
        let offset = (output_t_sec - event.out_start_sec).max(0.0);
        match event.kind {
            SegmentKind::Source | SegmentKind::SeekJoin => {
                let source_in = event.source_in_sec.unwrap_or(0.0);
                let source_out = event.source_out_sec.unwrap_or(source_in);
                ActiveSegment {
                    event_id: event.id.clone(),
                    kind: event.kind,
                    media_path: self.source_path.clone(),
                    media_time_sec: source_in + offset,
                    media_end_sec: source_out,
                    output_start_sec: event.out_start_sec,
                    output_end_sec: event.out_end_sec,
                }
            }
            SegmentKind::VideoPatch | SegmentKind::AudioPatch | SegmentKind::AvPatch => {
                let patch = event
                    .patch_path
                    .as_ref()
                    .map(|p| self.project_dir.join(p))
                    .unwrap_or_else(|| self.source_path.clone());
                let patch_len = (event.out_end_sec - event.out_start_sec).max(0.0);
                ActiveSegment {
                    event_id: event.id.clone(),
                    kind: event.kind,
                    media_path: patch,
                    media_time_sec: offset,
                    media_end_sec: patch_len,
                    output_start_sec: event.out_start_sec,
                    output_end_sec: event.out_end_sec,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compile::compile_project;
    use crate::project::{JoinSpec, Project, Span};
    use crate::segment::JoinTransition;

    #[test]
    fn resolve_hard_cut_second_span() {
        let mut p = Project::new("t", "/source.mkv");
        p.spans = vec![
            Span {
                id: "a".into(),
                source_in: 0.0,
                source_out: 10.0,
                join_after: Some(JoinSpec {
                    kind: JoinTransition::HardCut,
                    fade_sec: None,
                    audio_asset: None,
                }),
            },
            Span {
                id: "b".into(),
                source_in: 20.0,
                source_out: 30.0,
                join_after: None,
            },
        ];
        let compiled = compile_project(&p);
        let sched = SegmentScheduler::new(
            compiled.timeline,
            "/source.mkv",
            "/project",
        );
        let seg = sched.resolve(15.0).unwrap();
        assert_eq!(seg.media_path, PathBuf::from("/source.mkv"));
        assert!((seg.media_time_sec - 25.0).abs() < 0.001);
    }
}
