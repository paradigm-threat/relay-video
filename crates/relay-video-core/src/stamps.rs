use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RenderStamps {
    pub schema: String,
    pub compiler_version: String,
    pub edit_generation: u64,
    pub kdenlive_hash: Option<String>,
    pub melt_hash: Option<String>,
    pub patches: std::collections::BTreeMap<String, PatchStamp>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PatchStamp {
    pub recipe_hash: String,
    pub relative_path: String,
    pub rendered_at: String,
}

impl RenderStamps {
    pub const SCHEMA: &'static str = "relay-video.stamps.v1";

    pub fn load(path: &std::path::Path) -> std::io::Result<Self> {
        let s = std::fs::read_to_string(path)?;
        serde_json::from_str(&s).map_err(std::io::Error::other)
    }

    pub fn save(&self, path: &std::path::Path) -> std::io::Result<()> {
        let s = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(path, s)
    }
}
