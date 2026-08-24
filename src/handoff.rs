#![allow(dead_code)]

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

/// Copy text to the system clipboard (macOS `pbcopy`). Returns false on failure.
pub fn copy_to_clipboard(text: &str) -> bool {
    let mut child = match Command::new("pbcopy").stdin(Stdio::piped()).spawn() {
        Ok(c) => c,
        Err(_) => return false,
    };
    let ok = child
        .stdin
        .take()
        .map(|mut stdin| stdin.write_all(text.as_bytes()).is_ok())
        .unwrap_or(false);
    drop(child.stdin.take());
    let status = child.wait();
    ok && status.map(|s| s.success()).unwrap_or(false)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TerminalKind {
    #[default]
    Auto,
    Terminal,
    Iterm,
    Alacritty,
    Kitty,
    Tmux,
}

pub fn sh_quote(s: &str) -> String {
    s.replace('\'', "'\"'\"'")
}

fn sh_cmd(binary: &str, session_id: &str, dir: &str) -> String {
    format!(
        "cd '{}' && {} --resume {}",
        sh_quote(dir),
        binary,
        session_id
    )
}

pub fn resolve(kind: &TerminalKind) -> TerminalKind {
    if *kind != TerminalKind::Auto {
        return *kind;
    }
    for (cmd, tk) in [
        ("alacritty", TerminalKind::Alacritty),
        ("kitty", TerminalKind::Kitty),
    ] {
        if which(cmd) {
            return tk;
        }
    }
    TerminalKind::Terminal
}

fn which(cmd: &str) -> bool {
    std::process::Command::new("sh")
        .args(["-lc", &format!("command -v {cmd} >/dev/null 2>&1")])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn command(kind: &TerminalKind, binary: &str, session_id: &str, dir: &str) -> Vec<String> {
    let sh = sh_cmd(binary, session_id, dir);
    match resolve(kind) {
        TerminalKind::Terminal => vec![
            "osascript".into(),
            "-e".into(),
            format!("tell application \"Terminal\" to do script \"{sh}\""),
        ],
        TerminalKind::Iterm => vec![
            "osascript".into(),
            "-e".into(),
            format!(
                "tell application \"iTerm\" to create window with default profile command \"{sh}\""
            ),
        ],
        TerminalKind::Alacritty => vec![
            "alacritty".into(),
            "-e".into(),
            "sh".into(),
            "-lc".into(),
            sh,
        ],
        TerminalKind::Kitty => vec!["kitty".into(), "sh".into(), "-lc".into(), sh],
        TerminalKind::Tmux => vec!["tmux".into(), "new-window".into(), sh],
        TerminalKind::Auto => unreachable!("resolve() before command()"),
    }
}

pub fn run_handoff(
    kind: &TerminalKind,
    binary: &str,
    session_id: &str,
    dir: &str,
) -> std::io::Result<()> {
    let argv = command(kind, binary, session_id, dir);
    std::process::Command::new(&argv[0])
        .args(&argv[1..])
        .spawn()
        .map(|_| ())
}

pub fn parse_terminal(s: &str) -> TerminalKind {
    match s.to_lowercase().as_str() {
        "terminal" => TerminalKind::Terminal,
        "iterm" | "iterm2" => TerminalKind::Iterm,
        "alacritty" => TerminalKind::Alacritty,
        "kitty" => TerminalKind::Kitty,
        "tmux" => TerminalKind::Tmux,
        _ => TerminalKind::Auto,
    }
}

pub fn config_path() -> std::path::PathBuf {
    // Use ~/.config (works on macOS and Linux) rather than dirs::config_dir(),
    // which on macOS is ~/Library/Application Support.
    dirs::home_dir()
        .unwrap_or_else(|| Path::new(".").to_path_buf())
        .join(".config")
        .join("agent-control-tower")
        .join("config.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sh_quote_escapes_single_quotes() {
        assert_eq!(sh_quote("a'b"), "a'\"'\"'b");
    }

    #[test]
    fn alacritty_command_shape() {
        let argv = command(&TerminalKind::Alacritty, "claude", "abc", "/work/my dir");
        assert_eq!(argv[0], "alacritty");
        assert!(argv.iter().any(|a| a.contains("--resume abc")));
        assert!(argv.iter().any(|a| a.contains("/work/my dir")));
    }

    #[test]
    fn tmux_command_shape() {
        let argv = command(&TerminalKind::Tmux, "claude", "abc", "/work/x");
        assert_eq!(argv[0], "tmux");
        assert_eq!(argv[1], "new-window");
        assert!(argv[2].contains("claude --resume abc"));
    }
}
