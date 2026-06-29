//! Bake transition patches via ffmpeg CLI (works without libav dev headers).

use relay_video_core::compile::PatchRecipe;
use relay_video_core::ffmpeg_cli::{self, FfprobeResult, FfmpegCliError};
use relay_video_core::project::Project;
use relay_video_core::segment::JoinTransition;
use std::path::Path;

pub fn bake_patch_ffmpeg(
    project: &Project,
    recipe: &PatchRecipe,
    out: &Path,
    source_probe: &FfprobeResult,
) -> Result<(), FfmpegCliError> {
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent).map_err(|e| FfmpegCliError::CommandFailed(e.to_string()))?;
    }
    let w = source_probe.width.max(320);
    let h = source_probe.height.max(240);
    let dur = format!("{:.3}", recipe.fade_sec.max(0.1));
    let source = project.source.path.as_str();

    match recipe.kind {
        JoinTransition::VideoDipBlack | JoinTransition::VideoFade => {
            let color = if matches!(recipe.kind, JoinTransition::VideoDipBlack) {
                "black"
            } else {
                "gray"
            };
            ffmpeg_cli::run_ffmpeg(&[
                "-f",
                "lavfi",
                "-i",
                &format!("color=c={color}:s={w}x{h}:d={dur}"),
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
                out.to_str().unwrap(),
            ])
        }
        JoinTransition::AudioFade | JoinTransition::AudioReplace => {
            if Path::new(source).exists() {
                let fade = format!("{:.3}", recipe.fade_sec);
                let filter = format!(
                    "[0:a]atrim=0:{fade},asetpts=PTS-STARTPTS[a0];\
                     [0:a]atrim={fade},asetpts=PTS-STARTPTS[a1];\
                     [a0][a1]acrossfade=d={fade}:c1=tri:c2=tri[out]"
                );
                ffmpeg_cli::run_ffmpeg(&[
                    "-i",
                    source,
                    "-filter_complex",
                    &filter,
                    "-map",
                    "[out]",
                    "-c:a",
                    "aac",
                    out.to_str().unwrap(),
                ])
            } else {
                ffmpeg_cli::run_ffmpeg(&[
                    "-f",
                    "lavfi",
                    "-i",
                    &format!("sine=frequency=440:duration={dur}"),
                    "-c:a",
                    "aac",
                    out.to_str().unwrap(),
                ])
            }
        }
        JoinTransition::AvCrossfade => {
            ffmpeg_cli::run_ffmpeg(&[
                "-f",
                "lavfi",
                "-i",
                &format!("color=c=gray:s={w}x{h}:d={dur}"),
                "-f",
                "lavfi",
                "-i",
                &format!("sine=frequency=220:duration={dur}"),
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-shortest",
                out.to_str().unwrap(),
            ])
        }
        JoinTransition::HardCut | JoinTransition::SeekJoin => Err(FfmpegCliError::CommandFailed(
            "hard cut does not need patch".into(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use relay_video_core::compile::compile_project;
    use relay_video_core::project::{JoinSpec, Project, Span};
    use relay_video_core::segment::JoinTransition;
    use tempfile::TempDir;

    #[test]
    fn bake_video_dip_produces_media() {
        if !ffmpeg_cli::ffmpeg_on_path() {
            eprintln!("skip: ffmpeg not on PATH");
            return;
        }
        let dir = TempDir::new().unwrap();
        let src = dir.path().join("src.mkv");
        ffmpeg_cli::generate_noise_source(&src, 3.0).unwrap();
        let probe = ffmpeg_cli::ffprobe_media(&src).unwrap();

        let mut p = Project::new("t", src.display().to_string());
        p.spans = vec![
            Span {
                id: "a".into(),
                source_in: 0.0,
                source_out: 1.0,
                join_after: Some(JoinSpec {
                    kind: JoinTransition::VideoDipBlack,
                    fade_sec: Some(0.4),
                    audio_asset: None,
                }),
            },
            Span {
                id: "b".into(),
                source_in: 2.0,
                source_out: 3.0,
                join_after: None,
            },
        ];
        let compiled = compile_project(&p);
        let recipe = &compiled.recipes[0];
        let out = dir.path().join(&recipe.relative_path);
        bake_patch_ffmpeg(&p, recipe, &out, &probe).unwrap();
        assert!(ffmpeg_cli::patch_is_media_file(&out));
        let pr = ffmpeg_cli::ffprobe_media(&out).unwrap();
        assert!(pr.duration_sec > 0.3 && pr.duration_sec < 0.6);
    }
}
