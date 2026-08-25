pub mod claude;
pub mod mock;
pub mod parse;
pub mod seed;
pub mod tailer;

pub use claude::ClaudeProvider;
pub use mock::MockProvider;

use std::fmt;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use crate::model::event::{Event, SessionId};

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct SessionHandle {
    pub file: PathBuf,
    pub pid: Option<u32>,
    pub name: String,
    pub dir: String,
}

#[derive(Debug)]
#[allow(dead_code)]
pub enum ProviderError {
    Spawn(String),
    Io(std::io::Error),
}

impl fmt::Display for ProviderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProviderError::Spawn(s) => write!(f, "spawn error: {s}"),
            ProviderError::Io(e) => write!(f, "io error: {e}"),
        }
    }
}

impl std::error::Error for ProviderError {}

impl From<std::io::Error> for ProviderError {
    fn from(e: std::io::Error) -> Self {
        ProviderError::Io(e)
    }
}

#[allow(dead_code)]
pub trait Provider: Send {
    fn spawn_session(&mut self, prompt: &str, dir: &str) -> Result<SessionHandle, ProviderError>;
    fn follow_up(
        &mut self,
        session_id: &SessionId,
        prompt: &str,
        dir: &str,
    ) -> Result<SessionHandle, ProviderError>;
    fn kill(&mut self, session_id: &SessionId) -> Result<(), ProviderError>;
    fn display_name(&self) -> &'static str;
    fn set_allowed_tools(&mut self, _tools: Vec<String>) {}
    fn set_permission_mode(&mut self, _mode: String) {}
}

#[derive(Debug)]
#[allow(dead_code)]
pub enum Ingest {
    Attached {
        session: SessionId,
        file: PathBuf,
    },
    Events {
        session: SessionId,
        events: Vec<Event>,
    },
}

#[allow(dead_code)]
pub fn pid_alive(pid: u32) -> bool {
    // kill -0 succeeds even for zombie (unreaped) processes, so also check the
    // process state. The tower never wait()s on its detached children, so
    // finished runs become zombies and must not count as "working".
    let alive = Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !alive {
        return false;
    }
    match Command::new("ps")
        .args(["-p", &pid.to_string(), "-o", "stat="])
        .output()
    {
        Ok(out) => {
            let s = String::from_utf8_lossy(&out.stdout);
            let st = s.trim_start();
            // Z = zombie (finished, unreaped); T = stopped (paused by the tower).
            !(st.starts_with('Z') || st.starts_with('T'))
        }
        Err(_) => true,
    }
}

#[allow(dead_code)]
pub fn stamp_session(mut event: Event, session: &SessionId) -> Event {
    match &mut event {
        Event::SessionCreated { session: s, .. }
        | Event::SessionRenamed { session: s, .. }
        | Event::User { session: s, .. }
        | Event::Agent { session: s, .. }
        | Event::Tool { session: s, .. }
        | Event::Permission { session: s, .. }
        | Event::Resolution { session: s, .. }
        | Event::Result { session: s, .. }
        | Event::Error { session: s, .. }
        | Event::Bookmark { session: s, .. }
        | Event::Unbookmark { session: s, .. }
        | Event::SessionArchived { session: s, .. }
        | Event::SessionUnarchived { session: s, .. }
        | Event::SubagentStart { session: s, .. }
        | Event::SubagentEnd { session: s, .. } => *s = session.clone(),
    }
    event
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::event::Event;

    #[test]
    fn pid_alive_handles_own_process() {
        let pid = std::process::id();
        assert!(pid_alive(pid));
        assert!(!pid_alive(u32::MAX));
    }

    #[test]
    fn stamp_session_sets_id() {
        let e = Event::Agent {
            session: String::new(),
            text: "x".into(),
            subagent: None,
            ts: 1,
        };
        let stamped = stamp_session(e, &"s9".to_string());
        let Event::Agent { session, .. } = stamped else {
            panic!()
        };
        assert_eq!(session, "s9");
    }
}
