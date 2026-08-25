use crate::model::event::{Event, Risk, SubagentState, Timestamp, now_ms};
use crate::model::store::Store;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum Scenario {
    Busy,
    Empty,
    Errors,
}

#[allow(dead_code)]
pub fn seed(store: &mut Store, scenario: Scenario) -> std::io::Result<()> {
    if !store.all().is_empty() {
        return Ok(());
    }
    let now = now_ms();
    let hour = 3_600_000;
    match scenario {
        Scenario::Empty => {}
        Scenario::Busy => seed_busy(store, now, hour)?,
        Scenario::Errors => seed_errors(store, now, hour)?,
    }
    Ok(())
}

#[allow(dead_code)]
fn seed_busy(store: &mut Store, now: Timestamp, hour: Timestamp) -> std::io::Result<()> {
    // s1: Working, 1 running + 1 merged subagent
    store.append(Event::SessionCreated {
        session: "s1".into(),
        name: "audit the auth service".into(),
        dir: "/work/auth".into(),
        ts: now - hour,
    })?;
    store.append(Event::Bookmark {
        session: "s1".into(),
        ts: now - hour + 1000,
    })?;
    store.append(Event::User {
        session: "s1".into(),
        text: "check the login flow".into(),
        ts: now - hour + 1000,
    })?;
    store.append(Event::SubagentStart {
        session: "s1".into(),
        subagent: "t1".into(),
        parent: None,
        agent_type: "general-purpose".into(),
        ts: now - hour + 2000,
    })?;
    store.append(Event::Agent {
        session: "s1".into(),
        text: "spinning up a reviewer".into(),
        subagent: None,
        ts: now - hour + 2000,
    })?;
    store.append(Event::SubagentStart {
        session: "s1".into(),
        subagent: "t2".into(),
        parent: None,
        agent_type: "Explore".into(),
        ts: now - 600_000,
    })?;
    store.append(Event::SubagentEnd {
        session: "s1".into(),
        subagent: "t1".into(),
        summary: "no issues in login".into(),
        state: SubagentState::Merged,
        ts: now - 300_000,
    })?;
    // s2: OneOff, running subagent + pending permission (card)
    store.append(Event::SessionCreated {
        session: "s2".into(),
        name: "migrate the db".into(),
        dir: "/work/db".into(),
        ts: now - hour / 2,
    })?;
    store.append(Event::User {
        session: "s2".into(),
        text: "run the migration".into(),
        ts: now - hour / 2,
    })?;
    store.append(Event::SubagentStart {
        session: "s2".into(),
        subagent: "t3".into(),
        parent: None,
        agent_type: "general-purpose".into(),
        ts: now - 120_000,
    })?;
    store.append(Event::Permission {
        session: "s2".into(),
        id: "p1".into(),
        action: "Run psql -c 'DROP TABLE old;'".into(),
        tool: Some("Bash".into()),
        risk: Risk::High,
        ts: now - 60_000,
    })?;
    // s3: Archived
    store.append(Event::SessionCreated {
        session: "s3".into(),
        name: "polish the readme".into(),
        dir: "/work/docs".into(),
        ts: now - 2 * hour,
    })?;
    store.append(Event::Result {
        session: "s3".into(),
        text: "readme done".into(),
        ts: now - hour,
    })?;
    store.append(Event::SessionArchived {
        session: "s3".into(),
        ts: now - 600_000,
    })?;
    // s4: OneOff, no card, finished
    store.append(Event::SessionCreated {
        session: "s4".into(),
        name: "scrub test data".into(),
        dir: "/work/tests".into(),
        ts: now - 3 * hour,
    })?;
    store.append(Event::User {
        session: "s4".into(),
        text: "remove stale fixtures".into(),
        ts: now - 3 * hour,
    })?;
    store.append(Event::Result {
        session: "s4".into(),
        text: "done".into(),
        ts: now - 2 * hour,
    })?;
    Ok(())
}

#[allow(dead_code)]
fn seed_errors(store: &mut Store, now: Timestamp, hour: Timestamp) -> std::io::Result<()> {
    store.append(Event::SessionCreated {
        session: "e1".into(),
        name: "deploy the plan".into(),
        dir: "/work/deploy".into(),
        ts: now - hour,
    })?;
    store.append(Event::Bookmark {
        session: "e1".into(),
        ts: now - hour + 1000,
    })?;
    store.append(Event::Error {
        session: "e1".into(),
        text: "api key expired".into(),
        ts: now - 60_000,
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::session::{SessionKind, project};

    fn temp_store() -> Store {
        let path = std::env::temp_dir().join(format!("act-seed-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&path);
        Store::open(&path).unwrap()
    }

    #[test]
    fn busy_scenario_projects_to_three_kinds() {
        let mut store = temp_store();
        seed(&mut store, Scenario::Busy).unwrap();
        let snap = project(store.all(), now_ms());
        assert_eq!(snap.sessions.len(), 4);
        let kinds: Vec<SessionKind> = snap.sessions.iter().map(|s| s.kind).collect();
        assert!(kinds.contains(&SessionKind::Working));
        assert!(kinds.contains(&SessionKind::OneOff));
        assert!(kinds.contains(&SessionKind::Archived));
        assert_eq!(snap.review_cards.len(), 1);
        let spans = &snap.subagents[&"s1".to_string()];
        assert_eq!(spans.len(), 2);
        assert_eq!(spans.iter().filter(|sp| sp.end_ts.is_none()).count(), 1);
    }

    #[test]
    fn empty_scenario_has_no_sessions() {
        let mut store = temp_store();
        seed(&mut store, Scenario::Empty).unwrap();
        let snap = project(store.all(), now_ms());
        assert!(snap.sessions.is_empty());
    }
}
