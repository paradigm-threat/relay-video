use crate::engine::{
    MediaOpenRequest, PlaybackEngine, PlaybackError, PlaybackMetadata,
};
use crate::gate::{PlaybackGate, PlaybackGateState};
use relay_video_core::compile::compile_project;
use relay_video_core::project::Project;
use std::path::{Path, PathBuf};

pub struct VirtualDemuxEngine {
    duration_sec: f64,
    position_sec: f64,
    playing: bool,
    gate: PlaybackGateState,
    source_path: Option<PathBuf>,
}

impl Default for VirtualDemuxEngine {
    fn default() -> Self {
        Self {
            duration_sec: 0.0,
            position_sec: 0.0,
            playing: false,
            gate: PlaybackGateState::Idle,
            source_path: None,
        }
    }
}

impl VirtualDemuxEngine {
    pub fn gate_state(&self) -> &PlaybackGateState {
        &self.gate
    }

    pub fn load_project(&mut self, project: &Project, project_dir: &Path) -> Result<(), PlaybackError> {
        self.source_path = Some(PathBuf::from(&project.source.path));
        let compiled = compile_project(project);
        self.duration_sec = compiled.timeline.output_duration_sec();
        self.position_sec = 0.0;
        self.gate = PlaybackGate::evaluate(project, &project_dir.join("stamps/render.lock"));
        tracing::info!(
            project_dir = %project_dir.display(),
            source = %project.source.path,
            spans = project.spans.len(),
            output_duration_sec = self.duration_sec,
            gate = ?self.gate,
            "virtual demux loaded project"
        );
        Ok(())
    }

    pub fn set_gate(&mut self, gate: PlaybackGateState) {
        self.gate = gate;
    }
}

impl PlaybackEngine for VirtualDemuxEngine {
    fn open(&mut self, source: &MediaOpenRequest) -> Result<PlaybackMetadata, PlaybackError> {
        self.source_path = Some(source.path.clone());
        self.gate = PlaybackGateState::ReadyHardCutsOnly;
        let probe = crate::probe::probe_media(&source.path).map_err(|e| PlaybackError::Media(e.to_string()))?;
        self.duration_sec = probe.duration_sec;
        self.position_sec = 0.0;
        Ok(PlaybackMetadata {
            duration_sec: probe.duration_sec,
            width: probe.width,
            height: probe.height,
        })
    }

    fn open_fanedit(
        &mut self,
        project: &Project,
        project_dir: &PathBuf,
    ) -> Result<PlaybackMetadata, PlaybackError> {
        self.load_project(project, project_dir)?;
        if !PlaybackGate::can_play_full_timeline(&self.gate) {
            return Err(PlaybackError::StalePatches);
        }
        Ok(PlaybackMetadata {
            duration_sec: self.duration_sec,
            width: 0,
            height: 0,
        })
    }

    fn play(&mut self) {
        if PlaybackGate::can_play_full_timeline(&self.gate) {
            self.playing = true;
            tracing::debug!(
                position_sec = self.position_sec,
                duration_sec = self.duration_sec,
                "engine play"
            );
        } else {
            tracing::warn!(gate = ?self.gate, "play blocked by stale gate");
        }
    }

    fn pause(&mut self) {
        self.playing = false;
    }

    fn seek_output(&mut self, t_sec: f64) -> Result<(), PlaybackError> {
        if !PlaybackGate::can_play_full_timeline(&self.gate) {
            tracing::warn!(position_sec = t_sec, "seek blocked by stale gate");
            return Err(PlaybackError::StalePatches);
        }
        self.position_sec = t_sec.clamp(0.0, self.duration_sec);
        tracing::trace!(position_sec = self.position_sec, "engine seek");
        Ok(())
    }

    fn output_position(&self) -> f64 {
        self.position_sec
    }

    fn output_duration(&self) -> f64 {
        self.duration_sec
    }

    fn is_playing(&self) -> bool {
        self.playing
    }
}
