//! Recent project paths (persisted).

use std::path::{Path, PathBuf};

const MAX_RECENT: usize = 15;

pub struct RecentProjects {
    paths: Vec<PathBuf>,
}

impl RecentProjects {
    pub fn load() -> Self {
        let paths = config_path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|raw| parse_list(&raw))
            .unwrap_or_default();
        Self { paths }
    }

    pub fn save(&self) {
        let Some(path) = config_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let body = serde_json::to_string(&self.paths).unwrap_or_else(|_| "[]".into());
        let _ = std::fs::write(path, format!("{{\"paths\":{body}}}"));
    }

    pub fn iter(&self) -> impl Iterator<Item = &PathBuf> {
        self.paths.iter()
    }

    pub fn push(&mut self, project_dir: &Path) {
        let canon = project_dir.to_path_buf();
        self.paths.retain(|p| p != &canon);
        self.paths.insert(0, canon);
        self.paths.truncate(MAX_RECENT);
    }
}

fn config_path() -> Option<PathBuf> {
    dirs::cache_dir().map(|d| d.join("relay-video/recent.json"))
}

fn parse_list(raw: &str) -> Vec<PathBuf> {
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(raw) {
        if let Some(arr) = v.get("paths").and_then(|p| p.as_array()) {
            return arr
                .iter()
                .filter_map(|e| e.as_str().map(PathBuf::from))
                .take(MAX_RECENT)
                .collect();
        }
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_recent_json() {
        let raw = r#"{"paths":["/a/b","/c/d"]}"#;
        let v = parse_list(raw);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0], PathBuf::from("/a/b"));
    }
}
