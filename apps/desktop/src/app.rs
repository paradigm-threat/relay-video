use crate::cli::{resolve_project_dir, LaunchOptions};
use crate::diagnostics::{self, DECODE_BACKEND};
use crate::project_log::ProjectLog;
use crate::recent::RecentProjects;
use crate::statusbar::{show_footer, StatusKind, StatusLine};
use crate::theme::{self, TEXT_ZOOM_DEFAULT, TEXT_ZOOM_MAX, TEXT_ZOOM_MIN, TEXT_ZOOM_STEP};
use egui::{RichText, Ui};
use relay_video_core::format_time_sec;
use relay_video_core::project::{JoinSpec, Project, Span};
use relay_video_core::segment::JoinTransition;
use relay_video_core::import::import_fanedit_dir;
use relay_video_core::compile::span_output_starts;
use relay_video_playback::gate::{PlaybackGate, PlaybackGateState};
use relay_video_playback::{agent_log, PlaybackEngine, VirtualDemuxEngine};
use relay_video_render::save::{SaveError, SaveOptions, SaveProgress, SaveReport, SaveTransaction};
use relay_video_render::{discard_staging, RenderQueue};
use crate::patch_status::JoinPatchStatus;
use crate::video_surface::VideoSurface;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};

pub struct RelayVideoApp {
    project: Option<Project>,
    project_dir: Option<PathBuf>,
    engine: VirtualDemuxEngine,
    queue: RenderQueue,
    edit_generation: u64,
    dirty: bool,
    status: StatusLine,
    saving: bool,
    rendering_join: Option<String>,
    async_save_rx: Option<mpsc::Receiver<AsyncSaveMsg>>,
    project_log: Option<ProjectLog>,
    show_settings: bool,
    selected_span: usize,
    pending_quit: bool,
    auto_render: bool,
    background_rendering: bool,
    text_zoom: f32,
    saved_baseline: Option<Project>,
    recent: RecentProjects,
    pending_open: Option<PathBuf>,
    playback_log_accum: f64,
    decode_warned: bool,
    video_surface: VideoSurface,
    cached_gate: PlaybackGateState,
    cached_joins: Vec<JoinPatchStatus>,
    playback_only: bool,
    span_output_starts: Vec<f64>,
    // #region agent log
    debug_ui_ticks: u64,
    debug_poll_hits: u64,
    debug_last_ui_log: f64,
    // #endregion
}

enum AsyncSaveMsg {
    Progress(SaveProgress),
    Done(Result<SaveReport, SaveError>),
}

impl RelayVideoApp {
    pub fn new(cc: &eframe::CreationContext<'_>, launch: LaunchOptions) -> Self {
        let text_zoom = theme::load_text_zoom();
        theme::apply(&cc.egui_ctx, text_zoom);
        Self {
            project: None,
            project_dir: None,
            engine: VirtualDemuxEngine::default(),
            queue: RenderQueue::new(),
            edit_generation: 0,
            dirty: false,
            status: StatusLine::default(),
            saving: false,
            rendering_join: None,
            async_save_rx: None,
            project_log: None,
            show_settings: false,
            selected_span: 0,
            pending_quit: false,
            auto_render: false,
            background_rendering: false,
            text_zoom,
            saved_baseline: None,
            recent: RecentProjects::load(),
            pending_open: launch.open.map(resolve_project_dir),
            playback_log_accum: 0.0,
            decode_warned: false,
            video_surface: VideoSurface::new(cc),
            cached_gate: PlaybackGateState::Idle,
            cached_joins: Vec::new(),
            playback_only: launch.playback_only,
            span_output_starts: Vec::new(),
            debug_ui_ticks: 0,
            debug_poll_hits: 0,
            debug_last_ui_log: 0.0,
        }
    }

    fn open_project_dir(&mut self, dir: &Path) -> Result<(), String> {
        let project_path = dir.join("project.json");
        let project = if project_path.is_file() {
            let raw = std::fs::read_to_string(&project_path)
                .map_err(|e| format!("read project.json: {e}"))?;
            Project::from_json(&raw).map_err(|e| format!("parse project.json: {e}"))?
        } else {
            let (p, report) = import_fanedit_dir(dir, true)
                .map_err(|e| format!("import kdenlive: {e}"))?;
            tracing::info!(
                kdenlive = %report.kdenlive_path.display(),
                spans = report.spans,
                "imported fan edit to project.json"
            );
            p
        };
        tracing::info!(
            project_dir = %dir.display(),
            title = %project.title,
            spans = project.spans.len(),
            source = %project.source.path,
            "opened project"
        );
        self.project_dir = Some(dir.to_path_buf());
        self.project = Some(project.clone());
        self.saved_baseline = Some(project);
        self.dirty = false;
        self.selected_span = 0;
        self.recent.push(dir);
        self.recent.save();
        self.decode_warned = false;
        self.playback_log_accum = 0.0;
        diagnostics::log_open_diagnostics(
            self.project.as_ref().unwrap(),
            dir,
        );
        self.attach_project_log();
        self.refresh_gate();
        self.reload_engine();
        self.set_status(format!("Opened: {}", dir.display()), StatusKind::Info);
        Ok(())
    }

    fn set_status(&mut self, message: impl Into<String>, kind: StatusKind) {
        let msg = message.into();
        match kind {
            StatusKind::Error => {
                tracing::error!(status = %msg, "ui status");
                if let Some(ref log) = self.project_log {
                    log.write("ERROR", &msg);
                }
            }
            StatusKind::Warning => {
                tracing::warn!(status = %msg, "ui status");
                if let Some(ref log) = self.project_log {
                    log.write("WARN", &msg);
                }
            }
            StatusKind::Ready | StatusKind::Playing | StatusKind::Info => {
                tracing::info!(status = %msg, ?kind, "ui status");
                if let Some(ref log) = self.project_log {
                    log.write("INFO", &msg);
                }
            }
        }
        self.status = StatusLine { message: msg, kind };
    }

    fn attach_project_log(&mut self) {
        self.project_log = None;
        let (Some(project), Some(dir)) = (&self.project, &self.project_dir) else {
            return;
        };
        if !project.settings.log_file_enabled {
            tracing::info!("project log disabled in settings");
            return;
        }
        let rel = project.settings.log_path();
        match ProjectLog::open(dir, rel) {
            Ok(log) => {
                tracing::info!(path = %log.path().display(), "project log opened");
                log.write("INFO", "session start");
                self.project_log = Some(log);
            }
            Err(e) => {
                tracing::error!(error = %e, dir = %dir.display(), "project log open failed");
            }
        }
    }

    fn update_window_title(&self, ctx: &egui::Context) {
        let title = match (&self.project, &self.project_dir) {
            (Some(p), Some(dir)) => format!("{} — {}", p.title, dir.display()),
            _ => "relay-video".into(),
        };
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.into()));
    }

    fn revert_edits(&mut self) {
        let Some(dir) = self.project_dir.clone() else {
            self.set_status("No project to revert.", StatusKind::Warning);
            return;
        };
        if let Err(e) = discard_staging(&dir) {
            tracing::warn!(error = %e, "discard staging failed");
        }
        let project_path = dir.join("project.json");
        match std::fs::read_to_string(&project_path)
            .ok()
            .and_then(|s| Project::from_json(&s).ok())
            .or_else(|| self.saved_baseline.clone())
        {
            Some(p) => {
                self.project = Some(p.clone());
                self.saved_baseline = Some(p);
                self.dirty = false;
                self.refresh_gate();
                self.reload_engine();
                self.set_status("Reverted to last saved project.", StatusKind::Info);
                tracing::info!(project_dir = %dir.display(), "reverted edits");
            }
            None => {
                self.set_status("Revert failed: no saved project.json.", StatusKind::Error);
            }
        }
    }

    fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.show_settings {
            return;
        }
        let mut open = self.show_settings;
        egui::Window::new("Settings")
            .open(&mut open)
            .resizable(false)
            .show(ctx, |ui| {
                let Some(project) = self.project.as_mut() else {
                    ui.label("Open a project to edit settings.");
                    return;
                };
                ui.heading("Project");
                let mut dirty_settings = false;
                dirty_settings |= ui
                    .checkbox(&mut project.settings.log_file_enabled, "Write project log file")
                    .changed();
                ui.label(RichText::new("Stored in project.json").weak());
                if project.settings.log_file_enabled {
                    let mut path = project
                        .settings
                        .log_file_path
                        .clone()
                        .unwrap_or_else(|| "relay-video.log".into());
                    if ui.text_edit_singleline(&mut path).changed() {
                        project.settings.log_file_path = Some(path);
                        dirty_settings = true;
                    }
                }
                if dirty_settings {
                    self.dirty = true;
                }
                if ui.button("Apply log settings").clicked() {
                    self.attach_project_log();
                    self.set_status("Settings updated (save project to persist).", StatusKind::Info);
                }
            });
        self.show_settings = open;
    }

    fn file_menu(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        ui.menu_button(RichText::new("File").strong(), |ui| {
            if ui.button("Open project…").clicked() {
                ui.close_menu();
                if let Some(f) = rfd::FileDialog::new()
                    .add_filter("project", &["json"])
                    .pick_file()
                {
                    if let Some(dir) = f.parent() {
                        if let Err(e) = self.open_project_dir(dir) {
                            self.set_status(e, StatusKind::Error);
                        }
                    }
                }
            }
            if ui.button("Open project folder…").clicked() {
                ui.close_menu();
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    if let Err(e) = self.open_project_dir(&dir) {
                        self.set_status(e, StatusKind::Error);
                    }
                }
            }
            ui.menu_button("Recent projects", |ui| {
                let recent: Vec<PathBuf> = self.recent.iter().cloned().collect();
                if recent.is_empty() {
                    ui.label("No recent projects.");
                }
                for path in recent {
                    let label = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| path.display().to_string());
                    if ui.button(label).on_hover_text(path.display().to_string()).clicked() {
                        ui.close_menu();
                        if let Err(e) = self.open_project_dir(&path) {
                            self.set_status(e, StatusKind::Error);
                        }
                    }
                }
            });
            ui.separator();
            if ui
                .add_enabled(self.dirty, egui::Button::new("Revert"))
                .on_hover_text("Discard unsaved edits and staging renders")
                .clicked()
            {
                ui.close_menu();
                self.revert_edits();
            }
            let save_enabled = self.project.is_some() && !self.saving;
            if ui
                .add_enabled(save_enabled, egui::Button::new("Save and render"))
                .clicked()
            {
                ui.close_menu();
                self.save_blocking();
            }
            ui.separator();
            if ui.button("New project…").clicked() {
                ui.close_menu();
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    if let Some(src) = rfd::FileDialog::new()
                        .add_filter("video", &["mkv", "mp4"])
                        .pick_file()
                    {
                        let mut p = Project::new("Untitled", src.display().to_string());
                        if let Ok(pr) = relay_video_playback::probe::probe_media(&src) {
                            p.spans[0].source_out = pr.duration_sec;
                        }
                        self.project = Some(p.clone());
                        self.saved_baseline = Some(p);
                        self.project_dir = Some(dir);
                        self.mark_dirty();
                    }
                }
            }
            if ui.button("Settings…").clicked() {
                ui.close_menu();
                self.show_settings = true;
            }
            if ui.button("Quit").clicked() {
                ui.close_menu();
                if self.dirty {
                    self.pending_quit = true;
                } else {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        });
    }

    fn set_text_zoom(&mut self, ctx: &egui::Context, zoom: f32) {
        self.text_zoom = zoom.clamp(TEXT_ZOOM_MIN, TEXT_ZOOM_MAX);
        theme::apply(ctx, self.text_zoom);
        theme::save_text_zoom(self.text_zoom);
        tracing::info!(text_zoom = self.text_zoom, "text zoom changed");
    }

    fn zoom_controls(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        ui.separator();
        ui.label(RichText::new("Text size").strong());
        ui.horizontal(|ui| {
            let minus = ui
                .add_enabled(
                    self.text_zoom > TEXT_ZOOM_MIN + 0.001,
                    egui::Button::new("A−").min_size(egui::vec2(36.0, 0.0)),
                )
                .on_hover_text("Decrease text size (Ctrl+-)");
            if minus.clicked() {
                self.set_text_zoom(ctx, self.text_zoom - TEXT_ZOOM_STEP);
            }
            ui.label(
                RichText::new(format!("{:.0}%", self.text_zoom * 100.0))
                    .monospace()
                    .strong(),
            );
            let plus = ui
                .add_enabled(
                    self.text_zoom < TEXT_ZOOM_MAX - 0.001,
                    egui::Button::new("A+").min_size(egui::vec2(36.0, 0.0)),
                )
                .on_hover_text("Increase text size (Ctrl+=)");
            if plus.clicked() {
                self.set_text_zoom(ctx, self.text_zoom + TEXT_ZOOM_STEP);
            }
            if ui
                .button("Reset")
                .on_hover_text("Reset text size to 100% (Ctrl+0)")
                .clicked()
            {
                self.set_text_zoom(ctx, TEXT_ZOOM_DEFAULT);
            }
        });
    }

    fn handle_zoom_shortcuts(&mut self, ctx: &egui::Context) {
        let mods = ctx.input(|i| i.modifiers);
        if !mods.ctrl && !mods.command {
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Equals) || i.key_pressed(egui::Key::Plus)) {
            self.set_text_zoom(ctx, self.text_zoom + TEXT_ZOOM_STEP);
        } else if ctx.input(|i| i.key_pressed(egui::Key::Minus)) {
            self.set_text_zoom(ctx, self.text_zoom - TEXT_ZOOM_STEP);
        } else if ctx.input(|i| i.key_pressed(egui::Key::Num0)) {
            self.set_text_zoom(ctx, TEXT_ZOOM_DEFAULT);
        }
    }

    fn warn_label(&self, ui: &mut Ui, text: impl Into<String>) {
        let color = ui.visuals().warn_fg_color;
        ui.label(RichText::new(text).color(color).strong());
    }

    fn mark_dirty(&mut self) {
        self.dirty = true;
        self.edit_generation = self.queue.bump_edit();
        tracing::debug!(edit_generation = self.edit_generation, "project marked dirty");
        self.refresh_gate();
    }

    fn refresh_gate(&mut self) {
        if let (Some(p), Some(dir)) = (&self.project, &self.project_dir) {
            self.span_output_starts = span_output_starts(p);
            let gate = PlaybackGate::evaluate(p, &dir.join("stamps/render.lock"));
            self.cached_gate = gate.clone();
            self.cached_joins =
                crate::patch_status::join_patch_statuses(p, dir, self.rendering_join.as_deref());
            self.engine.set_gate(gate.clone());
            tracing::debug!(
                project_dir = %dir.display(),
                spans = p.spans.len(),
                gate = ?gate,
                "playback gate refreshed"
            );
            if !self.saving {
                match &gate {
                    PlaybackGateState::Ready => {
                        self.set_status("Ready — all transitions rendered.", StatusKind::Ready);
                    }
                    PlaybackGateState::ReadyHardCutsOnly => {
                        self.set_status("Ready — hard cuts only.", StatusKind::Ready);
                    }
                    PlaybackGateState::StalePatches { join_ids } => {
                        self.set_status(
                            format!("Render {} transition(s) to preview.", join_ids.len()),
                            StatusKind::Warning,
                        );
                    }
                    PlaybackGateState::Idle => {}
                }
            }
        }
    }

    fn reload_engine(&mut self) {
        if let (Some(p), Some(dir)) = (&self.project, &self.project_dir) {
            if let Err(e) = self.engine.load_project(p, dir) {
                tracing::warn!(error = %e, "engine load_project failed");
            }
        }
    }

    fn gate(&self) -> PlaybackGateState {
        if self.project.is_some() {
            return self.cached_gate.clone();
        }
        PlaybackGateState::Idle
    }

    fn can_play(&self) -> bool {
        PlaybackGate::can_play_full_timeline(&self.gate())
    }

    fn start_save(&mut self) {
        if self.saving || self.async_save_rx.is_some() {
            return;
        }
        let Some(project) = self.project.clone() else { return };
        let Some(dir) = self.project_dir.clone() else {
            self.set_status("Choose project folder first.", StatusKind::Warning);
            return;
        };
        self.saving = true;
        self.rendering_join = None;
        let gen = self.edit_generation;
        self.set_status("Saving and rendering patches…", StatusKind::Info);
        tracing::info!(
            project_dir = %dir.display(),
            edit_generation = gen,
            title = %project.title,
            "save and render started"
        );
        let (tx, rx) = mpsc::channel();
        self.async_save_rx = Some(rx);
        let queue = self.queue.clone();
        std::thread::spawn(move || {
            let opts = SaveOptions {
                export_kdenlive: project.export.kdenlive,
                export_melt: project.export.melt,
            };
            let progress_tx = tx.clone();
            let on_progress = Arc::new(move |p: SaveProgress| {
                let _ = progress_tx.send(AsyncSaveMsg::Progress(p));
            });
            let result = SaveTransaction {
                project_dir: &dir,
                project: &project,
                edit_generation: gen,
                opts,
                should_abort: Box::new(move || queue.should_abort(gen)),
                on_progress: Some(on_progress),
            }
            .execute();
            let _ = tx.send(AsyncSaveMsg::Done(result));
        });
    }

    fn poll_async_save(&mut self) {
        let mut finished = false;
        let mut messages = Vec::new();
        if let Some(rx) = &self.async_save_rx {
            while let Ok(msg) = rx.try_recv() {
                messages.push(msg);
            }
        }
        for msg in messages {
            match msg {
                AsyncSaveMsg::Progress(SaveProgress::PatchStart { join_id }) => {
                    self.rendering_join = Some(join_id.clone());
                    self.set_status(format!("Rendering {join_id}…"), StatusKind::Info);
                }
                AsyncSaveMsg::Progress(SaveProgress::PatchDone { join_id }) => {
                    if self.rendering_join.as_deref() == Some(join_id.as_str()) {
                        self.rendering_join = None;
                    }
                }
                AsyncSaveMsg::Done(result) => {
                    finished = true;
                    self.rendering_join = None;
                    match result {
                        Ok(report) => {
                            self.dirty = false;
                            self.set_status(
                                format!("Saved. {} patch(es) rendered.", report.patches_rendered),
                                StatusKind::Ready,
                            );
                            if let Some(ref p) = self.project {
                                self.saved_baseline = Some(p.clone());
                            }
                            self.refresh_gate();
                        }
                        Err(SaveError::Cancelled) => {
                            self.set_status("Save cancelled.", StatusKind::Warning);
                        }
                        Err(e) => {
                            self.set_status(format!("Save failed: {e}"), StatusKind::Error);
                        }
                    }
                }
            }
        }
        if finished {
            self.async_save_rx = None;
            self.saving = false;
        }
    }

    fn save_blocking(&mut self) {
        self.start_save();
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
        self.handle_zoom_shortcuts(ctx);
        self.poll_async_save();
        self.update_window_title(ctx);

        if self.engine.is_playing() {
            ctx.request_repaint();
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(1.0 / 60.0));
            self.playback_log_accum += ctx.input(|i| i.stable_dt) as f64;
            if self.playback_log_accum >= 5.0 {
                self.playback_log_accum = 0.0;
                tracing::info!(
                    position_sec = self.engine.output_position(),
                    duration_sec = self.engine.output_duration(),
                    perf = %self.engine.perf().summary(),
                    "playback perf"
                );
                if let (Some(p), Some(dir)) = (&self.project, &self.project_dir) {
                    diagnostics::log_play_diagnostics(
                        p,
                        dir,
                        self.engine.output_position(),
                    );
                }
            }
            if self.engine.is_playing() {
                self.status = StatusLine {
                    message: format!(
                        "Playing {} / {}",
                        format_time_sec(self.engine.output_position()),
                        format_time_sec(self.engine.output_duration())
                    ),
                    kind: StatusKind::Playing,
                };
            }
        }

        if let Some(path) = self.pending_open.take() {
            if let Err(e) = self.open_project_dir(&path) {
                self.set_status(e, StatusKind::Error);
            }
        }

        self.settings_window(ctx);

        if self.pending_quit {
            egui::Window::new("Unsaved changes")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new(
                            "Transitions not rendered or project changed. Save and render before closing?",
                        )
                        .strong(),
                    );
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
            ui.horizontal_wrapped(|ui| {
                if !self.playback_only {
                    self.file_menu(ui, ctx);
                    ui.separator();
                    let save_enabled = self.project.is_some() && !self.saving;
                    if ui
                        .add_enabled(save_enabled, egui::Button::new("Save and render"))
                        .clicked()
                    {
                        self.save_blocking();
                    }
                    if ui
                        .add_enabled(self.dirty, egui::Button::new("Revert"))
                        .clicked()
                    {
                        self.revert_edits();
                    }
                    ui.checkbox(&mut self.auto_render, "Auto-render (post-MVP)");
                    if self.auto_render {
                        self.maybe_auto_render();
                    }
                    self.zoom_controls(ui, ctx);
                } else {
                    ui.label(RichText::new("playback-only").small().weak());
                }
            });
        });

        if !self.playback_only {
            egui::SidePanel::left("segments")
                .default_width(theme::panel_width(self.text_zoom))
                .show(ctx, |ui| {
                    self.segment_panel(ui);
                });
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            if !self.playback_only {
                self.patch_status_row(ui);
            }
            self.transport_panel(ui);
            ui.separator();
            if !self.playback_only {
                ui.label(RichText::new("Video surface").heading());
                ui.label(
                    RichText::new(format!("Decode: {DECODE_BACKEND}"))
                        .color(theme::ready_green())
                        .weak(),
                );
            }
            if self.project.is_some() {
                let fv_before = self.engine.frame_version();
                self.engine.poll_stream();
                let fv_after = self.engine.frame_version();
                if self.engine.needs_poll() {
                    ctx.request_repaint();
                    if self.engine.is_playing() {
                        ctx.request_repaint_after(std::time::Duration::from_secs_f64(1.0 / 60.0));
                    }
                } else if fv_after > fv_before {
                    ctx.request_repaint();
                }
                // #region agent log
                if self.engine.is_playing() {
                    self.debug_ui_ticks += 1;
                    if fv_after > fv_before {
                        self.debug_poll_hits += 1;
                    }
                    let dt = ctx.input(|i| i.stable_dt) as f64;
                    self.debug_last_ui_log += dt;
                    if self.debug_last_ui_log >= 2.0 {
                        let hz = self.debug_ui_ticks as f64 / self.debug_last_ui_log;
                        let hit_hz = self.debug_poll_hits as f64 / self.debug_last_ui_log;
                        agent_log(
                            "ui",
                            "E",
                            "app.rs:update",
                            "ui playback loop",
                            &format!(
                                r#"{{"ui_hz":{hz:.1},"poll_hit_hz":{hit_hz:.1},"stable_dt_ms":{:.1},"position_sec":{:.1},"frame_version":{}}}"#,
                                dt * 1000.0,
                                self.engine.output_position(),
                                fv_after
                            ),
                        );
                        self.debug_ui_ticks = 0;
                        self.debug_poll_hits = 0;
                        self.debug_last_ui_log = 0.0;
                    }
                }
                // #endregion
            }
            self.video_surface.show(
                ui,
                ctx,
                self.engine.latest_frame(),
                self.engine.frame_version(),
            );
        });

        egui::TopBottomPanel::bottom("statusbar").show(ctx, |ui| {
            if self.playback_only && self.engine.is_playing() {
                ui.label(
                    RichText::new(format!(
                        "▶ {} / {}",
                        format_time_sec(self.engine.output_position()),
                        format_time_sec(self.engine.output_duration())
                    ))
                    .strong(),
                );
            } else {
                let log_hint = self
                    .project_log
                    .as_ref()
                    .map(|l| l.path().display().to_string());
                let perf = {
                    let p = self.engine.perf();
                    if p.decodes > 0 || p.cache_hits > 0 {
                        Some(p.summary())
                    } else {
                        None
                    }
                };
                show_footer(
                    ui,
                    &self.status,
                    self.project.as_ref(),
                    self.project_dir.as_deref(),
                    &self.gate(),
                    self.rendering_join.as_deref(),
                    self.engine.is_playing(),
                    self.engine.output_position(),
                    self.engine.output_duration(),
                    log_hint.as_deref(),
                    perf.as_deref(),
                    if self.engine.is_playing() {
                        Some(self.cached_joins.as_slice())
                    } else {
                        None
                    },
                );
            }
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
        let Some(project) = self.project.as_ref() else {
            ui.label(RichText::new("No project loaded.").strong());
            return;
        };
        let len = project.spans.len();
        if self.selected_span >= len {
            self.selected_span = len.saturating_sub(1);
        }
        let rows: Vec<(usize, String)> = project
            .spans
            .iter()
            .enumerate()
            .map(|(i, span)| (i, format_span_row(i, span)))
            .collect();
        let mut clicked_span = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (i, label) in &rows {
                let selected = *i == self.selected_span;
                if ui.selectable_label(selected, label).clicked() {
                    clicked_span = Some(*i);
                }
            }
        });
        if let Some(i) = clicked_span {
            self.go_to_span(i);
        }
        ui.separator();
        if ui.button("Delete selected span").clicked() && len > 1 {
            if let Some(project) = self.project.as_mut() {
                project.spans.remove(self.selected_span);
            }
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
            ui.label(RichText::new("(last span — no join)").weak());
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
            self.warn_label(ui, format!("Stale: {:?}", join_ids));
        }
    }

    fn patch_status_row(&self, ui: &mut Ui) {
        if self.engine.is_playing() {
            if self.cached_joins.is_empty() {
                return;
            }
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Transitions:").strong());
                for j in &self.cached_joins {
                    let color = crate::patch_status::color_for(j.state);
                    let label = crate::patch_status::label_for(j.state);
                    egui::Frame::NONE
                        .fill(color.gamma_multiply(0.25))
                        .stroke(egui::Stroke::new(1.0, color))
                        .inner_margin(egui::vec2(6.0, 3.0))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!("{}: {}", short_join(&j.join_id), label))
                                    .color(color)
                                    .strong(),
                            );
                        });
                }
            });
            ui.separator();
            return;
        }
        let (Some(project), Some(dir)) = (&self.project, &self.project_dir) else {
            return;
        };
        let joins = crate::patch_status::join_patch_statuses(
            project,
            dir,
            self.rendering_join.as_deref(),
        );
        if joins.is_empty() {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Transitions:").strong());
            for j in joins {
                let color = crate::patch_status::color_for(j.state);
                let label = crate::patch_status::label_for(j.state);
                egui::Frame::NONE
                    .fill(color.gamma_multiply(0.25))
                    .stroke(egui::Stroke::new(1.0, color))
                    .inner_margin(egui::vec2(6.0, 3.0))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!("{}: {}", short_join(&j.join_id), label))
                                .color(color)
                                .strong(),
                        );
                    });
            }
        });
        ui.separator();
    }

    fn go_to_span(&mut self, span_index: usize) {
        if !self.can_play() || span_index >= self.span_output_starts.len() {
            self.selected_span = span_index;
            return;
        }
        self.selected_span = span_index;
        if self.engine.is_playing() {
            self.engine.halt_playback();
        }
        let pos = self.span_output_starts[span_index];
        match self.engine.seek_output(pos) {
            Ok(()) => {
                self.set_status(
                    format!("Span {} — {}", span_index + 1, format_time_sec(pos)),
                    StatusKind::Info,
                );
            }
            Err(e) => {
                self.set_status(format!("Seek failed: {e}"), StatusKind::Error);
            }
        }
    }

    fn nudge_playhead(&mut self, delta_sec: f64) {
        if !self.can_play() {
            return;
        }
        if self.engine.is_playing() {
            self.engine.halt_playback();
        }
        let dur = self.engine.output_duration();
        let pos = (self.engine.output_position() + delta_sec).clamp(0.0, dur);
        if let Err(e) = self.engine.seek_output(pos) {
            self.set_status(format!("Seek failed: {e}"), StatusKind::Error);
        }
    }

    fn transport_panel(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let can_play = self.can_play() && !self.saving;
            if ui.add_enabled(can_play, egui::Button::new("▶ Play")).clicked() {
                match self.engine.play() {
                    Ok(()) => {
                        self.set_status(
                            format!(
                                "Playing {} / {}",
                                format_time_sec(self.engine.output_position()),
                                format_time_sec(self.engine.output_duration())
                            ),
                            StatusKind::Playing,
                        );
                        if let (Some(p), Some(dir)) = (&self.project, &self.project_dir) {
                            diagnostics::log_play_diagnostics(
                                p,
                                dir,
                                self.engine.output_position(),
                            );
                        }
                    }
                    Err(e) => {
                        let msg = format!("Playback failed: {e}");
                        tracing::error!(error = %e, "playback failed");
                        self.set_status(&msg, StatusKind::Error);
                    }
                }
            }
            if ui.button("⏸ Pause").clicked() {
                self.engine.pause();
            }
            let can_seek = self.can_play() && !self.saving;
            if ui
                .add_enabled(can_seek, egui::Button::new("−"))
                .on_hover_text("Back one frame (~42 ms)")
                .clicked()
            {
                self.nudge_playhead(-SEEK_FRAME_SEC);
            }
            if ui
                .add_enabled(can_seek, egui::Button::new("+"))
                .on_hover_text("Forward one frame (~42 ms)")
                .clicked()
            {
                self.nudge_playhead(SEEK_FRAME_SEC);
            }
            if self.engine.is_playing() {
                ui.label(RichText::new("Playing").color(theme::ready_green()).strong());
            } else if !can_play {
                self.warn_label(ui, "Render transitions to preview");
            }
        });
        let mut pos = self.engine.output_position();
        let dur = self.engine.output_duration().max(0.01);
        let slider = ui.add_enabled(
            self.can_play(),
            egui::Slider::new(&mut pos, 0.0..=dur).smart_aim(true),
        );
        if slider.drag_stopped() {
            if let Err(e) = self.engine.seek_output(pos) {
                let msg = format!("Seek failed: {e}");
                tracing::warn!(position_sec = pos, error = %e, "seek failed");
                self.set_status(msg, StatusKind::Error);
            }
        }
        ui.label(
            RichText::new(format!(
                "{} / {}",
                format_time_sec(pos),
                format_time_sec(dur)
            ))
            .weak(),
        );
    }
}

/// One frame @ 23.976 fps — matches virtual demux playhead step.
const SEEK_FRAME_SEC: f64 = 1001.0 / 24000.0;

fn short_join(id: &str) -> String {
    id.strip_prefix("join-")
        .unwrap_or(id)
        .chars()
        .take(16)
        .collect()
}

fn format_span_row(i: usize, span: &Span) -> String {
    let join = span
        .join_after
        .as_ref()
        .map(|j| format!("{:?}", j.kind))
        .unwrap_or_else(|| "—".into());
    format!(
        "#{} {} → {}",
        i + 1,
        relay_video_core::format_time_range(span.source_in, span.source_out),
        join
    )
}
