#![allow(dead_code)]

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::handoff::{TerminalKind, parse_terminal};

#[derive(Debug, Clone)]
pub struct Config {
    pub claude_binary: String,
    pub base_dir: PathBuf,
    pub archive_both: bool,
    pub terminal: TerminalKind,
    pub permission_mode: String,
    pub allowed_tools: Vec<String>,
    pub mouse_capture: bool,
    pub lane_colors: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct ConfigFile {
    claude_binary: Option<String>,
    base_dir: Option<String>,
    archive_both: Option<bool>,
    terminal: Option<String>,
    permission_mode: Option<String>,
    allowed_tools: Option<Vec<String>>,
    mouse_capture: Option<bool>,
    lane_colors: Option<Vec<String>>,
}

impl Config {
    pub fn load(path: Option<&Path>) -> Config {
        let defaults = Config::default();
        // With no explicit --config, read the default config file if present.
        let path: Option<PathBuf> = match path {
            Some(p) => Some(p.to_path_buf()),
            None => {
                let p = crate::handoff::config_path();
                p.exists().then_some(p)
            }
        };
        let Some(path) = path else {
            return defaults;
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            return defaults;
        };
        let Ok(file) = serde_json::from_str::<ConfigFile>(&text) else {
            return defaults;
        };
        Config {
            claude_binary: file.claude_binary.unwrap_or(defaults.claude_binary),
            base_dir: file
                .base_dir
                .map(PathBuf::from)
                .unwrap_or(defaults.base_dir),
            archive_both: file.archive_both.unwrap_or(defaults.archive_both),
            terminal: file
                .terminal
                .map(|s| parse_terminal(&s))
                .unwrap_or(defaults.terminal),
            permission_mode: file.permission_mode.unwrap_or(defaults.permission_mode),
            allowed_tools: file.allowed_tools.unwrap_or_default(),
            mouse_capture: file.mouse_capture.unwrap_or(true),
            lane_colors: file
                .lane_colors
                .filter(|c| !c.is_empty())
                .unwrap_or_else(default_lane_colors),
        }
    }
}

fn default_lane_colors() -> Vec<String> {
    ["cyan", "yellow", "magenta", "green", "blue", "white"]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

impl Default for Config {
    fn default() -> Self {
        Self {
            claude_binary: "claude".to_string(),
            base_dir: dirs::home_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join(".agent-control-tower"),
            archive_both: true,
            terminal: TerminalKind::Auto,
            permission_mode: "acceptEdits".to_string(),
            allowed_tools: Vec::new(),
            mouse_capture: true,
            lane_colors: default_lane_colors(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_when_no_file() {
        let cfg = Config::load(None);
        assert_eq!(cfg.claude_binary, "claude");
        assert!(cfg.archive_both);
        assert_eq!(cfg.terminal, TerminalKind::Auto);
        assert_eq!(cfg.permission_mode, "acceptEdits");
        // allowed_tools/base_dir come from the default config file if present.
        let _ = cfg.allowed_tools;
        let _ = cfg.base_dir;
    }

    #[test]
    fn overrides_from_file() {
        let dir = std::env::temp_dir().join(format!("act-cfg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        std::fs::write(
            &path,
            r#"{"claude_binary":"claude-nightly","archive_both":false,"terminal":"kitty","permission_mode":"bypassPermissions","allowed_tools":["Bash(cargo:*:*)"]}"#,
        )
        .unwrap();
        let cfg = Config::load(Some(&path));
        assert_eq!(cfg.claude_binary, "claude-nightly");
        assert!(!cfg.archive_both);
        assert_eq!(cfg.terminal, TerminalKind::Kitty);
        assert_eq!(cfg.permission_mode, "bypassPermissions");
        assert_eq!(cfg.allowed_tools, vec!["Bash(cargo:*:*)".to_string()]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
