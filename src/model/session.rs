use std::collections::HashMap;

use super::event::{Event, Risk, SessionId, StoredEvent, SubagentState, Timestamp};

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionKind {
    Working,
    OneOff,
    Archived,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionStatus {
    Running,
    Idle,
    Ended,
    NeedsReview,
}

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubagentSpan {
    pub id: String,
    pub parent: Option<String>,
    pub agent_type: String,
    pub state: SubagentState,
    pub start_ts: Timestamp,
    pub end_ts: Option<Timestamp>,
    pub summary: Option<String>,
}

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub id: SessionId,
    pub name: String,
    pub dir: String,
    pub kind: SessionKind,
    pub status: SessionStatus,
    pub created_at: Timestamp,
    pub last_activity: Timestamp,
}

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewCard {
    pub id: String,
    pub session: SessionId,
    pub name: String,
    pub action: String,
    pub risk: Risk,
    pub dir: String,
    pub elapsed: Timestamp,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub sessions: Vec<Session>,
    pub subagents: HashMap<SessionId, Vec<SubagentSpan>>,
    pub review_cards: Vec<ReviewCard>,
}

#[allow(dead_code)]
pub fn session_by_id<'a>(snap: &'a Snapshot, id: &SessionId) -> Option<&'a Session> {
    snap.sessions.iter().find(|s| &s.id == id)
}

#[allow(dead_code)]
pub fn elapsed_label(start: Timestamp, now: Timestamp) -> String {
    let secs = now.saturating_sub(start) / 1000;
    if secs < 60 {
        format!("{secs}s")
    } else if secs < 3600 {
        format!("{}m", secs / 60)
    } else if secs < 86_400 {
        format!("{}h", secs / 3600)
    } else {
        format!("{}d", secs / 86_400)
    }
}

#[allow(dead_code)]
pub fn project(events: &[StoredEvent], now: Timestamp) -> Snapshot {
    let mut sessions: HashMap<SessionId, Session> = HashMap::new();
    let mut subagents: HashMap<SessionId, Vec<SubagentSpan>> = HashMap::new();
    let mut permissions: Vec<&Event> = Vec::new();
    let mut resolved: Vec<String> = Vec::new();

    for stored in events {
        match &stored.event {
            Event::SessionCreated {
                session,
                name,
                dir,
                ts,
            } => {
                sessions.insert(
                    session.clone(),
                    Session {
                        id: session.clone(),
                        name: name.clone(),
                        dir: dir.clone(),
                        kind: SessionKind::OneOff,
                        status: SessionStatus::Running,
                        created_at: *ts,
                        last_activity: *ts,
                    },
                );
            }
            Event::SessionRenamed { session, name, .. } => {
                if let Some(s) = sessions.get_mut(session) {
                    s.name = name.clone();
                }
            }
            Event::Bookmark { session, .. } => {
                if let Some(s) = sessions.get_mut(session) {
                    s.kind = SessionKind::Working;
                }
            }
            Event::Unbookmark { session, .. } => {
                if let Some(s) = sessions.get_mut(session) {
                    s.kind = SessionKind::OneOff;
                }
            }
            Event::SessionArchived { session, .. } => {
                if let Some(s) = sessions.get_mut(session) {
                    s.kind = SessionKind::Archived;
                }
            }
            Event::SessionUnarchived { session, .. } => {
                if let Some(s) = sessions.get_mut(session) {
                    s.kind = SessionKind::OneOff;
                }
            }
            Event::Permission { session, .. } => {
                if let Some(s) = sessions.get_mut(session) {
                    s.status = SessionStatus::NeedsReview;
                    s.last_activity = s.last_activity.max(stored.event.ts());
                }
                permissions.push(&stored.event);
            }
            // Resolution is bookkeeping, not activity: it must not bump last_activity,
            // so it is kept out of the catch-all below.
            Event::Resolution { permission, .. } => resolved.push(permission.clone()),
            Event::Result { session, ts, .. } => {
                if let Some(s) = sessions.get_mut(session) {
                    s.status = SessionStatus::Ended;
                    s.last_activity = s.last_activity.max(*ts);
                }
            }
            Event::Error { session, ts, .. } => {
                if let Some(s) = sessions.get_mut(session) {
                    s.status = SessionStatus::Ended;
                    s.last_activity = s.last_activity.max(*ts);
                }
            }
            Event::SubagentStart {
                session,
                subagent,
                parent,
                agent_type,
                ts,
            } => {
                subagents
                    .entry(session.clone())
                    .or_default()
                    .push(SubagentSpan {
                        id: subagent.clone(),
                        parent: parent.clone(),
                        agent_type: agent_type.clone(),
                        state: SubagentState::Running,
                        start_ts: *ts,
                        end_ts: None,
                        summary: None,
                    });
                if let Some(s) = sessions.get_mut(session) {
                    s.last_activity = s.last_activity.max(*ts);
                }
            }
            Event::SubagentEnd {
                session,
                subagent,
                summary,
                state,
                ts,
            } => {
                if let Some(spans) = subagents.get_mut(session) {
                    for span in spans.iter_mut().rev() {
                        if span.id == *subagent && span.end_ts.is_none() {
                            span.state = *state;
                            span.end_ts = Some(*ts);
                            span.summary = Some(summary.clone());
                            break;
                        }
                    }
                }
                if let Some(s) = sessions.get_mut(session) {
                    s.last_activity = s.last_activity.max(*ts);
                }
            }
            other => {
                if let Some(s) = sessions.get_mut(&other.session()) {
                    s.last_activity = s.last_activity.max(stored.event.ts());
                }
            }
        }
    }

    let mut sessions: Vec<Session> = sessions.into_values().collect();
    sessions.sort_by(|a, b| b.last_activity.cmp(&a.last_activity).then(a.id.cmp(&b.id)));

    let review_cards = permissions
        .into_iter()
        .filter_map(|e| {
            let Event::Permission {
                session,
                id,
                action,
                tool: _,
                risk,
                ts,
            } = e
            else {
                return None;
            };
            if resolved.contains(id) {
                return None;
            }
            let s = sessions.iter().find(|s| &s.id == session)?;
            if s.kind == SessionKind::Archived {
                return None;
            }
            Some(ReviewCard {
                id: id.clone(),
                session: session.clone(),
                name: s.name.clone(),
                action: action.clone(),
                risk: *risk,
                dir: s.dir.clone(),
                elapsed: now.saturating_sub(*ts),
            })
        })
        .collect();

    Snapshot {
        sessions,
        subagents,
        review_cards,
    }
}

#[allow(dead_code)]
pub(crate) trait EventExt {
    fn session(&self) -> SessionId;
    fn ts(&self) -> Timestamp;
}

impl EventExt for Event {
    fn session(&self) -> SessionId {
        match self {
            Event::SessionCreated { session, .. }
            | Event::SessionRenamed { session, .. }
            | Event::User { session, .. }
            | Event::Agent { session, .. }
            | Event::Tool { session, .. }
            | Event::Permission { session, .. }
            | Event::Resolution { session, .. }
            | Event::Result { session, .. }
            | Event::Error { session, .. }
            | Event::Bookmark { session, .. }
            | Event::Unbookmark { session, .. }
            | Event::SessionArchived { session, .. }
            | Event::SessionUnarchived { session, .. }
            | Event::SubagentStart { session, .. }
            | Event::SubagentEnd { session, .. } => session.clone(),
        }
    }
    fn ts(&self) -> Timestamp {
        match self {
            Event::SessionCreated { ts, .. }
            | Event::SessionRenamed { ts, .. }
            | Event::User { ts, .. }
            | Event::Agent { ts, .. }
            | Event::Tool { ts, .. }
            | Event::Permission { ts, .. }
            | Event::Resolution { ts, .. }
            | Event::Result { ts, .. }
            | Event::Error { ts, .. }
            | Event::Bookmark { ts, .. }
            | Event::Unbookmark { ts, .. }
            | Event::SessionArchived { ts, .. }
            | Event::SessionUnarchived { ts, .. }
            | Event::SubagentStart { ts, .. }
            | Event::SubagentEnd { ts, .. } => *ts,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::event::{Event, ResolutionOutcome, StoredEvent, Timestamp};

    fn ev(id: u64, event: Event) -> StoredEvent {
        StoredEvent { id, event }
    }

    #[test]
    fn kind_transitions_and_archive() {
        let events = vec![
            ev(
                1,
                Event::SessionCreated {
                    session: "s1".into(),
                    name: "a".into(),
                    dir: "/d".into(),
                    ts: 1000,
                },
            ),
            ev(
                2,
                Event::Bookmark {
                    session: "s1".into(),
                    ts: 2000,
                },
            ),
        ];
        let snap = project(&events, 5000);
        assert_eq!(
            session_by_id(&snap, &"s1".into()).unwrap().kind,
            SessionKind::Working
        );

        let events = vec![
            ev(
                1,
                Event::SessionCreated {
                    session: "s1".into(),
                    name: "a".into(),
                    dir: "/d".into(),
                    ts: 1000,
                },
            ),
            ev(
                2,
                Event::SessionArchived {
                    session: "s1".into(),
                    ts: 2000,
                },
            ),
        ];
        let snap = project(&events, 5000);
        assert_eq!(
            session_by_id(&snap, &"s1".into()).unwrap().kind,
            SessionKind::Archived
        );
    }

    #[test]
    fn unresolved_permission_becomes_card() {
        let events = vec![
            ev(
                1,
                Event::SessionCreated {
                    session: "s1".into(),
                    name: "a".into(),
                    dir: "/d".into(),
                    ts: 1000,
                },
            ),
            ev(
                2,
                Event::Permission {
                    session: "s1".into(),
                    id: "p1".into(),
                    action: "run rm -rf".into(),
                    tool: None,
                    risk: Risk::High,
                    ts: 2000,
                },
            ),
        ];
        let snap = project(&events, 5000);
        assert_eq!(snap.review_cards.len(), 1);
        assert_eq!(snap.review_cards[0].action, "run rm -rf");
        let s = session_by_id(&snap, &"s1".into()).unwrap();
        assert_eq!(s.status, SessionStatus::NeedsReview);
    }

    #[test]
    fn resolved_permission_hides_card() {
        let events = vec![
            ev(
                1,
                Event::SessionCreated {
                    session: "s1".into(),
                    name: "a".into(),
                    dir: "/d".into(),
                    ts: 1000,
                },
            ),
            ev(
                2,
                Event::Permission {
                    session: "s1".into(),
                    id: "p1".into(),
                    action: "x".into(),
                    tool: None,
                    risk: Risk::Low,
                    ts: 2000,
                },
            ),
            ev(
                3,
                Event::Resolution {
                    session: "s1".into(),
                    permission: "p1".into(),
                    outcome: ResolutionOutcome::Snoozed,
                    ts: 3000,
                },
            ),
        ];
        let snap = project(&events, 5000);
        assert!(snap.review_cards.is_empty());
    }

    #[test]
    fn subagent_spans_gain_end_data() {
        let events = vec![
            ev(
                1,
                Event::SessionCreated {
                    session: "s1".into(),
                    name: "a".into(),
                    dir: "/d".into(),
                    ts: 1000,
                },
            ),
            ev(
                2,
                Event::SubagentStart {
                    session: "s1".into(),
                    subagent: "t1".into(),
                    parent: None,
                    agent_type: "general-purpose".into(),
                    ts: 2000,
                },
            ),
        ];
        let snap = project(&events, 5000);
        let spans = &snap.subagents[&"s1".to_string()];
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].state, SubagentState::Running);
        assert_eq!(spans[0].end_ts, None);

        let events = vec![
            ev(
                1,
                Event::SessionCreated {
                    session: "s1".into(),
                    name: "a".into(),
                    dir: "/d".into(),
                    ts: 1000,
                },
            ),
            ev(
                2,
                Event::SubagentStart {
                    session: "s1".into(),
                    subagent: "t1".into(),
                    parent: None,
                    agent_type: "general-purpose".into(),
                    ts: 2000,
                },
            ),
            ev(
                3,
                Event::SubagentEnd {
                    session: "s1".into(),
                    subagent: "t1".into(),
                    summary: "done it".into(),
                    state: SubagentState::Merged,
                    ts: 4000,
                },
            ),
        ];
        let snap = project(&events, 5000);
        let spans = &snap.subagents[&"s1".to_string()];
        assert_eq!(spans[0].end_ts, Some(4000));
        assert_eq!(spans[0].summary.as_deref(), Some("done it"));
    }

    #[test]
    fn ended_session_status() {
        let events = vec![
            ev(
                1,
                Event::SessionCreated {
                    session: "s1".into(),
                    name: "a".into(),
                    dir: "/d".into(),
                    ts: 1000,
                },
            ),
            ev(
                2,
                Event::Result {
                    session: "s1".into(),
                    text: "ok".into(),
                    ts: 2000,
                },
            ),
        ];
        let snap = project(&events, 5000);
        assert_eq!(
            session_by_id(&snap, &"s1".into()).unwrap().status,
            SessionStatus::Ended
        );
    }

    #[test]
    fn elapsed_labels() {
        assert_eq!(elapsed_label(1000, 5000), "4s");
        assert_eq!(elapsed_label(1000, 61_000), "1m");
        assert_eq!(elapsed_label(1000, 3_661_000), "1h");
    }

    #[test]
    fn archiving_and_resolution_do_not_bump_last_activity() {
        let events = vec![
            ev(
                1,
                Event::SessionCreated {
                    session: "s1".into(),
                    name: "a".into(),
                    dir: "/d".into(),
                    ts: 1000,
                },
            ),
            ev(
                2,
                Event::User {
                    session: "s1".into(),
                    text: "work".into(),
                    ts: 5000,
                },
            ),
            ev(
                3,
                Event::SessionArchived {
                    session: "s1".into(),
                    ts: 9000,
                },
            ),
        ];
        let snap = project(&events, 10_000);
        assert_eq!(
            session_by_id(&snap, &"s1".into()).unwrap().last_activity,
            5000
        );

        let events = vec![
            ev(
                1,
                Event::SessionCreated {
                    session: "s1".into(),
                    name: "a".into(),
                    dir: "/d".into(),
                    ts: 1000,
                },
            ),
            ev(
                2,
                Event::User {
                    session: "s1".into(),
                    text: "work".into(),
                    ts: 5000,
                },
            ),
            ev(
                3,
                Event::Permission {
                    session: "s1".into(),
                    id: "p1".into(),
                    action: "x".into(),
                    tool: None,
                    risk: Risk::Low,
                    ts: 6000,
                },
            ),
            ev(
                4,
                Event::Resolution {
                    session: "s1".into(),
                    permission: "p1".into(),
                    outcome: ResolutionOutcome::Instructed,
                    ts: 9000,
                },
            ),
        ];
        let snap = project(&events, 10_000);
        assert_eq!(
            session_by_id(&snap, &"s1".into()).unwrap().last_activity,
            6000
        );
    }
}
