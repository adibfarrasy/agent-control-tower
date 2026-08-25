#![allow(dead_code)]

use ratatui::style::{Modifier, Style};
use ratatui::text::Line;

use crate::model::event::{Event, SessionId, StoredEvent, SubagentState};
use crate::model::session::EventExt;

use super::theme::Palette;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamTone {
    Prompt,
    Agent,
    Subagent,
    Tool,
    Spawn,
    Done,
    Failed,
    Error,
    Review,
    Result,
    Meta,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamLine {
    pub text: String,
    pub tone: StreamTone,
}

fn sanitize(text: &str) -> String {
    text.replace("[tower:waiting]", "").trim().to_string()
}

pub fn stream_lines(
    events: &[StoredEvent],
    session: &SessionId,
    branch: Option<&str>,
) -> Vec<StreamLine> {
    let mut out = Vec::new();
    for stored in events {
        if stored.event.session() != *session {
            continue;
        }
        if let Some(b) = branch {
            let keep = match &stored.event {
                Event::Agent {
                    subagent: Some(s), ..
                } => s == b,
                Event::SubagentStart { subagent, .. } => subagent == b,
                Event::SubagentEnd { subagent, .. } => subagent == b,
                _ => false,
            };
            if !keep {
                continue;
            }
        }
        let line = match &stored.event {
            Event::SessionCreated { dir, .. } => StreamLine {
                text: format!("session in {dir}"),
                tone: StreamTone::Meta,
            },
            Event::User { text, .. } => StreamLine {
                text: format!("you: {}", sanitize(text)),
                tone: StreamTone::Prompt,
            },
            Event::Agent {
                text,
                subagent: None,
                ..
            } => StreamLine {
                text: sanitize(text),
                tone: StreamTone::Agent,
            },
            Event::Agent {
                text,
                subagent: Some(_),
                ..
            } => StreamLine {
                text: format!("└ {}", sanitize(text)),
                tone: StreamTone::Subagent,
            },
            Event::Tool { kind, detail, .. } => StreamLine {
                text: match detail {
                    Some(d) if !d.is_empty() => format!("⚙ {kind} {d}"),
                    _ => format!("⚙ {kind}"),
                },
                tone: StreamTone::Tool,
            },
            Event::SubagentStart { agent_type, .. } => StreamLine {
                text: format!("spawn {agent_type}"),
                tone: StreamTone::Spawn,
            },
            Event::SubagentEnd {
                state: SubagentState::Merged,
                summary,
                ..
            } => StreamLine {
                text: format!("done: {}", sanitize(summary)),
                tone: StreamTone::Done,
            },
            Event::SubagentEnd {
                state: SubagentState::Failed,
                summary,
                ..
            } => StreamLine {
                text: format!("failed: {}", sanitize(summary)),
                tone: StreamTone::Failed,
            },
            Event::Permission { action, tool, .. } => StreamLine {
                text: match tool {
                    Some(t) => format!("⚠ needs review: [{t}] {}", sanitize(action)),
                    None => format!("⚠ needs review: {}", sanitize(action)),
                },
                tone: StreamTone::Review,
            },
            Event::Resolution { outcome, .. } => StreamLine {
                text: format!("decision: {outcome:?}"),
                tone: StreamTone::Meta,
            },
            Event::SessionRenamed { name, .. } => StreamLine {
                text: format!("renamed: {name}"),
                tone: StreamTone::Meta,
            },
            Event::Bookmark { .. } | Event::Unbookmark { .. } => StreamLine {
                text: "bookmark changed".into(),
                tone: StreamTone::Meta,
            },
            Event::SessionArchived { .. } | Event::SessionUnarchived { .. } => StreamLine {
                text: "archived".into(),
                tone: StreamTone::Meta,
            },
            Event::Result { text, .. } => StreamLine {
                text: format!("✓ {}", sanitize(text)),
                tone: StreamTone::Result,
            },
            Event::Error { text, .. } => StreamLine {
                text: format!("✗ {}", sanitize(text)),
                tone: StreamTone::Error,
            },
            _ => StreamLine {
                text: "•".to_string(),
                tone: StreamTone::Meta,
            },
        };
        out.push(line);
    }
    out
}

pub fn line_for(line: &StreamLine, pal: &Palette) -> Vec<Line<'static>> {
    let style = match line.tone {
        StreamTone::Prompt => Style::default().fg(pal.accent).add_modifier(Modifier::BOLD),
        StreamTone::Agent => Style::default(),
        StreamTone::Subagent => Style::default().fg(pal.dim),
        StreamTone::Tool => Style::default().fg(pal.dim),
        StreamTone::Spawn => Style::default().fg(pal.accent),
        StreamTone::Done => Style::default().fg(pal.ok),
        StreamTone::Failed => Style::default().fg(pal.failed),
        StreamTone::Error => Style::default().fg(pal.failed),
        StreamTone::Review => Style::default().fg(pal.danger),
        StreamTone::Result => Style::default().fg(pal.ok),
        StreamTone::Meta => Style::default().fg(pal.dim),
    };
    // The agent's text carries real newlines (e.g. a list of options); a single
    // ratatui Line drops them, so split into one Line per line.
    line.text
        .split('\n')
        .map(|part| Line::styled(part.to_string(), style))
        .collect()
}

/// Pre-wrap the stream into concrete rows at `width` cells using word wrapping
/// (matching what ratatui's Paragraph does), so the row count and scrollbar are
/// exact and the bottom anchor shows the newest message in full. Long tool
/// details (Bash/Write) collapse to 10 lines with an expand marker unless
/// `expand_details` is set.
pub fn wrapped_lines(
    stream: &[StreamLine],
    pal: &Palette,
    width: usize,
    expand_details: bool,
) -> Vec<Line<'static>> {
    let width = width.max(1);
    let mut out = Vec::new();
    for sl in stream {
        let mut logical = line_for(sl, pal);
        if sl.tone == StreamTone::Tool && logical.len() > 10 && !expand_details {
            let total = logical.len();
            logical.truncate(10);
            logical.push(Line::styled(
                format!("… (+{} more lines)", total - 10),
                Style::default().fg(pal.dim),
            ));
        }
        for line in logical {
            let style = line.style;
            let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
            if text.trim().is_empty() {
                out.push(Line::styled(String::new(), style));
                continue;
            }
            let mut cur = String::new();
            for word in text.split_whitespace() {
                if !cur.is_empty() && cur.chars().count() + 1 + word.chars().count() > width {
                    out.push(Line::styled(std::mem::take(&mut cur), style));
                }
                if !cur.is_empty() {
                    cur.push(' ');
                }
                cur.push_str(word);
                while cur.chars().count() > width {
                    let head: String = cur.chars().take(width).collect();
                    let tail: String = cur.chars().skip(width).collect();
                    out.push(Line::styled(head, style));
                    cur = tail;
                }
            }
            out.push(Line::styled(cur, style));
        }
    }
    if out.is_empty() {
        out.push(Line::styled(String::new(), Style::default()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::event::{Event, StoredEvent, SubagentState, Timestamp};

    fn ev(id: u64, event: Event) -> StoredEvent {
        StoredEvent { id, event }
    }

    #[test]
    fn stream_orders_and_tags() {
        let events = vec![
            ev(
                1,
                Event::SessionCreated {
                    session: "s1".into(),
                    name: "a".into(),
                    dir: "/d".into(),
                    ts: 1,
                },
            ),
            ev(
                2,
                Event::User {
                    session: "s1".into(),
                    text: "hi".into(),
                    ts: 2,
                },
            ),
            ev(
                3,
                Event::SubagentStart {
                    session: "s1".into(),
                    subagent: "t1".into(),
                    parent: None,
                    agent_type: "general-purpose".into(),
                    ts: 3,
                },
            ),
            ev(
                4,
                Event::SubagentEnd {
                    session: "s1".into(),
                    subagent: "t1".into(),
                    summary: "done".into(),
                    state: SubagentState::Merged,
                    ts: 4,
                },
            ),
        ];
        let lines = stream_lines(&events, &"s1".into(), None);
        assert_eq!(lines.len(), 4);
        assert!(matches!(lines[0].tone, StreamTone::Meta));
        assert!(matches!(lines[1].tone, StreamTone::Prompt));
        assert!(matches!(lines[2].tone, StreamTone::Spawn));
        assert!(matches!(lines[3].tone, StreamTone::Done));
    }

    #[test]
    fn filters_other_sessions() {
        let events = vec![
            ev(
                1,
                Event::User {
                    session: "s1".into(),
                    text: "hi".into(),
                    ts: 1,
                },
            ),
            ev(
                2,
                Event::User {
                    session: "s2".into(),
                    text: "other".into(),
                    ts: 2,
                },
            ),
        ];
        let lines = stream_lines(&events, &"s1".into(), None);
        assert_eq!(lines.len(), 1);
    }

    #[test]
    fn line_for_splits_embedded_newlines() {
        let l = StreamLine {
            text: "A) CLI shell\nB) parse file format\nC) full engine".into(),
            tone: StreamTone::Agent,
        };
        let lines = line_for(&l, &super::super::theme::palette());
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[1].spans[0].content, "B) parse file format");
    }
}
