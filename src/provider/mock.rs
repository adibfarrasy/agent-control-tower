use std::path::PathBuf;

use crate::model::event::SessionId;

use super::{Provider, ProviderError, SessionHandle};

#[allow(dead_code)]
pub struct MockProvider;

impl Provider for MockProvider {
    fn spawn_session(&mut self, prompt: &str, _dir: &str) -> Result<SessionHandle, ProviderError> {
        Ok(SessionHandle {
            file: PathBuf::new(),
            pid: None,
            name: prompt.chars().take(28).collect(),
            dir: String::new(),
        })
    }

    fn follow_up(
        &mut self,
        _session_id: &SessionId,
        _prompt: &str,
        _dir: &str,
    ) -> Result<SessionHandle, ProviderError> {
        Ok(SessionHandle {
            file: PathBuf::new(),
            pid: None,
            name: String::new(),
            dir: String::new(),
        })
    }

    fn kill(&mut self, _session_id: &SessionId) -> Result<(), ProviderError> {
        Ok(())
    }

    fn display_name(&self) -> &'static str {
        "mock"
    }
}
