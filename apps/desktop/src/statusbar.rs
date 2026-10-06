//! Bottom status bar and system stats.

use crate::patch_status::{color_for, join_patch_statuses, label_for, JoinPatchStatus};
use relay_video_core::format_time_sec;
use crate::theme;
use egui::{RichText, Ui};
use relay_video_core::project::Project;
use relay_video_playback::gate::PlaybackGateState;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusKind {
    Info,
    Ready,
    Warning,
    Error,
    Playing,
}

#[derive(Debug, Clone)]
pub struct StatusLine {
    pub message: String,
    pub kind: StatusKind,
}

impl Default for StatusLine {
    fn default() -> Self {
        Self {
            message: "Open or create a project.".into(),
            kind: StatusKind::Info,
        }
    }
}

impl StatusLine {
    pub fn text_color(&self, ui: &Ui) -> egui::Color32 {
        match self.kind {
            StatusKind::Info => ui.visuals().text_color(),
            StatusKind::Ready => egui::Color32::from_rgb(120, 220, 150),
            StatusKind::Warning => ui.visuals().warn_fg_color,
            StatusKind::Error => theme::error_red(),
            StatusKind::Playing => egui::Color32::from_rgb(140, 200, 255),
        }
    }
}

pub fn process_ram_mb() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            let kb: u64 = rest.split_whitespace().next()?.parse().ok()?;
            return Some(kb / 1024);
        }
    }
    None
}

pub fn show_footer(
    ui: &mut Ui,
    status: &StatusLine,
    project: Option<&Project>,
    project_dir: Option<&Path>,
    gate: &PlaybackGateState,
    rendering_join: Option<&str>,
    playing: bool,
    position_sec: f64,
    duration_sec: f64,
    project_log: Option<&str>,
    perf_summary: Option<&str>,
    cached_joins: Option<&[JoinPatchStatus]>,
) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(&status.message)
                .color(status.text_color(ui))
                .strong(),
        );

        if playing {
            ui.separator();
            ui.label(
                RichText::new(format!(
                    "▶ {} / {}",
                    format_time_sec(position_sec),
                    format_time_sec(duration_sec)
                ))
                    .color(StatusLine {
                        message: String::new(),
                        kind: StatusKind::Playing,
                    }
                    .text_color(ui))
                    .strong(),
            );
        }

        if let Some(perf) = perf_summary {
            ui.separator();
            ui.label(RichText::new(perf).small().weak());
        }

        if let (Some(_p), Some(_dir)) = (project, project_dir) {
            ui.separator();
            let joins = cached_joins.map(|j| j.to_vec()).unwrap_or_else(|| {
                join_patch_statuses(project.unwrap(), project_dir.unwrap(), rendering_join)
            });
            if joins.is_empty() {
                ui.label(RichText::new("patches: none").small().weak());
            } else {
                ui.label(RichText::new("patches:").small().weak());
                for j in joins {
                    let dot = "●";
                    ui.label(
                        RichText::new(format!("{dot} {}", short_join(&j.join_id)))
                            .color(color_for(j.state))
                            .small(),
                    )
                    .on_hover_text(format!("{} — {}", j.join_id, label_for(j.state)));
                }
            }
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Some(log) = project_log {
                ui.label(RichText::new(format!("log: {log}")).small().weak())
                    .on_hover_text("Project session log (also ~/.cache/relay-video/logs/)");
            }
            if let Some(mb) = process_ram_mb() {
                ui.label(RichText::new(format!("RAM {mb} MiB")).small().weak());
            }
            if matches!(gate, PlaybackGateState::Ready | PlaybackGateState::ReadyHardCutsOnly) {
                ui.label(RichText::new("gate: open").color(theme::ready_green()).small().weak());
            } else if let PlaybackGateState::StalePatches { join_ids } = gate {
                ui.label(
                    RichText::new(format!("gate: {} stale", join_ids.len()))
                        .color(ui.visuals().warn_fg_color)
                        .small(),
                );
            }
        });
    });
}

fn short_join(id: &str) -> String {
    id.strip_prefix("join-")
        .unwrap_or(id)
        .chars()
        .take(12)
        .collect()
}
