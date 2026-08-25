use std::collections::{HashMap, HashSet};
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};

use ratatui::DefaultTerminal;

use crate::config::Config;
use crate::handoff::{copy_to_clipboard, run_handoff};
use crate::model::event::{Event, ResolutionOutcome, SessionId, Timestamp, now_ms};
use crate::model::session::{SessionKind, Snapshot, project, session_by_id};
use crate::model::store::Store;
use crate::provider::seed::{Scenario, seed};
use crate::provider::tailer::{TailMeta, Tailer};
use crate::provider::{Ingest, Provider};
use crate::ui::complete;
use crate::ui::home::{HomeView, build_view, render_home, visible_rows};
use crate::ui::keys::Key;
use crate::ui::keys::{
    Ctx, DiveFocus, DiveState, Effect, HomeFocus, Screen, SectionKind, UiState, handle_key,
    is_archive_key, new_ui_state, scroll_stream,
};
use crate::ui::stream::stream_lines;
use crate::ui::swimlanes::{lanes, render_dive};
use crate::ui::theme::palette;

#[derive(Debug, Clone)]
pub struct PendingSession {
    pub pid: Option<u32>,
    pub prompt: Option<String>,
}

pub struct App {
    pub store: Store,
    pub provider: Box<dyn Provider>,
    pub ui: UiState,
    pub cfg: Config,
    pub pids: HashMap<SessionId, u32>,
    pub paused: HashSet<SessionId>,
    dive_rects: std::cell::RefCell<
        Option<(
            ratatui::layout::Rect,
            ratatui::layout::Rect,
            ratatui::layout::Rect,
        )>,
    >,
    pub tailers: HashMap<String, Tailer>,
    pub pending: HashMap<PathBuf, PendingSession>,
    pub first_prompt: HashMap<SessionId, String>,
    pub tx: Sender<Ingest>,
    pub stop: Arc<AtomicBool>,
    pub sessions_dir: PathBuf,
    mock_seq: u64,
    spawn_dive_file: Option<PathBuf>,
    last_height: u16,
    last_width: u16,
}

enum MainMsg {
    Tick,
    Key(crossterm::event::KeyEvent),
    Scroll(bool),
    Click(u16, u16),
    Ingest(Ingest),
}

#[derive(Debug)]
struct PermissionCard {
    id: String,
    action: String,
    tool: Option<String>,
}

#[derive(Debug)]
enum Grant {
    Mode(String),
    Tools(Vec<String>),
}

/// Map a permission tool name to an allowed-tools pattern (tool-level broad
/// allow; the pattern is prepended to follow-up runs so a retry passes).
fn pattern_for_tool(tool: &str) -> Option<String> {
    match tool {
        "Bash" => Some("Bash(*)".into()),
        "Read" => Some("Read".into()),
        "Write" => Some("Write".into()),
        "Edit" => Some("Edit".into()),
        _ => None,
    }
}

/// Keyword-match the permission card text to allow patterns when no tool was
/// reported (most cards come from the agent's own question).
fn patterns_from_action(action: &str) -> Vec<String> {
    let a = action.to_lowercase();
    if a.contains("write") || a.contains("edit") || a.contains("create") || a.contains("append") {
        vec!["Edit".into(), "Write".into()]
    } else if a.contains("read")
        || a.contains("open ")
        || a.contains("template")
        || a.contains("inspect")
    {
        vec!["Read".into()]
    } else {
        vec!["Bash(*)".into()]
    }
}

fn is_affirmative(prompt: &str) -> bool {
    let p = prompt.trim().to_lowercase();
    let p = p.trim_end_matches(['.', '!', '?']);
    matches!(
        p,
        "yes"
            | "y"
            | "yeah"
            | "yep"
            | "sure"
            | "ok"
            | "okay"
            | "fine"
            | "go ahead"
            | "approve"
            | "grant it"
            | "yes grant it"
            | "try again"
            | "retry"
            | "retry now"
            | "try it"
            | "go"
    )
}

fn is_negative(prompt: &str) -> bool {
    let p = prompt.trim().to_lowercase();
    let p = p.trim_end_matches(['.', '!', '?']);
    matches!(
        p,
        "no" | "n"
            | "nah"
            | "nope"
            | "deny"
            | "denied"
            | "don't"
            | "no thanks"
            | "proceed without it"
    )
}

/// Parse a permission grant directive from a reply, e.g. "grant bash",
/// "grant read", "grant write", or "grant all".
fn parse_grant(prompt: &str) -> Option<Grant> {
    let lower = prompt.trim().to_lowercase();
    let rest = lower.strip_prefix("grant ")?;
    let target = rest.trim().trim_end_matches(['.', '!', '?']);
    match target {
        "all" | "everything" | "bypass" | "bypass permissions" => {
            Some(Grant::Mode("bypassPermissions".into()))
        }
        "bash" | "bash permission" | "bash commands" => Some(Grant::Tools(vec!["Bash(*)".into()])),
        "read" | "read access" | "reads" => Some(Grant::Tools(vec!["Read".into()])),
        "write" | "edit" | "writes" | "edits" => {
            Some(Grant::Tools(vec!["Edit".into(), "Write".into()]))
        }
        _ => None,
    }
}

impl App {
    pub fn new(
        cfg: Config,
        provider: Box<dyn Provider>,
        demo: Option<Scenario>,
    ) -> io::Result<App> {
        let meta = cfg.base_dir.join("meta.jsonl");
        let mut store = Store::open(&meta)?;
        if let Some(scenario) = demo {
            seed(&mut store, scenario)?;
        }
        let sessions_dir = cfg.base_dir.join("sessions");
        std::fs::create_dir_all(&sessions_dir)?;
        let (tx, _rx) = channel();
        Ok(App {
            store,
            provider,
            ui: new_ui_state(),
            cfg,
            pids: HashMap::new(),
            paused: HashSet::new(),
            dive_rects: std::cell::RefCell::new(None),
            tailers: HashMap::new(),
            pending: HashMap::new(),
            first_prompt: HashMap::new(),
            tx,
            stop: Arc::new(AtomicBool::new(false)),
            sessions_dir,
            mock_seq: 0,
            spawn_dive_file: None,
            last_height: 24,
            last_width: 80,
        })
    }

    pub fn run(&mut self, terminal: &mut DefaultTerminal) -> io::Result<()> {
        let (main_tx, main_rx) = channel::<MainMsg>();
        {
            let tx = main_tx.clone();
            std::thread::spawn(move || {
                loop {
                    std::thread::sleep(std::time::Duration::from_secs(1));
                    if tx.send(MainMsg::Tick).is_err() {
                        break;
                    }
                }
            });
        }
        {
            let tx = main_tx.clone();
            std::thread::spawn(move || {
                loop {
                    match crossterm::event::read() {
                        Ok(crossterm::event::Event::Key(k)) => {
                            if k.kind == crossterm::event::KeyEventKind::Release {
                                continue;
                            }
                            if tx.send(MainMsg::Key(k)).is_err() {
                                break;
                            }
                        }
                        Ok(crossterm::event::Event::Mouse(m)) => {
                            let up = match m.kind {
                                crossterm::event::MouseEventKind::ScrollUp => true,
                                crossterm::event::MouseEventKind::ScrollDown => false,
                                crossterm::event::MouseEventKind::Down(
                                    crossterm::event::MouseButton::Left,
                                ) => {
                                    if tx.send(MainMsg::Click(m.column, m.row)).is_err() {
                                        break;
                                    }
                                    continue;
                                }
                                _ => continue,
                            };
                            if tx.send(MainMsg::Scroll(up)).is_err() {
                                break;
                            }
                        }
                        Ok(_) => {}
                        Err(_) => break,
                    }
                }
            });
        }
        let (ingest_tx, ingest_rx) = channel::<Ingest>();
        self.tx = ingest_tx;
        {
            let tx = main_tx.clone();
            std::thread::spawn(move || {
                while let Ok(ingest) = ingest_rx.recv() {
                    if tx.send(MainMsg::Ingest(ingest)).is_err() {
                        break;
                    }
                }
            });
        }
        self.attach_existing();

        loop {
            self.reconcile_deck();
            if let Ok(sz) = terminal.size() {
                self.last_height = sz.height;
                self.last_width = sz.width;
            }
            terminal.draw(|frame| {
                let area = frame.area();
                let snap = self.snapshot();
                let now = now_ms();
                let view = self.view(&snap, now);
                match self.ui.screen {
                    Screen::Form => crate::ui::home::render_form(frame, area, &self.ui, &palette()),
                    Screen::Rename => crate::ui::home::render_rename(frame, area, &self.ui, &palette()),
                    Screen::Help => crate::ui::home::render_help(frame, area, &palette()),
                    Screen::Dive => {
                        let spans = match &self.ui.dive_session {
                            Some(sid) => snap.subagents.get(sid).cloned().unwrap_or_default(),
                            None => Vec::new(),
                        };
                        let (main_start, main_end, lane_now) = match &self.ui.dive_session {
                            Some(sid) => {
                                let s = snap.sessions.iter().find(|x| &x.id == sid);
                                match s {
                                    Some(s) => {
                                        let alive = self
                                            .pids
                                            .get(sid)
                                            .map(|p| crate::provider::pid_alive(*p))
                                            .unwrap_or(false);
                                        // Freeze the waterfall at the last
                                        // activity while idle; only advance the
                                        // clock while the agent is actually
                                        // running, so bars don't shrink as you
                                        // wait.
                                        let effective = if s.status
                                            == crate::model::session::SessionStatus::Ended
                                            || !alive
                                        {
                                            s.last_activity
                                        } else {
                                            now
                                        };
                                        (s.created_at, effective, effective)
                                    }
                                    None => (now, now, now),
                                }
                            }
                            None => (now, now, now),
                        };
// Reserve the lane label column (up to 24) + gap + block borders (28) plus
// 2 columns of right padding so the bars never touch the right edge.
let lane_w = area.width.saturating_sub(30).max(10) as usize;
                        let (lane_rows, lane_start, lane_end) =
                            lanes(&spans, main_start, main_end, lane_now, lane_w);
                        let stream = match &self.ui.dive_session {
                            Some(sid) => stream_lines(
                                self.store.all(),
                                sid,
                                self.ui.dive.branch.as_deref(),
                            ),
                            None => Vec::new(),
                        };
                        let (working, turn_secs) = match &self.ui.dive_session {
                            Some(sid) => {
                                let alive = self
                                    .pids
                                    .get(sid)
                                    .map(|p| crate::provider::pid_alive(*p))
                                    .unwrap_or(false);
                                let turn_start = self
                                    .store
                                    .all()
                                    .iter()
                                    .rev()
                                    .find(|st| {
                                        matches!(&st.event, Event::User { session, .. } if session == sid)
                                    })
                                    .and_then(|st| match &st.event {
                                        Event::User { ts, .. } => Some(*ts),
                                        _ => None,
                                    })
                                    .unwrap_or(now);
                                (alive, now.saturating_sub(turn_start) / 1000)
                            }
                            None => (false, 0),
                        };
                        let rects = render_dive(
                            frame,
                            area,
                            &self.ui,
                            &lane_rows,
                            lane_start,
                            lane_end,
                            lane_w,
                            &stream,
                            working,
                            self.ui.dive_session
                                .as_ref()
                                .map(|sid| self.paused.contains(sid))
                                .unwrap_or(false),
                            turn_secs,
                            self.ui.dive.expand_details,
                            &palette(),
                        );
                        self.dive_rects.replace(Some(rects));
                    }
                    _ => {
                        render_home(frame, area, &view, &self.ui, &palette());
                    }
                }
            })?;

            match main_rx.recv_timeout(std::time::Duration::from_millis(100)) {
                Ok(MainMsg::Key(mut key)) => {
                    if key.code == crossterm::event::KeyCode::Char('c')
                        && key
                            .modifiers
                            .contains(crossterm::event::KeyModifiers::CONTROL)
                    {
                        break;
                    }
                    if is_archive_key(&key, self.cfg.archive_both) {
                        key = crossterm::event::KeyEvent::new(
                            crossterm::event::KeyCode::Char('d'),
                            crossterm::event::KeyModifiers::SUPER,
                        );
                    }
                    let effect = {
                        let ctx = self.refresh_ctx();
                        let effect = handle_key(&mut self.ui, &key, &ctx);
                        if self.ui.home.focus == HomeFocus::List {
                            let n = ctx.rows.len();
                            self.ui.home.cursor = if n == 0 {
                                0
                            } else {
                                self.ui.home.cursor.min(n - 1)
                            };
                        }
                        effect
                    };
                    self.apply_effect(effect)?;
                    if self.stop.load(Ordering::Relaxed) {
                        break;
                    }
                }
                Ok(MainMsg::Tick) => {}
                Ok(MainMsg::Scroll(up)) => self.handle_scroll(up),
                Ok(MainMsg::Click(x, y)) => self.handle_click(x, y),
                Ok(MainMsg::Ingest(ingest)) => self.handle_ingest(ingest),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        Ok(())
    }

    fn attach_existing(&mut self) {
        let Ok(read) = std::fs::read_dir(&self.sessions_dir) else {
            return;
        };
        let mut files: Vec<PathBuf> = read
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| {
                p.extension().is_some_and(|e| e == "ndjson")
                    && !p
                        .file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with("pending-"))
            })
            .collect();
        files.sort();
        for file in files {
            let stem = file
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            if stem.is_empty() || self.tailers.contains_key(&stem) {
                continue;
            }
            let meta = TailMeta {
                session_id: Some(stem.clone()),
                name: None,
                dir: None,
            };
            self.start_tailer(file.clone(), meta);
            let pid = std::fs::read_to_string(file.with_extension("pid"))
                .ok()
                .and_then(|s| s.trim().parse::<u32>().ok());
            if let Some(pid) = pid {
                self.pids.insert(stem, pid);
            }
        }
    }

    fn snapshot(&self) -> Snapshot {
        project(self.store.all(), now_ms())
    }

    fn view(&self, snap: &Snapshot, now: Timestamp) -> HomeView {
        let mut v = build_view(snap, self.store.all(), now);
        // Present cards in deck_order (fresh cards first, then the rotated
        // stack), so review-later can cycle the front card to the back.
        v.cards.sort_by_key(|c| {
            self.ui
                .deck_order
                .iter()
                .position(|id| id == &c.id)
                .unwrap_or(usize::MAX)
        });
        v
    }

    fn reconcile_deck(&mut self) {
        let ids: Vec<String> = self
            .snapshot()
            .review_cards
            .iter()
            .map(|c| c.id.clone())
            .collect();
        let kept: Vec<String> = self
            .ui
            .deck_order
            .iter()
            .filter(|id| ids.contains(id))
            .cloned()
            .collect();
        let fresh: Vec<String> = ids
            .iter()
            .filter(|id| !self.ui.deck_order.contains(id))
            .cloned()
            .collect();
        self.ui.deck_order = [fresh, kept].concat();
    }

    fn handle_scroll(&mut self, up: bool) {
        if self.ui.screen == Screen::Dive && self.ui.dive_session.is_some() {
            let ctx = self.refresh_ctx();
            let key = if up { Key::Up } else { Key::Down };
            for _ in 0..3 {
                scroll_stream(&mut self.ui, &key, &ctx);
            }
        } else if self.ui.screen == Screen::Home {
            let ctx = self.refresh_ctx();
            if up {
                self.ui.home.cursor = self.ui.home.cursor.saturating_sub(3);
            } else if !ctx.rows.is_empty() {
                self.ui.home.cursor = (self.ui.home.cursor + 3).min(ctx.rows.len() - 1);
            }
        }
    }

    fn handle_click(&mut self, x: u16, y: u16) {
        if self.ui.screen != Screen::Dive {
            return;
        }
        let Some((lanes, stream, composer)) = *self.dive_rects.borrow() else {
            self.ui.toast = Some(format!("click {x},{y} (no rects)"));
            return;
        };
        let hit = |r: ratatui::layout::Rect| {
            r.x <= x && x < r.x + r.width && r.y <= y && y < r.y + r.height
        };
        if hit(composer) {
            self.ui.dive.focus = DiveFocus::Composer;
            self.ui.toast = Some(format!("click {x},{y} → composer"));
        } else if hit(lanes) {
            self.ui.dive.focus = DiveFocus::Lanes;
            self.ui.toast = Some(format!("click {x},{y} → lanes {lanes:?}"));
        } else if hit(stream) {
            self.ui.dive.focus = DiveFocus::Stream;
            self.ui.toast = Some(format!("click {x},{y} → stream"));
        } else {
            self.ui.toast = Some(format!("click {x},{y} (no hit)"));
        }
    }

    fn refresh_ctx(&self) -> Ctx {
        let snap = self.snapshot();
        let now = now_ms();
        let view = self.view(&snap, now);
        let rows = visible_rows(&view, &self.ui.home.collapsed, &self.ui.home.filter);
        let cards: Vec<SessionId> = view.cards.iter().map(|c| c.session.clone()).collect();
        let working: Vec<SessionId> = view.working.iter().map(|r| r.session.clone()).collect();
        let oneoff: Vec<SessionId> = view.oneoff.iter().map(|r| r.session.clone()).collect();
        let archive: Vec<SessionId> = view.archive.iter().map(|r| r.session.clone()).collect();
        let dive_lanes: Vec<String> = match &self.ui.dive_session {
            Some(sid) => snap
                .subagents
                .get(sid)
                .map(|s| s.iter().map(|sp| sp.id.clone()).collect())
                .unwrap_or_default(),
            None => Vec::new(),
        };
        let (stream_total, stream_viewport) = match &self.ui.dive_session {
            Some(sid) => {
                let content_w = self.last_width.saturating_sub(3).max(1) as usize;
                let rows = crate::ui::stream::wrapped_lines(
                    &stream_lines(self.store.all(), sid, self.ui.dive.branch.as_deref()),
                    &crate::ui::theme::palette(),
                    content_w,
                    self.ui.dive.expand_details,
                )
                .len();
                let lanes_count = snap.subagents.get(sid).map(|s| s.len()).unwrap_or(0);
                let pending = if self.ui.dive_pending.is_some() { 3 } else { 0 };
                let lanes_h = 2 + 1 + lanes_count + pending;
                let viewport = (self.last_height.saturating_sub(lanes_h as u16 + 4 + 2)) as usize;
                (rows, viewport)
            }
            None => (0, 0),
        };
        Ctx {
            rows,
            working,
            oneoff,
            archive,
            cards,
            dive_session: self.ui.dive_session.clone(),
            dive_lanes,
            dive_has_review: false,
            stream_total,
            stream_viewport,
        }
    }

    fn handle_ingest(&mut self, ingest: Ingest) {
        match ingest {
            Ingest::Attached { session, file } => {
                if let Some(pending) = self.pending.remove(&file) {
                    if let Some(pid) = pending.pid {
                        self.pids.insert(session.clone(), pid);
                    }
                    if let Some(prompt) = pending.prompt
                        && !prompt.is_empty()
                    {
                        self.first_prompt.insert(session.clone(), prompt);
                    }
                } else {
                    let pid = std::fs::read_to_string(file.with_extension("pid"))
                        .ok()
                        .and_then(|s| s.trim().parse::<u32>().ok());
                    if let Some(pid) = pid {
                        self.pids.insert(session.clone(), pid);
                    }
                }
                // Re-key the running tailer under the resolved session id so
                // follow-ups can reuse it instead of spawning a duplicate.
                let pending_key = file.to_string_lossy().to_string();
                if let Some(t) = self.tailers.remove(&pending_key) {
                    self.tailers.insert(session.clone(), t);
                }
                if self.spawn_dive_file.as_ref() == Some(&file) {
                    self.ui.dive_session = Some(session.clone());
                    self.ui.dive_pending = None;
                    self.ui.dive_pending_prompt = None;
                    self.spawn_dive_file = None;
                }
            }
            Ingest::Events { session, events } => {
                // Emit the user's first prompt right after the session identity
                // event, before the agent's reply.
                let mut pending_prompt = self.first_prompt.remove(&session);
                for event in events {
                    let is_created = matches!(event, Event::SessionCreated { .. });
                    let _ = self.store.append(event);
                    if is_created && let Some(prompt) = pending_prompt.take() {
                        let _ = self.store.append(Event::User {
                            session: session.clone(),
                            text: prompt,
                            ts: now_ms(),
                        });
                    }
                }
                if let Some(prompt) = pending_prompt {
                    let _ = self.store.append(Event::User {
                        session,
                        text: prompt,
                        ts: now_ms(),
                    });
                }
            }
        }
    }

    fn start_tailer(&mut self, file: PathBuf, meta: TailMeta) {
        let key = meta
            .session_id
            .clone()
            .unwrap_or_else(|| file.to_string_lossy().to_string());
        let tailer = Tailer::start(
            file,
            self.sessions_dir.clone(),
            meta,
            self.tx.clone(),
            self.stop.clone(),
        );
        self.tailers.insert(key, tailer);
    }

    fn is_mock(&self) -> bool {
        self.provider.display_name() == "mock"
    }

    fn open_permission(&self, session: &SessionId) -> Option<PermissionCard> {
        self.store.all().iter().find_map(|st| match &st.event {
            Event::Permission {
                session: s,
                id,
                action,
                tool,
                ..
            } if s == session => {
                let resolved = self.store.all().iter().any(|r| {
                    matches!(&r.event, Event::Resolution { permission, .. } if permission == id)
                });
                if resolved {
                    None
                } else {
                    Some(PermissionCard {
                        id: id.clone(),
                        action: action.clone(),
                        tool: tool.clone(),
                    })
                }
            }
            _ => None,
        })
    }

    fn resolve_permission(
        &mut self,
        session: &SessionId,
        id: &str,
        outcome: ResolutionOutcome,
    ) -> io::Result<()> {
        self.store.append(Event::Resolution {
            session: session.clone(),
            permission: id.to_string(),
            outcome,
            ts: now_ms(),
        })?;
        Ok(())
    }

    fn apply_grant(&mut self, granted: Grant) {
        match granted {
            Grant::Mode(mode) => {
                self.cfg.permission_mode = mode.clone();
                self.provider.set_permission_mode(mode.clone());
                self.ui.toast = Some(format!("permission mode → {mode}"));
            }
            Grant::Tools(tools) => {
                for t in &tools {
                    if !self.cfg.allowed_tools.contains(t) {
                        self.cfg.allowed_tools.push(t.clone());
                    }
                }
                self.provider
                    .set_allowed_tools(self.cfg.allowed_tools.clone());
                self.ui.toast = Some(format!("granted {}", tools.join(", ")));
            }
        }
        self.persist_permissions();
    }

    fn persist_permissions(&self) {
        let path = crate::handoff::config_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let json = serde_json::json!({
            "claude_binary": self.cfg.claude_binary,
            "base_dir": self.cfg.base_dir,
            "permission_mode": self.cfg.permission_mode,
            "allowed_tools": self.cfg.allowed_tools,
        });
        if let Ok(text) = serde_json::to_string_pretty(&json) {
            let _ = std::fs::write(&path, text);
        }
    }

    fn resolve_open_permissions(&mut self, session: &SessionId) -> io::Result<()> {
        let open: Vec<String> = self
            .store
            .all()
            .iter()
            .filter_map(|st| match &st.event {
                Event::Permission { session: s, id, .. } if s == session => {
                    let resolved = self.store.all().iter().any(|r| {
                        matches!(&r.event, Event::Resolution { permission, .. } if permission == id)
                    });
                    if resolved { None } else { Some(id.clone()) }
                }
                _ => None,
            })
            .collect();
        for id in open {
            self.store.append(Event::Resolution {
                session: session.clone(),
                permission: id,
                outcome: ResolutionOutcome::Instructed,
                ts: now_ms(),
            })?;
        }
        Ok(())
    }

    fn apply_effect(&mut self, effect: Effect) -> io::Result<()> {
        match effect {
            Effect::None => {}
            Effect::Quit => self.stop.store(true, Ordering::Relaxed),
            Effect::Toast(t) => self.ui.toast = Some(t),
            Effect::ClearToast => self.ui.toast = None,
            Effect::Archive(s) => {
                self.store.append(Event::SessionArchived {
                    session: s,
                    ts: now_ms(),
                })?;
            }
            Effect::Unarchive(s) => {
                self.store.append(Event::SessionUnarchived {
                    session: s,
                    ts: now_ms(),
                })?;
            }
            Effect::ToggleBookmark(s) => {
                let snap = self.snapshot();
                let is_working = session_by_id(&snap, &s)
                    .map(|sess| sess.kind == SessionKind::Working)
                    .unwrap_or(false);
                let event = if is_working {
                    Event::Unbookmark {
                        session: s,
                        ts: now_ms(),
                    }
                } else {
                    Event::Bookmark {
                        session: s,
                        ts: now_ms(),
                    }
                };
                self.store.append(event)?;
            }
            Effect::ToggleSection(kind) => {
                let c = &mut self.ui.home.collapsed;
                match kind {
                    SectionKind::Working => c.working = !c.working,
                    SectionKind::OneOff => c.oneoff = !c.oneoff,
                    SectionKind::Archive => c.archive = !c.archive,
                    SectionKind::Deck => {}
                }
            }
            Effect::EnterSession(s) => {
                self.ui.screen = Screen::Dive;
                self.ui.dive_session = Some(s);
                self.ui.dive = Default::default();
            }
            Effect::Handoff(s) => {
                if self.is_mock() {
                    self.ui.toast = Some(format!("handoff {s} (mock)"));
                    return Ok(());
                }
                let dir = session_by_id(&self.snapshot(), &s)
                    .map(|sess| sess.dir.clone())
                    .unwrap_or_default();
                let kind = crate::handoff::resolve(&self.cfg.terminal);
                let _ = run_handoff(&kind, &self.cfg.claude_binary, &s, &dir);
            }
            Effect::ReviewLater(_s) => {
                // Cycle the deck: the front card moves to the back. Nothing is
                // resolved — the session stays a card, not a One-off.
                if self.ui.deck_order.len() > 1 {
                    let front = self.ui.deck_order.remove(0);
                    self.ui.deck_order.push(front);
                }
            }
            Effect::Kill(s) => {
                if self.is_mock() {
                    self.ui.toast = Some(format!("killed {s} (mock)"));
                } else {
                    let _ = self.provider.kill(&s);
                    self.store.append(Event::Error {
                        session: s,
                        text: "session killed by user".into(),
                        ts: now_ms(),
                    })?;
                    self.ui.toast = Some("killed".into());
                }
            }
            Effect::TogglePause(s) => {
                let paused = self.paused.remove(&s);
                if self.is_mock() {
                    self.ui.toast = Some(if paused {
                        format!("resumed {s} (mock)")
                    } else {
                        format!("paused {s} (mock)")
                    });
                } else {
                    let live = self
                        .pids
                        .get(&s)
                        .map(|p| crate::provider::pid_alive(*p))
                        .unwrap_or(false);
                    if !live {
                        self.ui.toast = Some("no live process to pause".into());
                    } else {
                        let pid = self.pids[&s];
                        let sig = if paused { "CONT" } else { "STOP" };
                        let status = std::process::Command::new("kill")
                            .arg(format!("-{sig}"))
                            .arg(pid.to_string())
                            .stdout(std::process::Stdio::null())
                            .stderr(std::process::Stdio::null())
                            .status();
                        if status.map(|s| s.success()).unwrap_or(false) {
                            if !paused {
                                self.paused.insert(s);
                            }
                            self.ui.toast = Some(if paused { "resumed" } else { "paused" }.into());
                        } else {
                            self.ui.toast = Some("no live process to pause".into());
                        }
                    }
                }
            }
            Effect::CopyTranscript(s) => {
                let text: String = stream_lines(
                    self.store.all(),
                    &s,
                    if s == *self.ui.dive_session.as_ref().unwrap_or(&String::new()) {
                        self.ui.dive.branch.as_deref()
                    } else {
                        None
                    },
                )
                .iter()
                .map(|l| l.text.clone())
                .collect::<Vec<_>>()
                .join("\n");
                let copied = copy_to_clipboard(&text);
                self.ui.toast = Some(if copied {
                    format!("copied {} chars", text.chars().count())
                } else {
                    "copy failed".into()
                });
            }
            Effect::CopyRange {
                session,
                start,
                end,
            } => {
                let content_w = self.last_width.saturating_sub(3).max(1) as usize;
                let rows = crate::ui::stream::wrapped_lines(
                    &stream_lines(self.store.all(), &session, self.ui.dive.branch.as_deref()),
                    &crate::ui::theme::palette(),
                    content_w,
                    self.ui.dive.expand_details,
                );
                let (lo, hi) = (start.min(end), start.max(end));
                let text: String = rows
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i >= lo && *i <= hi)
                    .map(|(_, l)| {
                        l.spans
                            .iter()
                            .map(|s| s.content.as_ref())
                            .collect::<String>()
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                let copied = copy_to_clipboard(&text);
                self.ui.toast = Some(if copied {
                    format!("copied {}-{}", lo, hi)
                } else {
                    "copy failed".into()
                });
            }
            Effect::Rename(s) => {
                let current = session_by_id(&self.snapshot(), &s)
                    .map(|x| x.name.clone())
                    .unwrap_or_default();
                self.ui.screen = Screen::Rename;
                self.ui.home.focus = HomeFocus::Form;
                self.ui.rename.session = s;
                self.ui.rename.text = current;
            }
            Effect::RenameSubmit { session, name } => {
                self.store.append(Event::SessionRenamed {
                    session,
                    name,
                    ts: now_ms(),
                })?;
            }
            Effect::OpenForm => {
                self.ui.screen = Screen::Form;
                self.ui.home.focus = HomeFocus::Form;
                self.ui.form.prompt = self.ui.composer.text.clone();
                self.ui.form.dir.clear();
                self.ui.form.candidates = complete::candidates("");
                self.ui.form.cand_idx = 0;
                self.ui.form.error = None;
            }
            Effect::Spawn { prompt, dir } => {
                let prompt_was_empty = prompt.is_empty();
                if self.is_mock() {
                    self.mock_seq += 1;
                    let id = format!("demo-{}", self.mock_seq);
                    let name = if prompt.is_empty() {
                        "new session".to_string()
                    } else {
                        prompt.chars().take(28).collect()
                    };
                    self.store.append(Event::SessionCreated {
                        session: id.clone(),
                        name,
                        dir: dir.clone(),
                        ts: now_ms(),
                    })?;
                    if !prompt.is_empty() {
                        self.store.append(Event::User {
                            session: id.clone(),
                            text: prompt,
                            ts: now_ms(),
                        })?;
                    }
                    self.ui.dive_session = Some(id);
                    self.ui.dive_pending = None;
                } else {
                    if prompt.is_empty() {
                        self.ui.dive_session = None;
                        self.ui.dive_pending = Some(dir);
                        self.ui.dive_pending_prompt = None;
                    } else {
                        let handle = self.provider.spawn_session(&prompt, &dir);
                        if let Ok(handle) = handle {
                            self.pending.insert(
                                handle.file.clone(),
                                PendingSession {
                                    pid: handle.pid,
                                    prompt: Some(prompt.clone()),
                                },
                            );
                            self.spawn_dive_file = Some(handle.file.clone());
                            self.start_tailer(
                                handle.file,
                                TailMeta {
                                    session_id: None,
                                    name: Some(handle.name),
                                    dir: Some(dir.clone()),
                                },
                            );
                        }
                        self.ui.dive_session = None;
                        self.ui.dive_pending = Some(dir);
                        // Show the prompt immediately; it is persisted once the
                        // session id resolves (Attached → first_prompt).
                        self.ui.dive_pending_prompt = Some(prompt);
                    }
                }
                self.ui.composer = Default::default();
                self.ui.form = Default::default();
                self.ui.screen = Screen::Dive;
                // Empty prompt → still awaiting the first prompt (composer
                // focused). A real prompt → watch the agent work (stream focus).
                self.ui.dive = DiveState {
                    focus: if prompt_was_empty {
                        DiveFocus::Composer
                    } else {
                        DiveFocus::Stream
                    },
                    ..Default::default()
                };
            }
            Effect::FollowUp { session, prompt } => {
                // The tower sent this prompt; show it as a user line.
                self.store.append(Event::User {
                    session: session.clone(),
                    text: prompt.clone(),
                    ts: now_ms(),
                })?;
                // A terse "yes"/"no" reply answers the open permission card;
                // "grant <tool>" / "grant all" grant permissions at runtime
                // (and persist to the config file) without restarting.
                let answered = match self.open_permission(&session) {
                    Some(perm) => {
                        if is_affirmative(&prompt) {
                            // Grant a real allow pattern so the retry actually
                            // passes: prefer the reported tool, fall back to
                            // keyword-matching the card text (many cards come
                            // from the agent's own question, no tool attached).
                            let mut pats: Vec<String> = Vec::new();
                            if let Some(pat) = perm.tool.as_deref().and_then(pattern_for_tool) {
                                pats.push(pat);
                            }
                            pats.extend(patterns_from_action(&perm.action));
                            if !pats.is_empty() {
                                self.apply_grant(Grant::Tools(pats));
                            }
                            self.resolve_permission(
                                &session,
                                &perm.id,
                                ResolutionOutcome::Approved,
                            )?;
                            self.ui.toast = Some(format!("approved: {}", perm.action));
                            true
                        } else if is_negative(&prompt) {
                            self.resolve_permission(&session, &perm.id, ResolutionOutcome::Denied)?;
                            self.ui.toast = Some(format!("denied: {}", perm.action));
                            true
                        } else {
                            false
                        }
                    }
                    None => false,
                };
                if !answered {
                    self.resolve_open_permissions(&session)?;
                    if let Some(granted) = parse_grant(&prompt) {
                        self.apply_grant(granted);
                    }
                }
                if self.is_mock() {
                    self.store.append(Event::Agent {
                        session: session.clone(),
                        text: format!("follow-up: {prompt}"),
                        subagent: None,
                        ts: now_ms(),
                    })?;
                } else {
                    let dir = session_by_id(&self.snapshot(), &session)
                        .map(|s| s.dir.clone())
                        .unwrap_or_default();
                    // Always send the prompt; only start a new tailer if the
                    // old one finished. A live tailer picks up the appended
                    // lines on its own.
                    if let Ok(handle) = self.provider.follow_up(&session, &prompt, &dir) {
                        if let Some(pid) = handle.pid {
                            self.pids.insert(session.clone(), pid);
                        }
                        let alive = self
                            .tailers
                            .get(&session)
                            .map(|t| !t.handle.is_finished())
                            .unwrap_or(false);
                        if !alive {
                            self.start_tailer(
                                handle.file,
                                TailMeta {
                                    session_id: Some(session),
                                    name: None,
                                    dir: None,
                                },
                            );
                        }
                    }
                }
            }
            Effect::DiveBranch(id) => {
                self.ui.dive.branch = Some(id.clone());
                self.ui.toast = Some(format!("branch {id}"));
            }
            Effect::FocusLanes => {
                self.ui.dive.focus = DiveFocus::Lanes;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::MockProvider;
    use crate::provider::seed::{Scenario, seed};

    fn app() -> App {
        let path = std::env::temp_dir().join(format!("act-app-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut store = Store::open(&path).unwrap();
        seed(&mut store, Scenario::Busy).unwrap();
        let (tx, _rx) = std::sync::mpsc::channel();
        App {
            store,
            provider: Box::new(MockProvider),
            ui: new_ui_state(),
            cfg: Config {
                base_dir: path.parent().unwrap().to_path_buf(),
                ..Default::default()
            },
            pids: HashMap::new(),
            paused: HashSet::new(),
            dive_rects: std::cell::RefCell::new(None),
            tailers: HashMap::new(),
            pending: HashMap::new(),
            first_prompt: HashMap::new(),
            tx,
            stop: Arc::new(AtomicBool::new(false)),
            sessions_dir: std::env::temp_dir()
                .join(format!("act-app-sessions-{}", std::process::id())),
            mock_seq: 0,
            spawn_dive_file: None,
            last_height: 24,
            last_width: 80,
        }
    }

    #[test]
    fn archive_effect_appends_event() {
        let mut a = app();
        a.apply_effect(Effect::Archive("s1".into())).unwrap();
        let has_archived =
            a.store.all().iter().any(
                |s| matches!(&s.event, Event::SessionArchived { session, .. } if session == "s1"),
            );
        assert!(has_archived);
    }

    #[test]
    fn bookmark_effect_flips_kind() {
        let mut a = app();
        a.apply_effect(Effect::ToggleBookmark("s1".into())).unwrap();
        let snap = a.snapshot();
        let s = snap.sessions.iter().find(|s| s.id == "s1").unwrap();
        assert_eq!(s.kind, SessionKind::OneOff);
    }

    #[test]
    fn review_later_rotates_deck_not_resolves() {
        let mut a = app();
        a.store
            .append(Event::Permission {
                session: "s4".into(),
                id: "p9".into(),
                action: "second question".into(),
                tool: None,
                risk: crate::model::event::Risk::Low,
                ts: now_ms(),
            })
            .unwrap();
        a.reconcile_deck();
        assert_eq!(a.ui.deck_order.len(), 2);
        let before = a.ui.deck_order.clone();
        a.apply_effect(Effect::ReviewLater("s4".into())).unwrap();
        // Front card rotated to the back…
        assert_eq!(a.ui.deck_order[1], before[0]);
        assert_eq!(a.ui.deck_order[0], before[1]);
        // …and the card is still queued, not thrown away.
        assert_eq!(a.snapshot().review_cards.len(), 2);
    }

    #[test]
    fn open_form_carries_prompt() {
        let mut a = app();
        a.ui.composer.text = "audit logs".into();
        a.apply_effect(Effect::OpenForm).unwrap();
        assert_eq!(a.ui.screen, Screen::Form);
        assert_eq!(a.ui.form.prompt, "audit logs");
    }

    #[test]
    fn spawn_dives_into_session() {
        let mut a = app();
        a.apply_effect(Effect::Spawn {
            prompt: "audit logs".into(),
            dir: "/work/logs".into(),
        })
        .unwrap();
        assert_eq!(a.ui.screen, Screen::Dive);
        let id = a.ui.dive_session.clone().unwrap();
        assert!(id.starts_with("demo-"));
        assert!(a.snapshot().sessions.iter().any(|s| s.id == id));
    }

    #[test]
    fn attached_resolves_pending_dive() {
        let mut a = app();
        let original = std::path::PathBuf::from("/x/pending-1.ndjson");
        a.ui.dive_session = None;
        a.ui.dive_pending = Some("/work/logs".into());
        a.spawn_dive_file = Some(original.clone());
        a.handle_ingest(Ingest::Attached {
            session: "real-id".into(),
            file: original,
        });
        assert_eq!(a.ui.dive_session.as_deref(), Some("real-id"));
        assert_eq!(a.ui.dive_pending, None);
        assert_eq!(a.spawn_dive_file, None);
    }

    #[test]
    fn git_commit_approval_grants_bash() {
        let pats = patterns_from_action("Approve the pending `git add` + `git commit` tool call?");
        assert!(pats.iter().any(|p| p == "Bash(*)"), "got {pats:?}");
    }

    #[test]
    fn read_approval_grants_read() {
        let pats = patterns_from_action("Approve reading implementer-prompt.md outside the repo?");
        assert!(pats.iter().any(|p| p == "Read"), "got {pats:?}");
    }
}
