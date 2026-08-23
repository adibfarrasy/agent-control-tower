use std::path::PathBuf;

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct Config {
    pub claude_binary: String,
    pub base_dir: PathBuf,
    pub archive_both: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            claude_binary: "claude".to_string(),
            base_dir: dirs::home_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join(".agent-control-tower"),
            archive_both: true,
        }
    }
}
