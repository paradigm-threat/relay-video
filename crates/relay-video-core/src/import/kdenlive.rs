use crate::compile::DEFAULT_FADE_SEC;
use crate::project::{JoinSpec, Project, SourceRef, Span, SubtitlesRef};
use crate::segment::JoinTransition;
use roxmltree::Document;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ImportError {
    #[error("no .kdenlive found in {0}")]
    NoKdenlive(PathBuf),
    #[error("xml: {0}")]
    Xml(String),
    #[error("parse: {0}")]
    Parse(String),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("too many spans ({0}) — manual kdenlive with micro-cuts; trim in Kdenlive first")]
    TooManySpans(usize),
}

#[derive(Debug, Clone)]
pub struct ImportReport {
    pub project_dir: PathBuf,
    pub kdenlive_path: PathBuf,
    pub spans: usize,
    pub source_path: String,
    pub source_exists: bool,
    pub subtitles: Option<String>,
    pub written: bool,
}

pub const MAX_IMPORT_SPANS: usize = 200;

struct PlaylistEntry {
    source_in: f64,
    source_out: f64,
    audio_fade_in: bool,
    audio_fade_out: bool,
    audio_fade_sec: Option<f64>,
    video_fade_in: bool,
    video_fade_out: bool,
    video_fade_sec: Option<f64>,
}

pub fn import_fanedit_dir(project_dir: &Path, write: bool) -> Result<(Project, ImportReport), ImportError> {
    let kden = find_primary_kdenlive(project_dir)?;
    let project = import_kdenlive(&kden)?;
    let source_exists = Path::new(&project.source.path).exists();
    let subtitles = project.subtitles.as_ref().map(|s| s.path.clone());
    let report = ImportReport {
        project_dir: project_dir.to_path_buf(),
        kdenlive_path: kden,
        spans: project.spans.len(),
        source_path: project.source.path.clone(),
        source_exists,
        subtitles,
        written: false,
    };
    if write {
        let out = project_dir.join("project.json");
        std::fs::write(out, project.to_json_pretty()?)?;
        return Ok((
            project,
            ImportReport {
                written: true,
                ..report
            },
        ));
    }
    Ok((project, report))
}

pub fn import_kdenlive(kdenlive_path: &Path) -> Result<Project, ImportError> {
    let xml = std::fs::read_to_string(kdenlive_path).map_err(ImportError::Io)?;
    let doc = Document::parse(&xml).map_err(|e| ImportError::Xml(e.to_string()))?;
    let project_dir = kdenlive_path
        .parent()
        .ok_or_else(|| ImportError::Parse("kdenlive has no parent".into()))?;

    let chain_id = detect_primary_chain(&doc)?;
    let source = parse_chain_resource(&doc, &chain_id)?;
    let audio_entries = parse_playlist_entries(&doc, "playlist2", &chain_id)?;
    let video_entries = parse_playlist_entries(&doc, "playlist3", &chain_id).unwrap_or_default();

    if audio_entries.is_empty() {
        return Err(ImportError::Parse(format!(
            "playlist2 has no segments for {chain_id}"
        )));
    }
    if audio_entries.len() > MAX_IMPORT_SPANS {
        return Err(ImportError::TooManySpans(audio_entries.len()));
    }

    let title = project_dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Untitled")
        .to_string();

    let mut spans = Vec::with_capacity(audio_entries.len());
    for (i, entry) in audio_entries.iter().enumerate() {
        let video = video_entries.get(i);
        let join_after = if i + 1 < audio_entries.len() {
            Some(join_between(
                entry,
                &audio_entries[i + 1],
                video,
                video_entries.get(i + 1),
            ))
        } else {
            None
        };
        spans.push(Span {
            id: format!("s{}", i + 1),
            source_in: entry.source_in,
            source_out: entry.source_out,
            join_after,
        });
    }

    let subtitles = find_canonical_srt(project_dir, &title).map(|p| {
        let rel = p
            .strip_prefix(project_dir)
            .map(|r| r.to_string_lossy().into_owned())
            .unwrap_or_else(|_| p.display().to_string());
        SubtitlesRef {
            path: rel,
            canonical: "source".into(),
        }
    });

    Ok(Project {
        schema: Project::SCHEMA.into(),
        title,
        source: SourceRef {
            path: source,
            fingerprint: None,
        },
        subtitles,
        spans,
        assets: Default::default(),
        export: Default::default(),
        settings: Default::default(),
    })
}

pub fn find_primary_kdenlive(project_dir: &Path) -> Result<PathBuf, ImportError> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    for entry in std::fs::read_dir(project_dir).map_err(ImportError::Io)? {
        let entry = entry.map_err(ImportError::Io)?;
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("kdenlive") {
            continue;
        }
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let lower = name.to_lowercase();
        if lower.contains("dialog-split")
            || lower.contains("trailer")
            || lower.contains(".snap.")
            || lower == "legacy.kdenlive"
        {
            continue;
        }
        candidates.push(path);
    }
    candidates.sort();
    if candidates.is_empty() {
        return Err(ImportError::NoKdenlive(project_dir.to_path_buf()));
    }
    // Prefer file whose stem matches the folder name.
    let dir_name = project_dir.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if let Some(best) = candidates
        .iter()
        .find(|p| p.file_stem().and_then(|s| s.to_str()) == Some(dir_name))
    {
        return Ok(best.clone());
    }
    Ok(candidates[0].clone())
}

fn detect_primary_chain(doc: &Document) -> Result<String, ImportError> {
    let mut counts: std::collections::BTreeMap<String, usize> = Default::default();
    for node in doc.descendants() {
        if node.tag_name().name() != "playlist" || node.attribute("id") != Some("playlist2") {
            continue;
        }
        for child in node.children() {
            if child.tag_name().name() != "entry" {
                continue;
            }
            if let Some(p) = child.attribute("producer") {
                if p.starts_with("chain") {
                    *counts.entry(p.to_string()).or_default() += 1;
                }
            }
        }
        break;
    }
    counts
        .into_iter()
        .max_by_key(|(_, n)| *n)
        .map(|(id, _)| id)
        .ok_or_else(|| ImportError::Parse("no chain entries in playlist2".into()))
}

fn parse_chain_resource(doc: &Document, chain_id: &str) -> Result<String, ImportError> {
    for node in doc.descendants() {
        if node.tag_name().name() != "chain" {
            continue;
        }
        if node.attribute("id") != Some(chain_id) {
            continue;
        }
        for child in node.children() {
            if child.tag_name().name() != "property" {
                continue;
            }
            if child.attribute("name") == Some("resource") {
                if let Some(text) = child.text() {
                    let t = text.trim();
                    if !t.is_empty() && t != "black" {
                        return Ok(t.to_string());
                    }
                }
            }
        }
    }
    Err(ImportError::Parse(format!("{chain_id} resource not found")))
}

fn parse_playlist_entries(
    doc: &Document,
    playlist_id: &str,
    chain_id: &str,
) -> Result<Vec<PlaylistEntry>, ImportError> {
    let mut entries = Vec::new();
    for node in doc.descendants() {
        if node.tag_name().name() != "playlist" {
            continue;
        }
        if node.attribute("id") != Some(playlist_id) {
            continue;
        }
        for child in node.children() {
            if child.tag_name().name() != "entry" {
                continue;
            }
            if child.attribute("producer") != Some(chain_id) {
                continue;
            }
            let source_in = timecode_to_sec(child.attribute("in").unwrap_or("0"))?;
            let source_out = timecode_to_sec(child.attribute("out").unwrap_or("0"))?;
            if source_out <= source_in {
                continue;
            }
            let mut audio_fade_in = false;
            let mut audio_fade_out = false;
            let mut audio_fade_sec = None;
            let mut video_fade_in = false;
            let mut video_fade_out = false;
            let mut video_fade_sec = None;
            for filter in child.children().filter(|n| n.tag_name().name() == "filter") {
                let kid = filter_property(filter, "kdenlive_id");
                let service = filter_property(filter, "mlt_service");
                let fin = filter.attribute("in").unwrap_or("0");
                let fout = filter.attribute("out").unwrap_or("0");
                let dur = timecode_to_sec(fout).ok().and_then(|end| {
                    timecode_to_sec(fin)
                        .ok()
                        .map(|start| (end - start).abs().max(0.05))
                });
                match kid.as_deref() {
                    Some("fadein") => {
                        audio_fade_in = true;
                        audio_fade_sec = dur.or(audio_fade_sec);
                    }
                    Some("fadeout") => {
                        audio_fade_out = true;
                        audio_fade_sec = dur.or(audio_fade_sec);
                    }
                    Some("fade_from_black") | Some("fade_from_white") if service.as_deref() == Some("brightness") => {
                        video_fade_in = true;
                        video_fade_sec = dur.or(video_fade_sec);
                    }
                    Some("fade_to_black") | Some("fade_to_white") if service.as_deref() == Some("brightness") => {
                        video_fade_out = true;
                        video_fade_sec = dur.or(video_fade_sec);
                    }
                    _ => {}
                }
            }
            entries.push(PlaylistEntry {
                source_in,
                source_out,
                audio_fade_in,
                audio_fade_out,
                audio_fade_sec,
                video_fade_in,
                video_fade_out,
                video_fade_sec,
            });
        }
        break;
    }
    Ok(entries)
}

fn join_between(
    left: &PlaylistEntry,
    right: &PlaylistEntry,
    left_video: Option<&PlaylistEntry>,
    right_video: Option<&PlaylistEntry>,
) -> JoinSpec {
    let audio = left.audio_fade_out || right.audio_fade_in;
    let video = left_video
        .map(|v| v.video_fade_out)
        .unwrap_or(left.video_fade_out)
        || right_video
            .map(|v| v.video_fade_in)
            .unwrap_or(right.video_fade_in);

    let fade_sec = [
        left.audio_fade_sec,
        right.audio_fade_sec,
        left_video.and_then(|v| v.video_fade_sec),
        right_video.and_then(|v| v.video_fade_sec),
    ]
    .into_iter()
    .flatten()
    .next()
    .unwrap_or(DEFAULT_FADE_SEC);

    let kind = match (audio, video) {
        (true, true) => JoinTransition::AvCrossfade,
        (true, false) => JoinTransition::AudioFade,
        (false, true) => JoinTransition::VideoDipBlack,
        (false, false) => JoinTransition::HardCut,
    };

    JoinSpec {
        kind,
        fade_sec: if kind.needs_patch() {
            Some(fade_sec)
        } else {
            None
        },
        audio_asset: None,
    }
}

fn filter_property<'a>(filter: roxmltree::Node<'a, 'a>, name: &str) -> Option<String> {
    filter
        .children()
        .find(|n| n.tag_name().name() == "property" && n.attribute("name") == Some(name))
        .and_then(|n| n.text())
        .map(|t| t.trim().to_string())
}

fn timecode_to_sec(tc: &str) -> Result<f64, ImportError> {
    let tc = tc.trim().replace(',', ".");
    let parts: Vec<&str> = tc.split(':').collect();
    if parts.len() != 3 {
        return Err(ImportError::Parse(format!("bad timecode: {tc}")));
    }
    let h: i64 = parts[0]
        .parse()
        .map_err(|_| ImportError::Parse(format!("bad timecode: {tc}")))?;
    let m: i64 = parts[1]
        .parse()
        .map_err(|_| ImportError::Parse(format!("bad timecode: {tc}")))?;
    let s: f64 = parts[2]
        .parse()
        .map_err(|_| ImportError::Parse(format!("bad timecode: {tc}")))?;
    Ok(h as f64 * 3600.0 + m as f64 * 60.0 + s)
}

fn find_canonical_srt(project_dir: &Path, _title: &str) -> Option<PathBuf> {
    let mut best: Option<PathBuf> = None;
    for entry in std::fs::read_dir(project_dir).ok()? {
        let entry = entry.ok()?;
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("srt") {
            continue;
        }
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.contains("shifted") || name.contains("dialog-split") {
            continue;
        }
        best = Some(path);
        break;
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timecode_parses() {
        assert!((timecode_to_sec("00:08:12.701").unwrap() - 492.701).abs() < 0.001);
    }

    #[test]
    #[ignore = "requires FanEdits checkout"]
    fn import_spirited_away() {
        let dir = Path::new("/home/ari/Videos/FanEdits/KidFriendly/Spirited Away (2001) - Kid friendly");
        if !dir.is_dir() {
            return;
        }
        let p = import_fanedit_dir(dir, false).unwrap().0;
        assert_eq!(p.spans.len(), 8);
        assert!(p.spans[0].join_after.is_some());
    }
}
