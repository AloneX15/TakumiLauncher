//! Global launcher settings (`settings.json`).

use crate::state::write_atomic;
use serde::{Deserialize, Serialize};
use std::path::Path;

const FILE: &str = "settings.json";
pub const MIN_MEMORY_MB: u32 = 512;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// `auto`: the launcher sizes the heap for the PC and the instance; `manual`: `memory_mb`.
    /// Missing in files from before it existed (see [`Settings::load`]).
    #[serde(default)] // `None` when missing, not the struct default, so `load` can tell old files apart.
    pub memory_mode: Option<MemoryMode>,
    /// Maximum Java heap, in MiB, in manual mode.
    pub memory_mb: u32,
    /// Java executable to use instead of the managed runtimes.
    pub java_path: Option<String>,
    /// Extra JVM arguments, whitespace separated.
    pub jvm_args: String,
    pub show_snapshots: bool,
    /// Tune the JVM (heap, garbage collector) and process priority for the game.
    pub optimize_game: bool,
    /// Minimize the launcher (and free its memory) while a game runs; it comes back when the game closes.
    pub minimize_on_launch: bool,
    /// On PCs with integrated and dedicated graphics, ask Windows to run the game on the dedicated one.
    pub prefer_dedicated_gpu: bool,
    /// Interface language ("es", "en"); `None` until the interface picks one from the system language.
    /// Changed only through `set_language`, never by saving the settings form.
    pub language: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MemoryMode {
    Auto,
    Manual,
}

/// The fixed default before automatic memory existed.
const OLD_DEFAULT_MEMORY_MB: u32 = 4096;

impl Default for Settings {
    fn default() -> Self {
        Self {
            memory_mode: Some(MemoryMode::Auto),
            memory_mb: OLD_DEFAULT_MEMORY_MB,
            java_path: None,
            jvm_args: String::new(),
            show_snapshots: false,
            optimize_game: true,
            minimize_on_launch: true,
            prefer_dedicated_gpu: true,
            language: None,
        }
    }
}

impl Settings {
    pub fn load(root: &Path) -> Self {
        std::fs::read_to_string(root.join(FILE))
            .ok()
            .and_then(|text| serde_json::from_str::<Self>(&text).ok())
            .map(|mut settings| {
                // Files from before automatic memory: someone who moved the slider keeps their value.
                settings
                    .memory_mode
                    .get_or_insert(if settings.memory_mb == OLD_DEFAULT_MEMORY_MB {
                        MemoryMode::Auto
                    } else {
                        MemoryMode::Manual
                    });
                settings
            })
            .unwrap_or_default()
    }

    pub fn memory_mode(&self) -> MemoryMode {
        self.memory_mode.unwrap_or(MemoryMode::Auto)
    }

    pub fn save(&mut self, root: &Path) -> anyhow::Result<()> {
        self.memory_mb = self.memory_mb.max(MIN_MEMORY_MB);
        self.java_path = self
            .java_path
            .take()
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty());
        write_atomic(&root.join(FILE), &serde_json::to_vec_pretty(self)?)?;
        Ok(())
    }
}

/// Azure client id for Microsoft sign-in: baked in at build time by whoever publishes the launcher, or the
/// `TAKUMI_MS_CLIENT_ID` environment variable for development. Players never configure it; without one the
/// launcher shows Microsoft sign-in as "coming soon".
pub fn microsoft_client_id() -> Option<String> {
    [
        std::env::var("TAKUMI_MS_CLIENT_ID").ok(),
        option_env!("TAKUMI_MS_CLIENT_ID").map(str::to_string),
    ]
    .into_iter()
    .flatten()
    .map(|id| id.trim().to_string())
    .find(|id| !id.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fields_use_defaults() {
        let settings: Settings = serde_json::from_str(r#"{"memory_mb": 2048}"#).unwrap();
        assert_eq!(settings.memory_mb, 2048);
        assert!(settings.java_path.is_none());
        assert!(settings.optimize_game);
        assert!(settings.minimize_on_launch);
        assert!(!settings.show_snapshots);
    }

    #[test]
    fn old_files_with_a_client_id_still_load() {
        let settings: Settings = serde_json::from_str(r#"{"memory_mb": 3072, "ms_client_id": "abc"}"#).unwrap();
        assert_eq!(settings.memory_mb, 3072);
        let saved = serde_json::to_string(&settings).unwrap();
        assert!(!saved.contains("ms_client_id"));
    }

    #[test]
    fn older_files_pick_a_memory_mode() {
        let root = std::env::temp_dir().join(format!("takumi-settings-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        for (file, expected) in [
            (r#"{"memory_mb": 4096}"#, MemoryMode::Auto),
            (r#"{"memory_mb": 6144}"#, MemoryMode::Manual),
            (r#"{"memory_mb": 6144, "memory_mode": "auto"}"#, MemoryMode::Auto),
        ] {
            std::fs::write(root.join(FILE), file).unwrap();
            assert_eq!(Settings::load(&root).memory_mode, Some(expected), "{file}");
        }
        assert_eq!(
            Settings::load(Path::new("/nonexistent")).memory_mode(),
            MemoryMode::Auto
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn save_normalises_values() {
        let root = std::env::temp_dir().join(format!("takumi-settings-{}", uuid::Uuid::new_v4()));
        let mut settings = Settings {
            memory_mb: 16,
            java_path: Some("   ".into()),
            ..Settings::default()
        };
        settings.save(&root).unwrap();

        let loaded = Settings::load(&root);
        assert_eq!(loaded.memory_mb, MIN_MEMORY_MB);
        assert_eq!(loaded.java_path, None);
        std::fs::remove_dir_all(root).unwrap();
    }
}
