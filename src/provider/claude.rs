use std::fs::{File, OpenOptions};
use std::path::PathBuf;
use std::process::{Command, Stdio};

use crate::model::event::now_ms;

use super::{Provider, ProviderError, SessionHandle};

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct ClaudeProvider {
    pub binary: String,
    pub out_dir: PathBuf,
    pub permission_mode: String,
    pub allowed_tools: Vec<String>,
}

impl ClaudeProvider {
    #[allow(dead_code)]
    pub fn new(
        binary: String,
        out_dir: PathBuf,
        permission_mode: String,
        allowed_tools: Vec<String>,
    ) -> Self {
        Self {
            binary,
            out_dir,
            permission_mode,
            allowed_tools,
        }
    }
}

#[allow(dead_code)]
pub const PROTOCOL: &str = "At the start of your FIRST message, output a line: [tower:title] <a concise title for this task, under 40 characters>. When you end a turn because you are waiting for the user to answer a question or make a decision, make your final message end with exactly one line: [tower:waiting] <the one-line question>. Nothing after that line. When you spawn a subagent with the Agent/Task tool, set its description to a short label of 15 characters or fewer in the form 'verb noun' (e.g. scaffold crate, run tests) — the tower displays this label for the subagent's lane.";

#[allow(dead_code)]
pub fn stream_argv(
    binary: &str,
    prompt: Option<&str>,
    session_id: Option<&str>,
    resume: bool,
    permission_mode: &str,
    allowed_tools: &[String],
) -> Vec<String> {
    let mut argv = vec![binary.to_string(), "-p".to_string()];
    if let Some(p) = prompt {
        argv.push(p.to_string());
    }
    if resume && let Some(sid) = session_id {
        argv.push("--resume".to_string());
        argv.push(sid.to_string());
    }
    argv.extend([
        "--output-format".to_string(),
        "stream-json".to_string(),
        "--verbose".to_string(),
        "--forward-subagent-text".to_string(),
        "--append-system-prompt".to_string(),
        PROTOCOL.to_string(),
        // Headless runs can't prompt for approval; pre-authorize per config.
        "--permission-mode".to_string(),
        permission_mode.to_string(),
    ]);
    for tool in allowed_tools {
        argv.push("--allowedTools".to_string());
        argv.push(tool.clone());
    }
    argv
}

fn spawn_stream(
    dir: &std::path::Path,
    out_file: &std::path::Path,
    argv: Vec<String>,
) -> Result<u32, ProviderError> {
    let stdout = File::create(out_file)?;
    let stderr = File::create(out_file.with_extension("err"))?;
    let child = Command::new(&argv[0])
        .args(&argv[1..])
        .current_dir(dir)
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr))
        .spawn()
        .map_err(|e| ProviderError::Spawn(e.to_string()))?;
    let pid = child.id();
    std::fs::write(out_file.with_extension("pid"), pid.to_string())?;
    Ok(pid)
}

impl Provider for ClaudeProvider {
    fn spawn_session(&mut self, prompt: &str, dir: &str) -> Result<SessionHandle, ProviderError> {
        let file = self.out_dir.join(format!("pending-{}.ndjson", now_ms()));
        let argv = stream_argv(
            &self.binary,
            Some(prompt),
            None,
            false,
            &self.permission_mode,
            &self.allowed_tools,
        );
        let pid = spawn_stream(std::path::Path::new(dir), &file, argv)?;
        Ok(SessionHandle {
            file,
            pid: Some(pid),
            name: prompt.chars().take(28).collect(),
            dir: dir.to_string(),
        })
    }

    fn follow_up(
        &mut self,
        session_id: &crate::model::event::SessionId,
        prompt: &str,
        dir: &str,
    ) -> Result<SessionHandle, ProviderError> {
        let file = self.out_dir.join(format!("{session_id}.ndjson"));
        let argv = stream_argv(
            &self.binary,
            Some(prompt),
            Some(session_id),
            true,
            &self.permission_mode,
            &self.allowed_tools,
        );
        let out = OpenOptions::new().create(true).append(true).open(&file)?;
        let stderr = OpenOptions::new()
            .create(true)
            .append(true)
            .open(file.with_extension("err"))?;
        let child = Command::new(&argv[0])
            .args(&argv[1..])
            .current_dir(dir)
            .stdout(Stdio::from(out))
            .stderr(Stdio::from(stderr))
            .spawn()
            .map_err(|e| ProviderError::Spawn(e.to_string()))?;
        let pid = child.id();
        std::fs::write(file.with_extension("pid"), pid.to_string())?;
        Ok(SessionHandle {
            file,
            pid: Some(pid),
            name: prompt.chars().take(28).collect(),
            dir: dir.to_string(),
        })
    }

    fn kill(&mut self, session_id: &crate::model::event::SessionId) -> Result<(), ProviderError> {
        let pid_file = self.out_dir.join(format!("{session_id}.pid"));
        let pid = std::fs::read_to_string(&pid_file)
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok());
        if let Some(pid) = pid
            && super::pid_alive(pid)
        {
            let _ = Command::new("kill")
                .args(["-9", &pid.to_string()])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        Ok(())
    }

    fn display_name(&self) -> &'static str {
        "claude"
    }

    fn set_allowed_tools(&mut self, tools: Vec<String>) {
        self.allowed_tools = tools;
    }

    fn set_permission_mode(&mut self, mode: String) {
        self.permission_mode = mode;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream_argv_builds_spawn_command() {
        let argv = stream_argv(
            "claude",
            Some("fix the bug"),
            None,
            false,
            "acceptEdits",
            &[],
        );
        assert_eq!(argv[0], "claude");
        assert!(argv.contains(&"--forward-subagent-text".to_string()));
        assert!(argv.contains(&"fix the bug".to_string()));
        assert!(!argv.iter().any(|a| a == "--resume"));
        // Working directory is set via Command::current_dir, never a CLI flag.
        assert!(!argv.iter().any(|a| a == "--cwd"));
        // Protocol injected via --append-system-prompt.
        let idx = argv
            .iter()
            .position(|a| a == "--append-system-prompt")
            .unwrap();
        assert!(argv[idx + 1].contains("[tower:waiting]"));
        // Headless runs pre-authorize per the configured permission mode.
        assert!(
            argv.windows(2)
                .any(|w| w == ["--permission-mode", "acceptEdits"])
        );
    }

    #[test]
    fn stream_argv_builds_resume_command() {
        let argv = stream_argv(
            "claude",
            Some("continue"),
            Some("abc"),
            true,
            "acceptEdits",
            &[],
        );
        let resume_at = argv.iter().position(|a| a == "--resume").unwrap();
        assert_eq!(argv[resume_at + 1], "abc");
    }
}
