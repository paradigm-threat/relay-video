//! Per-project append-only session log.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

pub struct ProjectLog {
    path: PathBuf,
}

impl ProjectLog {
    pub fn open(project_dir: &Path, relative: &str) -> std::io::Result<Self> {
        let path = project_dir.join(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let _ = OpenOptions::new().create(true).append(true).open(&path)?;
        Ok(Self { path })
    }

    pub fn write(&self, level: &str, message: &str) {
        let line = format!(
            "{} [{}] {}\n",
            chrono_now(),
            level,
            message.replace('\n', " ")
        );
        if let Ok(mut f) = OpenOptions::new().append(true).open(&self.path) {
            let _ = f.write_all(line.as_bytes());
        }
        tracing::debug!(log = %self.path.display(), "{message}");
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

fn chrono_now() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let d = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format!("{}.{:03}", d.as_secs(), d.subsec_millis())
}
