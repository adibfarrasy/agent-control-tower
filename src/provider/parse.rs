use std::collections::HashSet;
use std::fmt;

use serde_json::Value;

use crate::model::event::{Event, Risk, SessionId, Timestamp};

// Protocol markers injected via --append-system-prompt. When the agent ends a
// turn waiting for the user's decision, its final message carries this marker
// so we can surface a card without parsing claude's own status fields.
pub const WAITING_MARKER: &str = "[tower:waiting]";
pub const TITLE_MARKER: &str = "[tower:title]";

#[derive(Debug)]
#[allow(dead_code)]
pub enum ParsedLine {
    Init {
        session_id: SessionId,
        cwd: String,
    },
    Events(Vec<Event>),
    ToolResult {
        id: String,
        summary: String,
        failed: bool,
    },
    Ignored,
}

#[derive(Debug)]
#[allow(dead_code)]
pub enum ParseError {
    Json(String),
    Missing(String),
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Json(e) => write!(f, "invalid json: {e}"),
            ParseError::Missing(m) => write!(f, "missing field: {m}"),
        }
    }
}

impl std::error::Error for ParseError {}

#[allow(dead_code)]
fn as_str(value: Option<&Value>) -> Option<String> {
    value.and_then(|v| v.as_str()).map(|s| s.to_string())
}

#[allow(dead_code)]
fn text_from_content(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(blocks) => blocks
            .iter()
            .filter_map(|b| {
                if b.get("type").and_then(|t| t.as_str()) == Some("text") {
                    b.get("text").and_then(|t| t.as_str())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
            .join(" "),
        _ => String::new(),
    }
}

#[allow(dead_code)]
fn risk_for_tool(tool_name: Option<&str>) -> Risk {
    if tool_name == Some("Bash") {
        Risk::High
    } else {
        Risk::Low
    }
}

/// Extract the tool's input so the stream shows what the agent actually did:
/// the full Bash command, and for writes the file path plus its full content.
fn tool_detail(name: &str, input: Option<&Value>) -> Option<String> {
    let input = input?;
    let s: Option<String> = match name {
        "Bash" => input
            .get("command")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        "Write" | "Edit" | "NotebookEdit" => {
            let path = input
                .get("file_path")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let content = input.get("content").and_then(|v| v.as_str()).unwrap_or("");
            if content.is_empty() {
                Some(path.to_string())
            } else {
                Some(format!("{path}\n{content}"))
            }
        }
        "Read" => {
            let fp = input
                .get("file_path")
                .and_then(|v| v.as_str())
                .or_else(|| input.get("path").and_then(|v| v.as_str()));
            let offset = input.get("offset").and_then(|v| v.as_u64());
            let limit = input.get("limit").and_then(|v| v.as_u64());
            match (fp, offset, limit) {
                (Some(p), Some(o), Some(l)) => Some(format!("{p} (lines {}–{})", o, o + l)),
                (Some(p), _, _) => Some(p.to_string()),
                (None, _, _) => None,
            }
        }
        "Grep" | "Glob" | "LS" => input
            .get("path")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        _ => None,
    };
    s.map(|s| s.trim().to_string())
}

fn strip_waiting_marker(text: &str) -> Option<String> {
    let idx = text.find(WAITING_MARKER)?;
    // Prefer the question after the marker; fall back to the whole text
    // minus the marker.
    let after = text[idx + WAITING_MARKER.len()..].trim();
    let cleaned = if after.is_empty() {
        text.replace(WAITING_MARKER, "").trim().to_string()
    } else {
        after.to_string()
    };
    Some(if cleaned.is_empty() {
        "waiting for your input".to_string()
    } else {
        cleaned
    })
}

/// Detect `[tower:title] <title>` and return the title plus the message with
/// the marker line removed.
fn strip_title_marker(text: &str) -> Option<(String, String)> {
    for line in text.lines() {
        let l = line.trim();
        if let Some(t) = l.strip_prefix(TITLE_MARKER) {
            let title = t.trim().to_string();
            if title.is_empty() {
                continue;
            }
            let cleaned = text
                .lines()
                .filter(|x| x.trim() != l)
                .collect::<Vec<_>>()
                .join("\n")
                .trim()
                .to_string();
            return Some((title, cleaned));
        }
    }
    None
}

#[allow(dead_code)]
pub fn parse_line(
    line: &str,
    now: Timestamp,
    spawned: &HashSet<String>,
) -> Result<ParsedLine, ParseError> {
    let value: Value = serde_json::from_str(line).map_err(|e| ParseError::Json(e.to_string()))?;
    let obj = value
        .as_object()
        .ok_or_else(|| ParseError::Missing("object".to_string()))?;

    let kind = obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
    match kind {
        "system" => {
            let subtype = obj.get("subtype").and_then(|v| v.as_str()).unwrap_or("");
            if subtype == "init" {
                let session_id = as_str(obj.get("session_id"))
                    .ok_or_else(|| ParseError::Missing("session_id".to_string()))?;
                let cwd = as_str(obj.get("cwd")).unwrap_or_default();
                Ok(ParsedLine::Init { session_id, cwd })
            } else {
                Ok(ParsedLine::Ignored)
            }
        }
        "assistant" | "user" => {
            let message = obj.get("message").and_then(|v| v.as_object());
            let parent_id = message
                .and_then(|m| m.get("parent_tool_use_id").and_then(|v| v.as_str()))
                .or_else(|| obj.get("parent_tool_use_id").and_then(|v| v.as_str()))
                .map(|s| s.to_string());
            let content = message.and_then(|m| m.get("content"));
            let mut events = Vec::new();
            if let Some(Value::Array(blocks)) = content {
                for block in blocks {
                    let Some(bt) = block.get("type").and_then(|v| v.as_str()) else {
                        continue;
                    };
                    match bt {
                        "text" => {
                            // User-role text is claude-internal chatter (skill
                            // output, forwarded subagent turns). The tower emits
                            // its own User events for the user's real prompts.
                            if kind != "assistant" {
                                continue;
                            }
                            let text = block.get("text").and_then(|v| v.as_str()).unwrap_or("");
                            if let Some(question) = strip_waiting_marker(text) {
                                events.push(Event::Permission {
                                    session: String::new(),
                                    id: format!("perm-{now}"),
                                    action: question,
                                    tool: None,
                                    risk: Risk::Low,
                                    ts: now,
                                });
                            } else if let Some((title, cleaned)) = strip_title_marker(text) {
                                if !cleaned.is_empty() {
                                    events.push(Event::Agent {
                                        session: String::new(),
                                        text: cleaned,
                                        subagent: parent_id.clone(),
                                        ts: now,
                                    });
                                }
                                events.push(Event::SessionRenamed {
                                    session: String::new(),
                                    name: title,
                                    ts: now,
                                });
                            } else {
                                events.push(Event::Agent {
                                    session: String::new(),
                                    text: text.to_string(),
                                    subagent: parent_id.clone(),
                                    ts: now,
                                });
                            }
                        }
                        "tool_use" => {
                            let name = block.get("name").and_then(|v| v.as_str()).unwrap_or("");
                            let id = as_str(block.get("id"))
                                .ok_or_else(|| ParseError::Missing("tool_use id".to_string()))?;
                            if name == "Agent" || name == "Task" {
                                let desc =
                                    as_str(block.get("input").and_then(|i| i.get("description")));
                                let sub_type =
                                    as_str(block.get("input").and_then(|i| i.get("subagent_type")));
                                let agent_type =
                                    desc.or(sub_type).unwrap_or_else(|| name.to_string());
                                events.push(Event::SubagentStart {
                                    session: String::new(),
                                    subagent: id,
                                    parent: parent_id.clone(),
                                    agent_type,
                                    ts: now,
                                });
                            } else {
                                events.push(Event::Tool {
                                    session: String::new(),
                                    kind: name.to_string(),
                                    detail: tool_detail(name, block.get("input")),
                                    ts: now,
                                });
                            }
                        }
                        "tool_result" => {
                            let id = as_str(block.get("tool_use_id"))
                                .ok_or_else(|| ParseError::Missing("tool_result id".to_string()))?;
                            if !spawned.contains(&id) {
                                return Ok(ParsedLine::Ignored);
                            }
                            let summary = block
                                .get("content")
                                .map(text_from_content)
                                .unwrap_or_default();
                            let failed = block
                                .get("is_error")
                                .and_then(|v| v.as_bool())
                                .unwrap_or(false);
                            return Ok(ParsedLine::ToolResult {
                                id,
                                summary,
                                failed,
                            });
                        }
                        _ => {}
                    }
                }
            }
            if events.is_empty() {
                Ok(ParsedLine::Ignored)
            } else {
                Ok(ParsedLine::Events(events))
            }
        }
        "permission_request" => {
            let action = as_str(obj.get("description"))
                .or_else(|| as_str(obj.get("tool_name")))
                .unwrap_or_else(|| "action needed".to_string());
            let tool_name = as_str(obj.get("tool_name"));
            Ok(ParsedLine::Events(vec![Event::Permission {
                session: String::new(),
                id: format!("perm-{now}"),
                action,
                tool: tool_name.clone(),
                risk: risk_for_tool(tool_name.as_deref()),
                ts: now,
            }]))
        }
        "result" => {
            let text = as_str(obj.get("result")).unwrap_or_default();
            let subtype = as_str(obj.get("subtype")).unwrap_or_default();
            if subtype == "success" {
                Ok(ParsedLine::Events(vec![Event::Result {
                    session: String::new(),
                    text,
                    ts: now,
                }]))
            } else {
                Ok(ParsedLine::Events(vec![Event::Error {
                    session: String::new(),
                    text,
                    ts: now,
                }]))
            }
        }
        "error" => {
            let text = as_str(obj.get("message")).unwrap_or_else(|| "error".to_string());
            Ok(ParsedLine::Events(vec![Event::Error {
                session: String::new(),
                text,
                ts: now,
            }]))
        }
        _ => Ok(ParsedLine::Ignored),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::event::{Event, Risk};
    use std::collections::HashSet;

    const INIT: &str = r#"{"type":"system","subtype":"init","session_id":"abc-123","cwd":"/work/repo","model":"claude-sonnet-4-5"}"#;
    const MAIN_TEXT: &str = r#"{"type":"assistant","message":{"id":"msg1","parent_tool_use_id":null,"content":[{"type":"text","text":"I will review the deploy plan."}]}}"#;
    const SPAWN: &str = r#"{"type":"assistant","message":{"id":"msg2","parent_tool_use_id":null,"content":[{"type":"tool_use","id":"toolu_01A","name":"Agent","input":{"subagent_type":"general-purpose","prompt":"Audit auth"}}]}}"#;
    const SUB_TEXT: &str = r#"{"type":"assistant","message":{"id":"msg3","parent_tool_use_id":"toolu_01A","content":[{"type":"text","text":"Checking routes."}]}}"#;
    const SUB_RESULT: &str = r#"{"type":"user","message":{"id":"msg4","parent_tool_use_id":"toolu_01A","content":[{"type":"tool_result","tool_use_id":"toolu_01A","content":[{"type":"text","text":"Audit complete: no issues."}]}]}}"#;
    const PERM: &str =
        r#"{"type":"permission_request","description":"Run npm test","tool_name":"Bash"}"#;
    const RESULT: &str =
        r#"{"type":"result","subtype":"success","result":"Done.","session_id":"abc-123"}"#;

    fn spawned() -> HashSet<String> {
        HashSet::from(["toolu_01A".to_string()])
    }

    #[test]
    fn parses_init() {
        let parsed = parse_line(INIT, 1000, &HashSet::new()).unwrap();
        match parsed {
            ParsedLine::Init { session_id, cwd } => {
                assert_eq!(session_id, "abc-123");
                assert_eq!(cwd, "/work/repo");
            }
            other => panic!("expected Init, got {other:?}"),
        }
    }

    #[test]
    fn parses_main_text_and_subagent_text() {
        let parsed = parse_line(MAIN_TEXT, 1000, &HashSet::new()).unwrap();
        let ParsedLine::Events(events) = parsed else {
            panic!("expected events")
        };
        assert_eq!(events.len(), 1);
        let Event::Agent {
            session, subagent, ..
        } = &events[0]
        else {
            panic!("expected agent event")
        };
        // Session id is empty here; the tailer stamps it once Init resolves.
        assert_eq!(session, "");
        assert_eq!(*subagent, None);

        let parsed = parse_line(SUB_TEXT, 1000, &spawned()).unwrap();
        let ParsedLine::Events(events) = parsed else {
            panic!("expected events")
        };
        let Event::Agent { subagent, text, .. } = &events[0] else {
            panic!("expected agent")
        };
        assert_eq!(subagent.as_deref(), Some("toolu_01A"));
        assert_eq!(text, "Checking routes.");
    }

    #[test]
    fn parses_spawn_and_closes_with_result() {
        let parsed = parse_line(SPAWN, 1000, &HashSet::new()).unwrap();
        let ParsedLine::Events(events) = parsed else {
            panic!("expected events")
        };
        let Event::SubagentStart {
            subagent,
            agent_type,
            ..
        } = &events[0]
        else {
            panic!("expected SubagentStart")
        };
        assert_eq!(subagent, "toolu_01A");
        assert_eq!(agent_type, "general-purpose");

        let parsed = parse_line(SUB_RESULT, 1000, &spawned()).unwrap();
        match parsed {
            ParsedLine::ToolResult {
                id,
                summary,
                failed,
            } => {
                assert_eq!(id, "toolu_01A");
                assert_eq!(summary, "Audit complete: no issues.");
                assert!(!failed);
            }
            other => panic!("expected ToolResult, got {other:?}"),
        }

        let parsed = parse_line(SUB_RESULT, 1000, &HashSet::new()).unwrap();
        assert!(matches!(parsed, ParsedLine::Ignored));
    }

    #[test]
    fn parses_permission_and_result() {
        let parsed = parse_line(PERM, 1000, &HashSet::new()).unwrap();
        let ParsedLine::Events(events) = parsed else {
            panic!("expected events")
        };
        let Event::Permission { risk, .. } = &events[0] else {
            panic!("expected permission")
        };
        assert_eq!(*risk, Risk::High);

        let parsed = parse_line(RESULT, 1000, &HashSet::new()).unwrap();
        let ParsedLine::Events(events) = parsed else {
            panic!("expected events")
        };
        assert!(matches!(events[0], Event::Result { .. }));
    }

    #[test]
    fn unknown_types_are_ignored() {
        let parsed = parse_line(r#"{"type":"unknown_thang"}"#, 1000, &HashSet::new()).unwrap();
        assert!(matches!(parsed, ParsedLine::Ignored));
    }

    #[test]
    fn waiting_marker_produces_permission_card() {
        let line = r#"{"type":"assistant","message":{"id":"m9","parent_tool_use_id":null,"content":[{"type":"text","text":"[tower:waiting] Which goal drives this, A or B?"}]}}"#;
        let parsed = parse_line(line, 1000, &HashSet::new()).unwrap();
        let ParsedLine::Events(events) = parsed else {
            panic!("expected events")
        };
        assert_eq!(events.len(), 1);
        let Event::Permission { action, .. } = &events[0] else {
            panic!("expected permission")
        };
        assert_eq!(action, "Which goal drives this, A or B?");
    }

    #[test]
    fn embedded_marker_is_stripped_not_surfaced() {
        let line = r#"{"type":"assistant","message":{"id":"m11","parent_tool_use_id":null,"content":[{"type":"text","text":"Which?[tower:waiting] Goal of clone — learn protocol internals?"}]}}"#;
        let parsed = parse_line(line, 1000, &HashSet::new()).unwrap();
        let ParsedLine::Events(events) = parsed else {
            panic!("expected events")
        };
        // Only the permission card is emitted — never raw text with the marker.
        assert_eq!(events.len(), 1);
        let Event::Permission { action, .. } = &events[0] else {
            panic!("expected permission")
        };
        assert!(!action.contains("[tower:waiting]"));
        assert!(action.contains("Goal of clone"));
    }

    #[test]
    fn title_marker_renames_session_and_strips_line() {
        let line = r#"{"type":"assistant","message":{"id":"m12","parent_tool_use_id":null,"content":[{"type":"text","text":"[tower:title] Kafka-compatible broker\nLet's build a broker."}]}}"#;
        let parsed = parse_line(line, 1000, &HashSet::new()).unwrap();
        let ParsedLine::Events(events) = parsed else {
            panic!("expected events")
        };
        assert_eq!(events.len(), 2);
        let Event::Agent { text, .. } = &events[0] else {
            panic!("expected agent")
        };
        assert!(!text.contains("[tower:title]"));
        assert!(text.contains("Let's build a broker."));
        let Event::SessionRenamed { name, .. } = &events[1] else {
            panic!("expected SessionRenamed")
        };
        assert_eq!(name, "Kafka-compatible broker");
    }

    #[test]
    fn user_role_text_is_not_surfaced() {
        let line = r#"{"type":"user","message":{"id":"m10","parent_tool_use_id":null,"content":[{"type":"text","text":"Base directory for this skill: /x"}]}}"#;
        let parsed = parse_line(line, 1000, &HashSet::new()).unwrap();
        assert!(
            matches!(parsed, ParsedLine::Ignored),
            "user text must not surface"
        );
    }

    #[test]
    fn bash_tool_carries_command_detail() {
        let line = r#"{"type":"assistant","message":{"id":"m13","parent_tool_use_id":null,"content":[{"type":"tool_use","id":"toolu_b","name":"Bash","input":{"command":"cargo add rusqlite --features bundled"}}]}}"#;
        let parsed = parse_line(line, 1000, &HashSet::new()).unwrap();
        let ParsedLine::Events(events) = parsed else {
            panic!("expected events")
        };
        let Event::Tool { kind, detail, .. } = &events[0] else {
            panic!("expected tool")
        };
        assert_eq!(kind, "Bash");
        assert_eq!(
            detail.as_deref(),
            Some("cargo add rusqlite --features bundled")
        );
    }

    #[test]
    fn write_tool_shows_full_content() {
        let line = r#"{"type":"assistant","message":{"id":"m14","parent_tool_use_id":null,"content":[{"type":"tool_use","id":"toolu_w","name":"Write","input":{"file_path":"src/main.rs","content":"fn main() {\n    println!(\"hi\");\n}"}}]}}"#;
        let parsed = parse_line(line, 1000, &HashSet::new()).unwrap();
        let ParsedLine::Events(events) = parsed else {
            panic!("expected events")
        };
        let Event::Tool { detail, .. } = &events[0] else {
            panic!("expected tool")
        };
        let d = detail.as_deref().unwrap_or("");
        assert!(d.starts_with("src/main.rs"));
        assert!(d.contains("fn main()"));
        assert!(d.contains("println"), "full content expected, got {d}");
    }
}
