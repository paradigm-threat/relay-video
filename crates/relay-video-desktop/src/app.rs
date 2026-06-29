use egui::{RichText, Ui};
use relay_video_core::project::{JoinSpec, Project, Span};
use relay_video_core::segment::JoinTransition;
use relay_video_playback::gate::{PlaybackGate, PlaybackGateState};
use relay_video_playback::{PlaybackEngine, VirtualDemuxEngine};
use relay_video_render::save::{SaveError, SaveOptions, SaveTransaction};
use relay_video_render::RenderQueue;
use std::path::PathBuf;
use std::time::Instant;

pub struct RelayVideoApp {
    project: Option<Project>,
    project_dir: Option<PathBuf>,
    engine: VirtualDemuxEngine,
    queue: RenderQueue,
    edit_generation: u64,
    dirty: bool,
    status: String,
    saving: bool,
    selected_span: usize,
    pending_quit: bool,
    auto_render: bool,
    background_rendering: bool,
}

impl RelayVideoApp {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        Self {
            project: None,
            project_dir: None,
            engine: VirtualDemuxEngine::default(),
            queue: RenderQueue::new(),
            edit_generation: 0,
            dirty: false,
            status: "Open or create a project.".into(),
            saving: false,
            selected_span: 0,
            pending_quit: false,
            auto_render: false,
            background_rendering: false,
        }
    }

    fn mark_dirty(&mut self) {
        self.dirty = true;
        self.edit_generation = self.queue.bump_edit();
        tracing::debug!(edit_generation = self.edit_generation, "project marked dirty");
        self.refresh_gate();
    }

    fn refresh_gate(&mut self) {
        if let (Some(p), Some(dir)) = (&self.project, &self.project_dir) {
            let gate = PlaybackGate::evaluate(p, &dir.join("stamps/render.lock"));
            if let Err(e) = self.engine.load_project(p, dir) {
                tracing::warn!(error = %e, "engine load_project failed during gate refresh");
            }
            self.engine.pause();
            tracing::debug!(
                project_dir = %dir.display(),
                spans = p.spans.len(),
                gate = ?gate,
                "playback gate refreshed"
            );
            self.status = match &gate {
                PlaybackGateState::Ready => "Ready — all transitions rendered.".into(),
                PlaybackGateState::ReadyHardCutsOnly => "Ready — hard cuts only.".into(),
                PlaybackGateState::StalePatches { join_ids } => {
                    format!("Render {} transition(s) to preview.", join_ids.len())
                }
                PlaybackGateState::Idle => self.status.clone(),
            };
        }
    }

    fn gate(&self) -> PlaybackGateState {
        match (&self.project, &self.project_dir) {
            (Some(p), Some(dir)) => PlaybackGate::evaluate(p, &dir.join("stamps/render.lock")),
            _ => PlaybackGateState::Idle,
        }
    }

    fn can_play(&self) -> bool {
        PlaybackGate::can_play_full_timeline(&self.gate())
    }

    fn save_blocking(&mut self) {
        let Some(project) = self.project.clone() else { return };
        let Some(dir) = self.project_dir.clone() else {
            self.status = "Choose project folder first.".into();
            return;
        };
        self.saving = true;
        let gen = self.edit_generation;
        tracing::info!(
            project_dir = %dir.display(),
            edit_generation = gen,
            title = %project.title,
            "save and render started"
        );
        let t0 = Instant::now();
        let opts = SaveOptions {
            export_kdenlive: project.export.kdenlive,
            export_melt: project.export.melt,
        };
        let should_abort = {
            let q = self.queue.clone();
            move || q.should_abort(gen)
        };
        let tx = SaveTransaction {
            project_dir: &dir,
            project: &project,
            edit_generation: gen,
            opts,
            should_abort: Box::new(should_abort),
        };
        match tx.execute() {
            Ok(report) => {
                let elapsed_ms = t0.elapsed().as_millis();
                self.dirty = false;
                self.status = format!(
                    "Saved. {} patch(es) rendered.",
                    report.patches_rendered
                );
                tracing::info!(
                    patches_rendered = report.patches_rendered,
                    kdenlive = report.kdenlive_written,
                    elapsed_ms,
                    "save and render completed"
                );
                self.refresh_gate();
            }
            Err(SaveError::Cancelled) => {
                tracing::warn!(
                    elapsed_ms = t0.elapsed().as_millis(),
                    edit_generation = gen,
                    "save cancelled"
                );
                self.status = "Save cancelled.".into();
            }
            Err(e) => {
                tracing::error!(
                    elapsed_ms = t0.elapsed().as_millis(),
                    error = %e,
                    "save failed"
                );
                self.status = format!("Save failed: {e}");
            }
        }
        self.saving = false;
    }

    fn maybe_auto_render(&mut self) {
        if !self.auto_render || self.saving || !self.dirty {
            return;
        }
        if !matches!(self.gate(), PlaybackGateState::StalePatches { .. }) {
            return;
        }
        self.background_rendering = true;
        self.save_blocking();
        self.background_rendering = false;
    }
}

impl eframe::App for RelayVideoApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.pending_quit {
            egui::Window::new("Unsaved changes")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label("Transitions not rendered or project changed. Save and render before closing?");
                    ui.horizontal(|ui| {
                        if ui.button("Save and render").clicked() {
                            self.save_blocking();
                            if !self.dirty {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                            self.pending_quit = false;
                        }
                        if ui.button("Discard").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        if ui.button("Cancel").clicked() {
                            self.pending_quit = false;
                        }
                    });
                });
        }

        egui::TopBottomPanel::top("menu").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Open project…").clicked() {
                    if let Some(f) = rfd::FileDialog::new()
                        .add_filter("project", &["json"])
                        .pick_file()
                    {
                        match std::fs::read_to_string(&f) {
                            Ok(s) => match Project::from_json(&s) {
                                Ok(p) => {
                                    let dir = f.parent().map(PathBuf::from);
                                    tracing::info!(
                                        project_file = %f.display(),
                                        project_dir = ?dir.as_ref().map(|d| d.display().to_string()),
                                        title = %p.title,
                                        spans = p.spans.len(),
                                        source = %p.source.path,
                                        "opened project"
                                    );
                                    self.project_dir = dir;
                                    self.project = Some(p);
                                    self.refresh_gate();
                                    self.dirty = false;
                                }
                                Err(e) => {
                                    tracing::error!(
                                        project_file = %f.display(),
                                        error = %e,
                                        "invalid project.json"
                                    );
                                    self.status = format!("Invalid project: {e}");
                                }
                            },
                            Err(e) => {
                                tracing::error!(
                                    project_file = %f.display(),
                                    error = %e,
                                    "failed to read project file"
                                );
                                self.status = format!("Read failed: {e}");
                            }
                        }
                    }
                }
                if ui.button("New project…").clicked() {
                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        if let Some(src) = rfd::FileDialog::new()
                            .add_filter("video", &["mkv", "mp4"])
                            .pick_file()
                        {
                            let mut p = Project::new("Untitled", src.display().to_string());
                            let probe_t0 = Instant::now();
                            match relay_video_playback::probe::probe_media(&src) {
                                Ok(pr) => {
                                    p.spans[0].source_out = pr.duration_sec;
                                    tracing::info!(
                                        source = %src.display(),
                                        duration_sec = pr.duration_sec,
                                        width = pr.width,
                                        height = pr.height,
                                        video_codec = %pr.video_codec,
                                        audio_codec = ?pr.audio_codec,
                                        probe_ms = probe_t0.elapsed().as_millis(),
                                        "probed source for new project"
                                    );
                                }
                                Err(e) => {
                                    tracing::warn!(
                                        source = %src.display(),
                                        error = %e,
                                        probe_ms = probe_t0.elapsed().as_millis(),
                                        "source probe failed; span end left at 0"
                                    );
                                }
                            }
                            tracing::info!(
                                project_dir = %dir.display(),
                                source = %src.display(),
                                "created new project"
                            );
                            self.project = Some(p);
                            self.project_dir = Some(dir);
                            self.mark_dirty();
                        }
                    }
                }
                let save_enabled = self.project.is_some() && !self.saving;
                if ui
                    .add_enabled(save_enabled, egui::Button::new("Save and render"))
                    .clicked()
                {
                    self.save_blocking();
                }
                ui.checkbox(&mut self.auto_render, "Auto-render (post-MVP)");
                if self.auto_render {
                    self.maybe_auto_render();
                }
            });
            ui.label(RichText::new(&self.status).small());
        });

        egui::SidePanel::left("segments").default_width(320.0).show(ctx, |ui| {
            self.segment_panel(ui);
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            self.transport_panel(ui);
            ui.separator();
            ui.label("Video surface (decode wiring — Phase 1b)");
            ui.label(format!(
                "Position {:.1}s / {:.1}s",
                self.engine.output_position(),
                self.engine.output_duration()
            ));
        });

        if ctx.input(|i| i.viewport().close_requested()) && self.dirty {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.pending_quit = true;
        }
    }
}

impl RelayVideoApp {
    fn segment_panel(&mut self, ui: &mut Ui) {
        ui.heading("Segments");
        let Some(project) = self.project.as_mut() else {
            ui.label("No project loaded.");
            return;
        };
        let len = project.spans.len();
        if self.selected_span >= len {
            self.selected_span = len.saturating_sub(1);
        }
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (i, span) in project.spans.iter().enumerate() {
                let selected = i == self.selected_span;
                if ui.selectable_label(selected, format_span_row(i, span)).clicked() {
                    self.selected_span = i;
                }
            }
        });
        ui.separator();
        if ui.button("Delete selected span").clicked() && len > 1 {
            project.spans.remove(self.selected_span);
            self.mark_dirty();
        }
        ui.separator();
        self.join_inspector(ui);
    }

    fn join_inspector(&mut self, ui: &mut Ui) {
        ui.heading("Join after selected");
        let idx = self.selected_span;
        let span_len = self.project.as_ref().map(|p| p.spans.len()).unwrap_or(0);
        if idx >= span_len {
            return;
        }
        if idx + 1 >= span_len {
            ui.label("(last span — no join)");
            return;
        }

        let (mut kind, mut fade, needs_fade) = {
            let project = self.project.as_ref().unwrap();
            let join = project.spans[idx].join_after.as_ref();
            let kind = join.map(|j| j.kind).unwrap_or(JoinTransition::HardCut);
            let fade = join.and_then(|j| j.fade_sec).unwrap_or(0.35);
            (kind, fade, kind.needs_patch())
        };

        let mut kind_changed = false;
        egui::ComboBox::from_label("Transition")
            .selected_text(format!("{:?}", kind))
            .show_ui(ui, |ui| {
                for t in [
                    JoinTransition::HardCut,
                    JoinTransition::SeekJoin,
                    JoinTransition::VideoFade,
                    JoinTransition::VideoDipBlack,
                    JoinTransition::AudioFade,
                    JoinTransition::AudioReplace,
                    JoinTransition::AvCrossfade,
                ] {
                    if ui.selectable_value(&mut kind, t, format!("{t:?}")).clicked() {
                        kind_changed = true;
                    }
                }
            });

        let mut fade_changed = false;
        if needs_fade || kind.needs_patch() {
            fade_changed = ui
                .add(egui::Slider::new(&mut fade, 0.1..=2.0).text("fade sec"))
                .changed();
        }

        if kind_changed || fade_changed {
            let project = self.project.as_mut().unwrap();
            let join = project.spans[idx].join_after.get_or_insert(JoinSpec {
                kind: JoinTransition::HardCut,
                fade_sec: None,
                audio_asset: None,
            });
            join.kind = kind;
            if kind.needs_patch() {
                join.fade_sec = Some(fade);
            }
            tracing::info!(
                span_index = idx,
                transition = ?kind,
                fade_sec = ?join.fade_sec,
                "join transition changed"
            );
            self.mark_dirty();
        }

        if let PlaybackGateState::StalePatches { join_ids } = self.gate() {
            ui.colored_label(egui::Color32::YELLOW, format!("Stale: {:?}", join_ids));
        }
    }

    fn transport_panel(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let can_play = self.can_play() && !self.saving;
            if ui.add_enabled(can_play, egui::Button::new("▶ Play")).clicked() {
                self.engine.play();
                tracing::info!(
                    position_sec = self.engine.output_position(),
                    duration_sec = self.engine.output_duration(),
                    "playback started"
                );
            }
            if ui.button("⏸ Pause").clicked() {
                self.engine.pause();
                tracing::debug!(position_sec = self.engine.output_position(), "playback paused");
            }
            if !can_play {
                ui.label(RichText::new("Render transitions to preview").color(egui::Color32::YELLOW));
            }
        });
        let mut pos = self.engine.output_position();
        let dur = self.engine.output_duration().max(0.01);
        if ui
            .add_enabled(self.can_play(), egui::Slider::new(&mut pos, 0.0..=dur))
            .changed()
        {
            if let Err(e) = self.engine.seek_output(pos) {
                tracing::warn!(position_sec = pos, error = %e, "seek failed");
            } else {
                tracing::debug!(position_sec = pos, "seek");
            }
        }
    }
}

fn format_span_row(i: usize, span: &Span) -> String {
    let join = span
        .join_after
        .as_ref()
        .map(|j| format!("{:?}", j.kind))
        .unwrap_or_else(|| "—".into());
    format!(
        "#{} {:.1}–{:.1}s → {}",
        i + 1,
        span.source_in,
        span.source_out,
        join
    )
}
