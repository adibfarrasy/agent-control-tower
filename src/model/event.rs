use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

#[allow(dead_code)]
pub type SessionId = String;
#[allow(dead_code)]
pub type Timestamp = u64;

#[allow(dead_code)]
pub fn now_ms() -> Timestamp {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock before epoch")
        .as_millis() as u64
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Risk {
    Low,
    Medium,
    High,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SubagentState {
    Running,
    Merged,
    Failed,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ResolutionOutcome {
    Approved,
    Instructed,
    Denied,
    Snoozed,
}

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Event {
    SessionCreated {
        session: SessionId,
        name: String,
        dir: String,
        ts: Timestamp,
    },
    SessionRenamed {
        session: SessionId,
        name: String,
        ts: Timestamp,
    },
    User {
        session: SessionId,
        text: String,
        ts: Timestamp,
    },
    Agent {
        session: SessionId,
        text: String,
        subagent: Option<String>,
        ts: Timestamp,
    },
    Tool {
        session: SessionId,
        kind: String,
        detail: Option<String>,
        ts: Timestamp,
    },
    Permission {
        session: SessionId,
        id: String,
        action: String,
        tool: Option<String>,
        risk: Risk,
        ts: Timestamp,
    },
    Resolution {
        session: SessionId,
        permission: String,
        outcome: ResolutionOutcome,
        ts: Timestamp,
    },
    Result {
        session: SessionId,
        text: String,
        ts: Timestamp,
    },
    Error {
        session: SessionId,
        text: String,
        ts: Timestamp,
    },
    Bookmark {
        session: SessionId,
        ts: Timestamp,
    },
    Unbookmark {
        session: SessionId,
        ts: Timestamp,
    },
    SessionArchived {
        session: SessionId,
        ts: Timestamp,
    },
    SessionUnarchived {
        session: SessionId,
        ts: Timestamp,
    },
    SubagentStart {
        session: SessionId,
        subagent: String,
        parent: Option<String>,
        agent_type: String,
        ts: Timestamp,
    },
    SubagentEnd {
        session: SessionId,
        subagent: String,
        summary: String,
        state: SubagentState,
        ts: Timestamp,
    },
}

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredEvent {
    pub id: u64,
    pub event: Event,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_roundtrips_through_json() {
        let e = Event::SubagentStart {
            session: "s1".into(),
            subagent: "toolu_x".into(),
            parent: None,
            agent_type: "general-purpose".into(),
            ts: 1000,
        };
        let json = serde_json::to_string(&e).unwrap();
        let back: Event = serde_json::from_str(&json).unwrap();
        assert_eq!(e, back);
    }

    #[test]
    fn risk_serializes_lowercase() {
        assert_eq!(serde_json::to_string(&Risk::High).unwrap(), "\"high\"");
    }
}
