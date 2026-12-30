use crate::project::{JoinSpec, Project};
use crate::segment::{JoinTransition, SegmentKind};
use crate::timeline::{EditTimeline, TimelineEvent};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;

pub const COMPILER_VERSION: &str = "relay-video-compile-0.1.0";
pub const DEFAULT_FADE_SEC: f64 = 0.35;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PatchRecipe {
    pub join_id: String,
    pub kind: JoinTransition,
    pub span_a_id: String,
    pub span_b_id: String,
    pub source_out_a: f64,
    pub source_in_b: f64,
    pub gap_sec: f64,
    pub fade_sec: f64,
    pub output_start_sec: f64,
    pub output_end_sec: f64,
    pub patch_video: bool,
    pub patch_audio: bool,
    pub audio_asset: Option<String>,
    pub recipe_hash: String,
    pub relative_path: String,
}

#[derive(Debug, Clone)]
pub struct CompiledProject {
    pub timeline: EditTimeline,
    pub recipes: Vec<PatchRecipe>,
}

pub fn needs_patch(join: &JoinSpec) -> bool {
    join.kind.needs_patch()
}

pub fn compile_timeline(project: &Project) -> EditTimeline {
    let source_tl = compile_source_only_timeline(project);
    let recipes = compile_patch_recipes(project, &source_tl);
    compile_timeline_with_patches(project, &recipes)
}

/// Source spans only — used internally to place patch recipes before expansion.
fn compile_source_only_timeline(project: &Project) -> EditTimeline {
    let mut events = Vec::new();
    let mut out_t = 0.0_f64;
    for (i, span) in project.spans.iter().enumerate() {
        let len = (span.source_out - span.source_in).max(0.0);
        events.push(TimelineEvent {
            id: format!("e-{i}"),
            kind: SegmentKind::Source,
            out_start_sec: out_t,
            out_end_sec: out_t + len,
            source_in_sec: Some(span.source_in),
            source_out_sec: Some(span.source_out),
            patch_path: None,
            join_id: None,
        });
        out_t += len;
    }
    EditTimeline {
        schema: EditTimeline::SCHEMA.into(),
        events,
    }
}

/// Full output timeline including baked patch segments between source spans.
pub fn compile_timeline_with_patches(project: &Project, recipes: &[PatchRecipe]) -> EditTimeline {
    let mut events = Vec::new();
    let mut out_t = 0.0_f64;
    for (i, span) in project.spans.iter().enumerate() {
        let len = (span.source_out - span.source_in).max(0.0);
        events.push(TimelineEvent {
            id: format!("e-{i}"),
            kind: SegmentKind::Source,
            out_start_sec: out_t,
            out_end_sec: out_t + len,
            source_in_sec: Some(span.source_in),
            source_out_sec: Some(span.source_out),
            patch_path: None,
            join_id: None,
        });
        out_t += len;

        if let Some(recipe) = recipes.iter().find(|r| r.span_a_id == span.id) {
            let kind = if recipe.patch_video && recipe.patch_audio {
                SegmentKind::AvPatch
            } else if recipe.patch_video {
                SegmentKind::VideoPatch
            } else {
                SegmentKind::AudioPatch
            };
            events.push(TimelineEvent {
                id: format!("p-{}", recipe.join_id),
                kind,
                out_start_sec: out_t,
                out_end_sec: out_t + recipe.fade_sec,
                source_in_sec: None,
                source_out_sec: None,
                patch_path: Some(recipe.relative_path.clone()),
                join_id: Some(recipe.join_id.clone()),
            });
            out_t += recipe.fade_sec;
        }
    }
    EditTimeline {
        schema: EditTimeline::SCHEMA.into(),
        events,
    }
}

pub fn compile_patch_recipes(project: &Project, timeline: &EditTimeline) -> Vec<PatchRecipe> {
    let mut recipes = Vec::new();
    for (i, span) in project.spans.iter().enumerate() {
        let Some(join) = &span.join_after else { continue };
        if !needs_patch(join) {
            continue;
        }
        let Some(next) = project.spans.get(i + 1) else {
            continue;
        };
        let gap = (next.source_in - span.source_out).max(0.0);
        let fade = join.fade_sec.unwrap_or(DEFAULT_FADE_SEC);
        let (patch_video, patch_audio) = patch_flags(join.kind);
        let output_start = timeline.events.get(i).map(|e| e.out_end_sec).unwrap_or(0.0);
        let output_end = output_start + fade;
        let join_id = format!("join-{}-{}", span.id, next.id);
        let mut recipe = PatchRecipe {
            join_id: join_id.clone(),
            kind: join.kind,
            span_a_id: span.id.clone(),
            span_b_id: next.id.clone(),
            source_out_a: span.source_out,
            source_in_b: next.source_in,
            gap_sec: gap,
            fade_sec: fade,
            output_start_sec: output_start,
            output_end_sec: output_end,
            patch_video,
            patch_audio,
            audio_asset: join.audio_asset.clone(),
            recipe_hash: String::new(),
            relative_path: patch_relative_path(&join_id, patch_video, patch_audio),
        };
        recipe.recipe_hash = recipe_hash(project, &recipe);
        recipes.push(recipe);
    }
    recipes
}

pub fn compile_project(project: &Project) -> CompiledProject {
    let source_tl = compile_source_only_timeline(project);
    let recipes = compile_patch_recipes(project, &source_tl);
    let timeline = compile_timeline_with_patches(project, &recipes);
    CompiledProject { timeline, recipes }
}

/// Output timeline start time for each project span (includes patch segments in between).
pub fn span_output_starts(project: &Project) -> Vec<f64> {
    let compiled = compile_project(project);
    (0..project.spans.len())
        .map(|i| {
            compiled
                .timeline
                .events
                .iter()
                .find(|e| e.id == format!("e-{i}"))
                .map(|e| e.out_start_sec)
                .unwrap_or(0.0)
        })
        .collect()
}

fn patch_flags(kind: JoinTransition) -> (bool, bool) {
    match kind {
        JoinTransition::HardCut | JoinTransition::SeekJoin => (false, false),
        JoinTransition::VideoFade | JoinTransition::VideoDipBlack => (true, false),
        JoinTransition::AudioFade | JoinTransition::AudioReplace => (false, true),
        JoinTransition::AvCrossfade => (true, true),
    }
}

fn patch_relative_path(join_id: &str, video: bool, audio: bool) -> String {
    let id = join_id.replace('/', "_");
    if video && audio {
        format!("patches/av-{id}.mkv")
    } else if video {
        format!("patches/v-{id}.mkv")
    } else {
        format!("patches/a-{id}.mka")
    }
}

pub fn recipe_hash(project: &Project, recipe: &PatchRecipe) -> String {
    let mut h = Sha256::new();
    h.update(COMPILER_VERSION.as_bytes());
    h.update(project.source.path.as_bytes());
    h.update(recipe.join_id.as_bytes());
    h.update(format!("{:?}", recipe.kind).as_bytes());
    h.update(recipe.source_out_a.to_le_bytes());
    h.update(recipe.source_in_b.to_le_bytes());
    h.update(recipe.gap_sec.to_le_bytes());
    h.update(recipe.fade_sec.to_le_bytes());
    if let Some(a) = &recipe.audio_asset {
        h.update(a.as_bytes());
    }
    hex::encode(h.finalize())
}

pub fn stale_join_ids(recipes: &[PatchRecipe], stamps: &crate::stamps::RenderStamps) -> Vec<String> {
    recipes
        .iter()
        .filter(|r| {
            stamps
                .patches
                .get(&r.join_id)
                .map(|s| s.recipe_hash != r.recipe_hash)
                .unwrap_or(true)
        })
        .map(|r| r.join_id.clone())
        .collect()
}

pub fn is_playback_ready(recipes: &[PatchRecipe], stamps: &crate::stamps::RenderStamps) -> bool {
    stale_join_ids(recipes, stamps).is_empty()
}

pub fn kdenlive_export_hash(project: &Project, timeline: &EditTimeline) -> String {
    let mut h = Sha256::new();
    h.update(COMPILER_VERSION.as_bytes());
    h.update(project.to_json_pretty().unwrap_or_default().as_bytes());
    h.update(
        serde_json::to_string(timeline)
            .unwrap_or_default()
            .as_bytes(),
    );
    hex::encode(h.finalize())
}

pub fn write_timeline(path: &Path, timeline: &EditTimeline) -> std::io::Result<()> {
    let s = serde_json::to_string_pretty(timeline).map_err(std::io::Error::other)?;
    std::fs::write(path, s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::Span;
    use crate::project::JoinSpec;

    #[test]
    fn hard_cut_no_patch() {
        let mut p = Project::new("t", "/x.mkv");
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
        let c = compile_project(&p);
        assert_eq!(c.recipes.len(), 0);
        assert!((c.timeline.output_duration_sec() - 20.0).abs() < 0.001);
    }

    #[test]
    fn dip_black_needs_patch() {
        let mut p = Project::new("t", "/x.mkv");
        p.spans = vec![
            Span {
                id: "a".into(),
                source_in: 0.0,
                source_out: 10.0,
                join_after: Some(JoinSpec {
                    kind: JoinTransition::VideoDipBlack,
                    fade_sec: Some(0.5),
                    audio_asset: None,
                }),
            },
            Span {
                id: "b".into(),
                source_in: 100.0,
                source_out: 110.0,
                join_after: None,
            },
        ];
        let c = compile_project(&p);
        assert_eq!(c.recipes.len(), 1);
        assert!(c.recipes[0].patch_video);
        assert!((c.timeline.output_duration_sec() - 20.5).abs() < 0.001);
    }
}
