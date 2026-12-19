use std::fs;
use std::path::{Path, PathBuf};

use chrono::Utc;
use serde::{Deserialize, Serialize};

const MAX_RECENT_REPOS: usize = 30;

/// Metadata for a recently opened Git repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentRepository {
    pub path: PathBuf,
    pub name: String,
    pub last_opened_unix: i64,
}

/// Persisted application configuration stored in the OS config directory.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub recent_repositories: Vec<RecentRepository>,
    #[serde(default)]
    pub active_repository: Option<PathBuf>,
    #[serde(default = "default_sidebar_width")]
    pub sidebar_width: f32,
}

fn default_sidebar_width() -> f32 {
    280.0
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            recent_repositories: Vec::new(),
            active_repository: None,
            sidebar_width: default_sidebar_width(),
        }
    }
}

impl AppConfig {
    pub fn config_path() -> Option<PathBuf> {
        dirs::config_dir().map(|dir| dir.join("gitfast").join("config.json"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::default();
        };
        Self::load_from_path(&path)
    }

    pub fn load_from_path(path: &Path) -> Self {
        let Ok(contents) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&contents).unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), String> {
        let Some(path) = Self::config_path() else {
            return Err("Could not determine OS configuration directory".to_string());
        };
        self.save_to_path(&path)
    }

    pub fn save_to_path(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create config directory: {e}"))?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Failed to serialize config: {e}"))?;
        fs::write(path, json).map_err(|e| format!("Failed to write config file: {e}"))
    }

    /// Add or move a repository to the top of the recent list and set it active.
    pub fn add_or_touch_repository(&mut self, path: PathBuf) {
        let normalized = normalize_display_path(&path);
        let name = repo_display_name(&normalized);
        let now = Utc::now().timestamp();

        self.recent_repositories.retain(|r| r.path != normalized);
        self.recent_repositories.insert(
            0,
            RecentRepository {
                path: normalized.clone(),
                name,
                last_opened_unix: now,
            },
        );
        self.recent_repositories.truncate(MAX_RECENT_REPOS);
        self.active_repository = Some(normalized);
    }

    /// Remove a repository from the recent list.
    pub fn remove_repository(&mut self, path: &Path) {
        self.recent_repositories.retain(|r| r.path != path);
        if self.active_repository.as_deref() == Some(path) {
            self.active_repository = self.recent_repositories.first().map(|r| r.path.clone());
        }
    }
}

/// Strip Windows verbatim prefix `\\?\` when displaying canonicalized paths.
pub fn normalize_display_path(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let s = path.to_string_lossy();
        if let Some(stripped) = s.strip_prefix(r"\\?\") {
            return PathBuf::from(stripped);
        }
    }
    path.to_path_buf()
}

pub fn repo_display_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn saves_loads_and_manages_recent_repositories() {
        let dir = TempDir::new().unwrap();
        let cfg_path = dir.path().join("config.json");

        let mut cfg = AppConfig::default();
        cfg.add_or_touch_repository(PathBuf::from("/tmp/alpha"));
        cfg.add_or_touch_repository(PathBuf::from("/tmp/beta"));
        cfg.add_or_touch_repository(PathBuf::from("/tmp/alpha"));

        assert_eq!(cfg.recent_repositories.len(), 2);
        assert_eq!(cfg.recent_repositories[0].name, "alpha");
        assert_eq!(cfg.active_repository, Some(PathBuf::from("/tmp/alpha")));

        cfg.save_to_path(&cfg_path).unwrap();
        let loaded = AppConfig::load_from_path(&cfg_path);
        assert_eq!(loaded.recent_repositories.len(), 2);
        assert_eq!(loaded.active_repository, Some(PathBuf::from("/tmp/alpha")));

        let mut loaded = loaded;
        loaded.remove_repository(Path::new("/tmp/alpha"));
        assert_eq!(loaded.recent_repositories.len(), 1);
        assert_eq!(loaded.active_repository, Some(PathBuf::from("/tmp/beta")));
    }
}
