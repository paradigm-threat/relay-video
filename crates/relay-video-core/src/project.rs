use crate::segment::JoinTransition;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceRef {
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubtitlesRef {
    pub path: String,
    pub canonical: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ExportOptions {
    #[serde(default)]
    pub kdenlive: bool,
    #[serde(default)]
    pub melt: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JoinSpec {
    #[serde(rename = "type")]
    pub kind: JoinTransition,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fade_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_asset: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Span {
    pub id: String,
    pub source_in: f64,
    pub source_out: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub join_after: Option<JoinSpec>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProjectSettings {
    /// Append session/playback events to a log file in the project directory.
    #[serde(default = "default_true")]
    pub log_file_enabled: bool,
    /// Relative path under project dir (default: `relay-video.log`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub log_file_path: Option<String>,
}

fn default_true() -> bool {
    true
}

impl ProjectSettings {
    pub fn log_path(&self) -> &str {
        self.log_file_path
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or("relay-video.log")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub schema: String,
    pub title: String,
    pub source: SourceRef,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitles: Option<SubtitlesRef>,
    pub spans: Vec<Span>,
    #[serde(default)]
    pub assets: std::collections::BTreeMap<String, AssetRef>,
    #[serde(default)]
    pub export: ExportOptions,
    #[serde(default)]
    pub settings: ProjectSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetRef {
    pub path: String,
}

impl Project {
    pub const SCHEMA: &'static str = "relay-video.project.v1";

    pub fn new(title: impl Into<String>, source_path: impl Into<String>) -> Self {
        Self {
            schema: Self::SCHEMA.into(),
            title: title.into(),
            source: SourceRef {
                path: source_path.into(),
                fingerprint: None,
            },
            subtitles: None,
            spans: vec![Span {
                id: "s1".into(),
                source_in: 0.0,
                source_out: 0.0,
                join_after: None,
            }],
            assets: Default::default(),
            export: Default::default(),
            settings: ProjectSettings::default(),
        }
    }

    pub fn from_json(s: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(s)
    }

    pub fn to_json_pretty(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }
}
