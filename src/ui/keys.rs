#![allow(dead_code)]

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::model::event::SessionId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SectionKind {
    Deck,
    Working,
    OneOff,
    Archive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Sections {
    pub working: bool,
    pub oneoff: bool,
    pub archive: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ComposerState {
    pub text: String,
    pub pos: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FormState {
    pub prompt: String,
    pub dir: String,
    pub candidates: Vec<String>,
    pub cand_idx: usize,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiveFocus {
    Stream,
    Lanes,
    Composer,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiveState {
    pub focus: DiveFocus,
    pub lanes_sel: usize,
    pub lanes_scroll: usize,
    pub branch: Option<String>,
    pub stream_scroll: usize,
    pub stream_follow: bool,
    pub visual: Option<usize>,
    pub expand_details: bool,
}

impl Default for DiveState {
    fn default() -> Self {
        Self {
            focus: DiveFocus::Stream,
            lanes_sel: 0,
            lanes_scroll: 0,
            branch: None,
            stream_scroll: 0,
            stream_follow: true,
            visual: None,
            expand_details: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HomeFocus {
    List,
    Composer,
    Form,
    Switcher,
    Filter,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomeState {
    pub focus: HomeFocus,
    pub cursor: usize,
    pub collapsed: Sections,
    pub switcher_cursor: usize,
    pub filter: String,
}

impl Default for HomeState {
    fn default() -> Self {
        Self {
            focus: HomeFocus::List,
            cursor: 0,
            collapsed: Sections::default(),
            switcher_cursor: 0,
            filter: String::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Home,
    Dive,
    Form,
    Switcher,
    Help,
    Rename,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RenameState {
    pub session: SessionId,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiState {
    pub screen: Screen,
    pub home: HomeState,
    pub dive: DiveState,
    pub dive_session: Option<SessionId>,
    pub dive_pending: Option<String>,
    pub dive_pending_prompt: Option<String>,
    pub composer: ComposerState,
    pub form: FormState,
    pub rename: RenameState,
    pub deck_order: Vec<String>,
    pub toast: Option<String>,
}

pub fn new_ui_state() -> UiState {
    UiState {
        screen: Screen::Home,
        home: HomeState::default(),
        dive: DiveState::default(),
        dive_session: None,
        dive_pending: None,
        dive_pending_prompt: None,
        composer: ComposerState::default(),
        form: FormState::default(),
        rename: RenameState::default(),
        deck_order: Vec::new(),
        toast: None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowRef {
    pub session: SessionId,
    pub section: SectionKind,
}

#[derive(Debug, Clone)]
pub struct Ctx {
    pub rows: Vec<RowRef>,
    pub working: Vec<SessionId>,
    pub oneoff: Vec<SessionId>,
    pub archive: Vec<SessionId>,
    pub cards: Vec<SessionId>,
    pub dive_session: Option<SessionId>,
    pub dive_lanes: Vec<String>,
    pub dive_has_review: bool,
    pub stream_total: usize,
    pub stream_viewport: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    None,
    Quit,
    Toast(String),
    ClearToast,
    Archive(SessionId),
    Unarchive(SessionId),
    ToggleBookmark(SessionId),
    ToggleSection(SectionKind),
    EnterSession(SessionId),
    Handoff(SessionId),
    ReviewLater(SessionId),
    OpenForm,
    Kill(SessionId),
    TogglePause(SessionId),
    CopyTranscript(SessionId),
    CopyRange {
        session: SessionId,
        start: usize,
        end: usize,
    },
    Rename(SessionId),
    RenameSubmit {
        session: SessionId,
        name: String,
    },
    Spawn {
        prompt: String,
        dir: String,
    },
    FollowUp {
        session: SessionId,
        prompt: String,
    },
    DiveBranch(String),
    FocusLanes,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Enter,
    Esc,
    Tab,
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Backspace,
    Ctrl(char),
    Super(char),
    Alt(char),
}

pub fn normalize(key: &KeyEvent) -> Key {
    let mods = key.modifiers;
    let ctrl = mods.contains(KeyModifiers::CONTROL);
    let sup = mods.contains(KeyModifiers::SUPER);
    let alt = mods.contains(KeyModifiers::ALT);
    let shift = mods.contains(KeyModifiers::SHIFT);
    match key.code {
        KeyCode::Enter => Key::Enter,
        KeyCode::Esc => Key::Esc,
        KeyCode::Backspace => Key::Backspace,
        KeyCode::Tab => Key::Tab,
        KeyCode::Up => Key::Up,
        KeyCode::Down => Key::Down,
        KeyCode::Left => Key::Left,
        KeyCode::Right => Key::Right,
        KeyCode::PageUp => Key::PageUp,
        KeyCode::PageDown => Key::PageDown,
        KeyCode::Char(c) => {
            if ctrl {
                Key::Ctrl(c)
            } else if sup {
                Key::Super(c)
            } else if alt {
                Key::Alt(c)
            } else {
                let c = if shift { apply_shift(c) } else { c };
                Key::Char(c)
            }
        }
        _ => Key::Char('\0'),
    }
}

// In CSI-u (kitty protocol) mode the terminal sends the base key code plus a
// SHIFT modifier, so crossterm never upper-cases the char for us. Apply the
// US-layout shift mapping ourselves. Idempotent for already-shifted chars.
fn apply_shift(c: char) -> char {
    match c {
        'a'..='z' => c.to_ascii_uppercase(),
        '1' => '!',
        '2' => '@',
        '3' => '#',
        '4' => '$',
        '5' => '%',
        '6' => '^',
        '7' => '&',
        '8' => '*',
        '9' => '(',
        '0' => ')',
        '-' => '_',
        '=' => '+',
        '[' => '{',
        ']' => '}',
        '\\' => '|',
        ';' => ':',
        '\'' => '"',
        ',' => '<',
        '.' => '>',
        '/' => '?',
        '`' => '~',
        other => other,
    }
}

pub fn is_archive_key(key: &KeyEvent, archive_both: bool) -> bool {
    key.code == KeyCode::Char('d')
        && (key.modifiers.contains(KeyModifiers::SUPER)
            || key.modifiers.contains(KeyModifiers::CONTROL))
        && (archive_both || key.modifiers.contains(KeyModifiers::SUPER))
}

fn edit(state: &mut ComposerState, key: &Key) {
    match key {
        Key::Char(c) if *c != '\0' => {
            state.text.insert(state.pos, *c);
            state.pos += 1;
        }
        Key::Backspace => {
            if state.pos > 0 {
                state.text.remove(state.pos - 1);
                state.pos -= 1;
            }
        }
        Key::Left => {
            state.pos = state.pos.saturating_sub(1);
        }
        Key::Right => {
            state.pos = (state.pos + 1).min(state.text.chars().count());
        }
        _ => {}
    }
}

pub fn handle_key(ui: &mut UiState, event: &KeyEvent, ctx: &Ctx) -> Effect {
    if event.kind == crossterm::event::KeyEventKind::Release {
        return Effect::None;
    }
    let key = normalize(event);
    match ui.screen {
        Screen::Form => handle_form(ui, &key),
        Screen::Switcher => handle_switcher(ui, &key, ctx),
        Screen::Help => handle_help(ui, &key),
        Screen::Rename => handle_rename(ui, &key),
        Screen::Dive => handle_dive(ui, &key, ctx),
        Screen::Home => handle_home(ui, &key, ctx),
    }
}

fn handle_rename(ui: &mut UiState, key: &Key) -> Effect {
    match key {
        Key::Enter => {
            let name = ui.rename.text.trim().to_string();
            if name.is_empty() {
                return Effect::None;
            }
            let session = ui.rename.session.clone();
            ui.screen = Screen::Home;
            ui.home.focus = HomeFocus::List;
            ui.rename = RenameState::default();
            Effect::RenameSubmit { session, name }
        }
        Key::Esc => {
            ui.screen = Screen::Home;
            ui.home.focus = HomeFocus::List;
            ui.rename = RenameState::default();
            Effect::None
        }
        Key::Char(c) if *c != '\0' => {
            ui.rename.text.push(*c);
            Effect::None
        }
        Key::Backspace => {
            ui.rename.text.pop();
            Effect::None
        }
        _ => Effect::None,
    }
}

fn handle_help(ui: &mut UiState, key: &Key) -> Effect {
    match key {
        Key::Esc | Key::Char('?') | Key::Char('q') => {
            ui.screen = Screen::Home;
            ui.home.focus = HomeFocus::List;
            Effect::None
        }
        _ => Effect::None,
    }
}

fn handle_home(ui: &mut UiState, key: &Key, ctx: &Ctx) -> Effect {
    match ui.home.focus {
        HomeFocus::Composer => match key {
            Key::Enter => {
                ui.screen = Screen::Form;
                ui.form.prompt = ui.composer.text.clone();
                Effect::OpenForm
            }
            Key::Esc => {
                ui.home.focus = HomeFocus::List;
                Effect::None
            }
            Key::Tab => {
                ui.screen = Screen::Switcher;
                ui.home.focus = HomeFocus::Switcher;
                Effect::None
            }
            k => {
                edit(&mut ui.composer, k);
                Effect::None
            }
        },
        HomeFocus::Filter => handle_home_filter(ui, key),
        HomeFocus::Form => Effect::None,
        HomeFocus::Switcher => Effect::None,
        HomeFocus::List => handle_home_list(ui, key, ctx),
    }
}

fn handle_home_filter(ui: &mut UiState, key: &Key) -> Effect {
    match key {
        Key::Char(c) if *c != '\0' => {
            ui.home.filter.push(*c);
            Effect::None
        }
        Key::Backspace => {
            ui.home.filter.pop();
            Effect::None
        }
        Key::Enter => {
            ui.home.focus = HomeFocus::List;
            Effect::None
        }
        Key::Esc => {
            ui.home.filter.clear();
            ui.home.focus = HomeFocus::List;
            Effect::None
        }
        _ => Effect::None,
    }
}

fn handle_home_list(ui: &mut UiState, key: &Key, ctx: &Ctx) -> Effect {
    let n = ctx.rows.len();
    match key {
        Key::PageUp => {
            ui.home.cursor = ui.home.cursor.saturating_sub(8);
            Effect::None
        }
        Key::PageDown => {
            if n > 0 {
                ui.home.cursor = (ui.home.cursor + 8).min(n - 1);
            }
            Effect::None
        }
        Key::Up | Key::Char('k') => {
            ui.home.cursor = ui.home.cursor.saturating_sub(1);
            Effect::None
        }
        Key::Down | Key::Char('j') => {
            if n > 0 && ui.home.cursor + 1 < n {
                ui.home.cursor += 1;
            }
            Effect::None
        }
        Key::Enter => {
            let Some(row) = ctx.rows.get(ui.home.cursor) else {
                return Effect::None;
            };
            match row.section {
                // Entering a card dives into the session for full context;
                // handoff to a terminal happens from the dive with `h`.
                SectionKind::Deck => Effect::EnterSession(row.session.clone()),
                SectionKind::Working | SectionKind::OneOff => {
                    Effect::EnterSession(row.session.clone())
                }
                SectionKind::Archive => Effect::Toast("archived — Cmd+D to restore".into()),
            }
        }
        Key::Char('b') => {
            let Some(row) = ctx.rows.get(ui.home.cursor) else {
                return Effect::None;
            };
            match row.section {
                SectionKind::Working | SectionKind::OneOff => {
                    Effect::ToggleBookmark(row.session.clone())
                }
                _ => Effect::None,
            }
        }
        Key::Char('r') => {
            let Some(row) = ctx.rows.get(ui.home.cursor) else {
                return Effect::None;
            };
            if row.section == SectionKind::Deck {
                Effect::ReviewLater(row.session.clone())
            } else {
                Effect::None
            }
        }
        Key::Char('x') => {
            let Some(row) = ctx.rows.get(ui.home.cursor) else {
                return Effect::None;
            };
            match row.section {
                SectionKind::Working | SectionKind::OneOff | SectionKind::Deck => {
                    Effect::Kill(row.session.clone())
                }
                SectionKind::Archive => Effect::None,
            }
        }
        Key::Char('e') => {
            let Some(row) = ctx.rows.get(ui.home.cursor) else {
                return Effect::None;
            };
            Effect::Rename(row.session.clone())
        }
        Key::Char('1') => Effect::ToggleSection(SectionKind::Working),
        Key::Char('2') => Effect::ToggleSection(SectionKind::OneOff),
        Key::Char('3') => Effect::ToggleSection(SectionKind::Archive),
        Key::Char('q') => Effect::Quit,
        Key::Char('n') => Effect::OpenForm,
        Key::Char('/') => {
            ui.home.focus = HomeFocus::Filter;
            Effect::None
        }
        Key::Char('?') => {
            ui.screen = Screen::Help;
            Effect::None
        }
        Key::Char('i') => {
            ui.home.focus = HomeFocus::Composer;
            Effect::None
        }
        Key::Tab => {
            ui.screen = Screen::Switcher;
            ui.home.focus = HomeFocus::Switcher;
            Effect::None
        }
        Key::Ctrl('c') => Effect::Quit,
        Key::Super('d') | Key::Ctrl('d') => {
            let Some(row) = ctx.rows.get(ui.home.cursor) else {
                return Effect::None;
            };
            match row.section {
                SectionKind::Working | SectionKind::OneOff => Effect::Archive(row.session.clone()),
                SectionKind::Archive => Effect::Unarchive(row.session.clone()),
                SectionKind::Deck => Effect::None,
            }
        }
        _ => Effect::None,
    }
}

fn handle_switcher(ui: &mut UiState, key: &Key, ctx: &Ctx) -> Effect {
    let sessions = ctx.working.iter().chain(ctx.oneoff.iter());
    let count = sessions.clone().count();
    match key {
        Key::Up | Key::Char('k') => {
            ui.home.switcher_cursor = ui.home.switcher_cursor.saturating_sub(1);
            Effect::None
        }
        Key::Down | Key::Char('j') => {
            if count > 0 && ui.home.switcher_cursor + 1 < count {
                ui.home.switcher_cursor += 1;
            }
            Effect::None
        }
        Key::Enter | Key::Tab => {
            let all: Vec<&SessionId> = ctx.working.iter().chain(ctx.oneoff.iter()).collect();
            let Some(sid) = all.get(ui.home.switcher_cursor) else {
                return Effect::None;
            };
            ui.screen = Screen::Home;
            ui.home.focus = HomeFocus::List;
            Effect::EnterSession((*sid).clone())
        }
        Key::Esc => {
            ui.screen = Screen::Home;
            ui.home.focus = HomeFocus::List;
            Effect::None
        }
        _ => Effect::None,
    }
}

pub fn scroll_stream(ui: &mut UiState, key: &Key, ctx: &Ctx) {
    // Offset from the bottom (0 = following the latest). Each press scrolls
    // the window immediately by one row.
    let max_start = ctx.stream_total.saturating_sub(ctx.stream_viewport);
    let s = if ui.dive.stream_follow {
        0
    } else {
        ui.dive.stream_scroll.min(max_start)
    };
    let new = match key {
        Key::Up | Key::Char('k') => (s + 1).min(max_start),
        Key::Down | Key::Char('j') => s.saturating_sub(1),
        Key::PageUp => (s + 10).min(max_start),
        Key::PageDown => s.saturating_sub(10),
        _ => s,
    };
    ui.dive.stream_scroll = new;
    ui.dive.stream_follow = new == 0;
}

/// Keep the selected lane inside the visible lanes window after the cursor
/// moves, scrolling the window as needed.
fn keep_lane_sel_in_view(ui: &mut UiState) {
    let visible = super::swimlanes::LANES_VISIBLE_ROWS;
    if ui.dive.lanes_sel < ui.dive.lanes_scroll {
        ui.dive.lanes_scroll = ui.dive.lanes_sel;
    } else if ui.dive.lanes_sel >= ui.dive.lanes_scroll + visible {
        ui.dive.lanes_scroll = ui.dive.lanes_sel + 1 - visible;
    }
}

fn handle_dive(ui: &mut UiState, key: &Key, ctx: &Ctx) -> Effect {
    let session = ui.dive_session.clone().or_else(|| ctx.dive_session.clone());
    if session.is_none() && ui.dive_pending.is_none() {
        return Effect::None;
    }
    match ui.dive.focus {
        DiveFocus::Composer => match key {
            Key::Enter => {
                let prompt = ui.composer.text.clone();
                ui.composer.text.clear();
                ui.composer.pos = 0;
                ui.dive.focus = DiveFocus::Stream;
                if let Some(dir) = ui.dive_pending.clone() {
                    ui.dive_pending = None;
                    Effect::Spawn { prompt, dir }
                } else if let Some(sid) = session {
                    Effect::FollowUp {
                        session: sid,
                        prompt,
                    }
                } else {
                    Effect::None
                }
            }
            Key::Esc => {
                ui.dive.focus = DiveFocus::Stream;
                Effect::None
            }
            k => {
                // With nothing typed, navigation keys scroll the stream and `c`
                // copies the transcript, instead of inserting.
                if ui.composer.text.is_empty() {
                    match k {
                        Key::Char('j')
                        | Key::Char('k')
                        | Key::Up
                        | Key::Down
                        | Key::PageUp
                        | Key::PageDown => {
                            scroll_stream(ui, k, ctx);
                        }
                        Key::Char('c') => {
                            if let Some(sid) = &session {
                                return Effect::CopyTranscript(sid.clone());
                            }
                        }
                        _ => edit(&mut ui.composer, k),
                    }
                } else {
                    edit(&mut ui.composer, k);
                }
                Effect::None
            }
        },
        DiveFocus::Lanes => match key {
            Key::Up | Key::Char('k') => {
                ui.dive.lanes_sel = ui.dive.lanes_sel.saturating_sub(1);
                keep_lane_sel_in_view(ui);
                Effect::None
            }
            Key::Down | Key::Char('j') => {
                if !ctx.dive_lanes.is_empty() && ui.dive.lanes_sel + 1 < ctx.dive_lanes.len() {
                    ui.dive.lanes_sel += 1;
                }
                keep_lane_sel_in_view(ui);
                Effect::None
            }
            Key::PageUp => {
                ui.dive.lanes_sel = ui.dive.lanes_sel.saturating_sub(5);
                keep_lane_sel_in_view(ui);
                Effect::None
            }
            Key::PageDown => {
                if !ctx.dive_lanes.is_empty() {
                    ui.dive.lanes_sel = (ui.dive.lanes_sel + 5).min(ctx.dive_lanes.len() - 1);
                }
                keep_lane_sel_in_view(ui);
                Effect::None
            }
            Key::Enter => {
                let id = ctx.dive_lanes.get(ui.dive.lanes_sel).cloned();
                match id {
                    Some(id) => Effect::DiveBranch(id),
                    None => Effect::None,
                }
            }
            Key::Ctrl('g') => {
                ui.dive.focus = DiveFocus::Stream;
                Effect::None
            }
            Key::Char('i') => {
                ui.dive.focus = DiveFocus::Composer;
                Effect::None
            }
            Key::Char('x') => match &session {
                Some(sid) => Effect::Kill(sid.clone()),
                None => Effect::None,
            },
            Key::Char('p') => match &session {
                Some(sid) => Effect::TogglePause(sid.clone()),
                None => Effect::None,
            },
            _ => Effect::None,
        },
        DiveFocus::Stream => match key {
            Key::PageUp | Key::PageDown | Key::Up | Key::Down | Key::Char('k') | Key::Char('j') => {
                scroll_stream(ui, key, ctx);
                Effect::None
            }
            Key::Char('v') => {
                // Anchor at the newest message (end of chat); k/j extend the
                // selection backward/forward from there.
                let last = ctx.stream_total.saturating_sub(1);
                ui.dive.stream_follow = true;
                ui.dive.stream_scroll = 0;
                ui.dive.visual = Some(last);
                Effect::None
            }
            Key::Char('y') => {
                let Some(anchor) = ui.dive.visual else {
                    return Effect::None;
                };
                let last = ctx.stream_total.saturating_sub(1);
                let max_start = ctx.stream_total.saturating_sub(ctx.stream_viewport);
                let cur = if ui.dive.stream_follow {
                    last
                } else {
                    last.saturating_sub(ui.dive.stream_scroll.min(max_start))
                };
                let Some(sid) = session else {
                    return Effect::None;
                };
                ui.dive.visual = None;
                Effect::CopyRange {
                    session: sid,
                    start: anchor,
                    end: cur,
                }
            }
            Key::Esc => {
                if ui.dive.visual.is_some() {
                    // Cancel visual selection first; a second Esc leaves the dive.
                    ui.dive.visual = None;
                    Effect::None
                } else if ui.dive.branch.is_some() {
                    // Exit the subagent branch view next; a final Esc leaves.
                    ui.dive.branch = None;
                    ui.dive.stream_follow = true;
                    ui.dive.stream_scroll = 0;
                    Effect::None
                } else {
                    ui.screen = Screen::Home;
                    ui.home.focus = HomeFocus::List;
                    ui.dive_session = None;
                    Effect::None
                }
            }
            Key::Ctrl('g') => Effect::FocusLanes,
            Key::Char('i') => {
                ui.dive.focus = DiveFocus::Composer;
                Effect::None
            }
            Key::Char('h') => match &session {
                Some(sid) => Effect::Handoff(sid.clone()),
                None => Effect::None,
            },
            Key::Char('c') => match &session {
                Some(sid) => Effect::CopyTranscript(sid.clone()),
                None => Effect::None,
            },
            Key::Char('x') => match &session {
                Some(sid) => Effect::Kill(sid.clone()),
                None => Effect::None,
            },
            Key::Char('p') => match &session {
                Some(sid) => Effect::TogglePause(sid.clone()),
                None => Effect::None,
            },
            Key::Char('e') => {
                ui.dive.expand_details = !ui.dive.expand_details;
                Effect::None
            }
            Key::Char('?') => {
                ui.screen = Screen::Help;
                Effect::None
            }
            _ => Effect::None,
        },
    }
}

fn handle_form(ui: &mut UiState, key: &Key) -> Effect {
    match key {
        Key::Enter => {
            let dir = ui.form.dir.trim().to_string();
            if dir.is_empty() {
                ui.form.error = Some("directory is required".into());
                return Effect::None;
            }
            if !crate::ui::complete::is_valid_dir(&dir) {
                ui.form.error = Some(format!("not a directory: {dir}"));
                return Effect::None;
            }
            Effect::Spawn {
                prompt: ui.form.prompt.clone(),
                dir,
            }
        }
        Key::Esc => {
            ui.screen = Screen::Home;
            ui.home.focus = HomeFocus::List;
            Effect::None
        }
        Key::Tab => {
            if let Some(c) = ui.form.candidates.get(ui.form.cand_idx) {
                ui.form.dir = c.clone();
                ui.form.candidates = crate::ui::complete::candidates(&ui.form.dir);
                ui.form.cand_idx = 0;
                ui.form.error = None;
            }
            Effect::None
        }
        Key::Down => {
            if !ui.form.candidates.is_empty() {
                ui.form.cand_idx = (ui.form.cand_idx + 1) % ui.form.candidates.len();
            }
            Effect::None
        }
        Key::Up => {
            if !ui.form.candidates.is_empty() {
                ui.form.cand_idx =
                    (ui.form.cand_idx + ui.form.candidates.len() - 1) % ui.form.candidates.len();
            }
            Effect::None
        }
        Key::Backspace => {
            ui.form.dir.pop();
            ui.form.candidates = crate::ui::complete::candidates(&ui.form.dir);
            ui.form.cand_idx = 0;
            ui.form.error = None;
            Effect::None
        }
        Key::Char(c) if *c != '\0' => {
            ui.form.dir.push(*c);
            ui.form.candidates = crate::ui::complete::candidates(&ui.form.dir);
            ui.form.cand_idx = 0;
            ui.form.error = None;
            Effect::None
        }
        _ => Effect::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    fn key(code: KeyCode, mods: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, mods)
    }

    fn ctx() -> Ctx {
        Ctx {
            rows: vec![
                RowRef {
                    session: "s2".into(),
                    section: SectionKind::Deck,
                },
                RowRef {
                    session: "s1".into(),
                    section: SectionKind::Working,
                },
                RowRef {
                    session: "s3".into(),
                    section: SectionKind::OneOff,
                },
            ],
            working: vec!["s1".into()],
            oneoff: vec!["s3".into()],
            archive: vec![],
            cards: vec!["s2".into()],
            dive_session: None,
            dive_lanes: vec![],
            dive_has_review: false,
            stream_total: 100,
            stream_viewport: 20,
        }
    }

    #[test]
    fn working_enter_dives() {
        let mut ui = new_ui_state();
        ui.home.cursor = 1;
        let effect = handle_key(&mut ui, &key(KeyCode::Enter, KeyModifiers::NONE), &ctx());
        assert!(matches!(effect, Effect::EnterSession(id) if id == "s1"));
    }

    #[test]
    fn bookmark_toggles_on_working_row() {
        let mut ui = new_ui_state();
        ui.home.cursor = 1;
        let effect = handle_key(
            &mut ui,
            &key(KeyCode::Char('b'), KeyModifiers::NONE),
            &ctx(),
        );
        assert!(matches!(effect, Effect::ToggleBookmark(id) if id == "s1"));
    }

    #[test]
    fn archive_key_archives_working_row() {
        let mut ui = new_ui_state();
        ui.home.cursor = 1;
        let k = key(KeyCode::Char('d'), KeyModifiers::CONTROL);
        assert!(is_archive_key(&k, true));
        let effect = handle_key(&mut ui, &k, &ctx());
        assert!(matches!(effect, Effect::Archive(id) if id == "s1"));
    }

    #[test]
    fn section_toggles() {
        let mut ui = new_ui_state();
        let effect = handle_key(
            &mut ui,
            &key(KeyCode::Char('1'), KeyModifiers::NONE),
            &ctx(),
        );
        assert!(matches!(
            effect,
            Effect::ToggleSection(SectionKind::Working)
        ));
    }

    #[test]
    fn review_later_on_deck_row() {
        let mut ui = new_ui_state();
        let effect = handle_key(
            &mut ui,
            &key(KeyCode::Char('r'), KeyModifiers::NONE),
            &ctx(),
        );
        assert!(matches!(effect, Effect::ReviewLater(id) if id == "s2"));
    }

    #[test]
    fn dive_follow_up() {
        let mut ui = new_ui_state();
        ui.screen = Screen::Dive;
        ui.dive.focus = DiveFocus::Composer;
        ui.dive_session = Some("s1".into());
        ui.composer.text = "go on".into();
        ui.composer.pos = 5;
        let effect = handle_key(&mut ui, &key(KeyCode::Enter, KeyModifiers::NONE), &ctx());
        assert!(
            matches!(effect, Effect::FollowUp { session, prompt } if session == "s1" && prompt == "go on")
        );
    }

    #[test]
    fn release_events_are_ignored() {
        use crossterm::event::KeyEventKind;
        let mut ui = new_ui_state();
        let press = handle_key(
            &mut ui,
            &KeyEvent::new_with_kind(KeyCode::Down, KeyModifiers::NONE, KeyEventKind::Press),
            &ctx(),
        );
        assert_eq!(press, Effect::None);
        assert_eq!(ui.home.cursor, 1);
        let release = handle_key(
            &mut ui,
            &KeyEvent::new_with_kind(KeyCode::Down, KeyModifiers::NONE, KeyEventKind::Release),
            &ctx(),
        );
        assert_eq!(release, Effect::None);
        assert_eq!(ui.home.cursor, 1);
    }

    #[test]
    fn collapse_toggles_not_held() {
        use crossterm::event::KeyEventKind;
        let mut ui = new_ui_state();
        let press = handle_key(
            &mut ui,
            &KeyEvent::new_with_kind(KeyCode::Char('1'), KeyModifiers::NONE, KeyEventKind::Press),
            &ctx(),
        );
        assert!(matches!(press, Effect::ToggleSection(SectionKind::Working)));
        let release = handle_key(
            &mut ui,
            &KeyEvent::new_with_kind(
                KeyCode::Char('1'),
                KeyModifiers::NONE,
                KeyEventKind::Release,
            ),
            &ctx(),
        );
        assert_eq!(release, Effect::None);
    }

    #[test]
    fn vim_jk_moves_cursor() {
        let mut ui = new_ui_state();
        let j = handle_key(
            &mut ui,
            &key(KeyCode::Char('j'), KeyModifiers::NONE),
            &ctx(),
        );
        assert_eq!(j, Effect::None);
        assert_eq!(ui.home.cursor, 1);
        let k = handle_key(
            &mut ui,
            &key(KeyCode::Char('k'), KeyModifiers::NONE),
            &ctx(),
        );
        assert_eq!(k, Effect::None);
        assert_eq!(ui.home.cursor, 0);
    }

    #[test]
    fn slash_focuses_filter() {
        let mut ui = new_ui_state();
        let effect = handle_key(
            &mut ui,
            &key(KeyCode::Char('/'), KeyModifiers::NONE),
            &ctx(),
        );
        assert_eq!(effect, Effect::None);
        assert_eq!(ui.home.focus, HomeFocus::Filter);
        let c = handle_key(
            &mut ui,
            &key(KeyCode::Char('a'), KeyModifiers::NONE),
            &ctx(),
        );
        assert_eq!(c, Effect::None);
        assert_eq!(ui.home.filter, "a");
        let esc = handle_key(&mut ui, &key(KeyCode::Esc, KeyModifiers::NONE), &ctx());
        assert_eq!(esc, Effect::None);
        assert_eq!(ui.home.focus, HomeFocus::List);
        assert_eq!(ui.home.filter, "");
    }

    #[test]
    fn question_opens_help() {
        let mut ui = new_ui_state();
        let effect = handle_key(
            &mut ui,
            &key(KeyCode::Char('?'), KeyModifiers::NONE),
            &ctx(),
        );
        assert_eq!(effect, Effect::None);
        assert_eq!(ui.screen, Screen::Help);
        let esc = handle_key(&mut ui, &key(KeyCode::Esc, KeyModifiers::NONE), &ctx());
        assert_eq!(esc, Effect::None);
        assert_eq!(ui.screen, Screen::Home);
    }

    #[test]
    fn n_opens_new_session_form() {
        let mut ui = new_ui_state();
        let effect = handle_key(
            &mut ui,
            &key(KeyCode::Char('n'), KeyModifiers::NONE),
            &ctx(),
        );
        assert!(matches!(effect, Effect::OpenForm));
    }

    #[test]
    fn e_renames_and_submits() {
        let mut ui = new_ui_state();
        ui.home.cursor = 1;
        let effect = handle_key(
            &mut ui,
            &key(KeyCode::Char('e'), KeyModifiers::NONE),
            &ctx(),
        );
        assert!(matches!(effect, Effect::Rename(id) if id == "s1"));

        ui.screen = Screen::Rename;
        ui.rename.session = "s1".into();
        ui.rename.text = "".into();
        handle_key(
            &mut ui,
            &key(KeyCode::Char('x'), KeyModifiers::NONE),
            &ctx(),
        );
        let submit = handle_key(&mut ui, &key(KeyCode::Enter, KeyModifiers::NONE), &ctx());
        assert!(
            matches!(submit, Effect::RenameSubmit { session, name } if session == "s1" && name == "x")
        );
        assert_eq!(ui.screen, Screen::Home);
    }

    #[test]
    fn shift_produces_uppercase_in_dir_field() {
        let mut ui = new_ui_state();
        ui.screen = Screen::Form;
        let shift_a = handle_key(
            &mut ui,
            &key(KeyCode::Char('a'), KeyModifiers::SHIFT),
            &ctx(),
        );
        assert_eq!(shift_a, Effect::None);
        assert_eq!(ui.form.dir, "A");
        let shift_2 = handle_key(
            &mut ui,
            &key(KeyCode::Char('2'), KeyModifiers::SHIFT),
            &ctx(),
        );
        assert_eq!(shift_2, Effect::None);
        assert_eq!(ui.form.dir, "A@");
        let plain = handle_key(
            &mut ui,
            &key(KeyCode::Char('b'), KeyModifiers::NONE),
            &ctx(),
        );
        assert_eq!(plain, Effect::None);
        assert_eq!(ui.form.dir, "A@b");
    }

    #[test]
    fn dive_composer_spawns_pending_new_session() {
        let mut ui = new_ui_state();
        ui.screen = Screen::Dive;
        ui.dive.focus = DiveFocus::Composer;
        ui.dive_pending = Some("/work/x".into());
        ui.composer.text = "start the audit".into();
        ui.composer.pos = 14;
        let effect = handle_key(&mut ui, &key(KeyCode::Enter, KeyModifiers::NONE), &ctx());
        assert!(
            matches!(effect, Effect::Spawn { prompt, dir } if prompt == "start the audit" && dir == "/work/x")
        );
        assert_eq!(ui.dive_pending, None);
    }

    #[test]
    fn stream_jk_scrolls() {
        let mut ui = new_ui_state();
        ui.screen = Screen::Dive;
        ui.dive.focus = DiveFocus::Stream;
        ui.dive_session = Some("s1".into());
        assert!(ui.dive.stream_follow);
        // k scrolls up (older): leaves follow, pinned one row above the latest.
        handle_key(
            &mut ui,
            &key(KeyCode::Char('k'), KeyModifiers::NONE),
            &ctx(),
        );
        assert!(!ui.dive.stream_follow);
        assert_eq!(ui.dive.stream_scroll, 1); // one row off the bottom
        // j scrolls down (newer): back to following the latest.
        handle_key(
            &mut ui,
            &key(KeyCode::Char('j'), KeyModifiers::NONE),
            &ctx(),
        );
        assert!(ui.dive.stream_follow);
        // Arrow keys behave the same.
        handle_key(&mut ui, &key(KeyCode::Up, KeyModifiers::NONE), &ctx());
        assert!(!ui.dive.stream_follow);
        handle_key(&mut ui, &key(KeyCode::Down, KeyModifiers::NONE), &ctx());
        assert!(ui.dive.stream_follow);
    }

    #[test]
    fn visual_mode_copies_selection() {
        let mut ui = new_ui_state();
        ui.screen = Screen::Dive;
        ui.dive.focus = DiveFocus::Stream;
        ui.dive_session = Some("s1".into());
        // Enter visual at the bottom (cursor = max_start = 80).
        handle_key(
            &mut ui,
            &key(KeyCode::Char('v'), KeyModifiers::NONE),
            &ctx(),
        );
        assert_eq!(ui.dive.visual, Some(99));
        // Move up 3 lines.
        handle_key(
            &mut ui,
            &key(KeyCode::Char('k'), KeyModifiers::NONE),
            &ctx(),
        );
        handle_key(
            &mut ui,
            &key(KeyCode::Char('k'), KeyModifiers::NONE),
            &ctx(),
        );
        handle_key(
            &mut ui,
            &key(KeyCode::Char('k'), KeyModifiers::NONE),
            &ctx(),
        );
        assert_eq!(ui.dive.stream_scroll, 3);
        // yank copies rows 96..99 (cursor = last(99) - scroll(3)).
        let effect = handle_key(
            &mut ui,
            &key(KeyCode::Char('y'), KeyModifiers::NONE),
            &ctx(),
        );
        assert!(
            matches!(effect, Effect::CopyRange { start, end, .. } if start.min(end) == 96 && start.max(end) == 99)
        );
        assert_eq!(ui.dive.visual, None);
    }

    #[test]
    fn tab_completes_selected_dir() {
        let mut ui = new_ui_state();
        ui.screen = Screen::Form;
        ui.form.dir = "/work/my".into();
        ui.form.candidates = vec!["/work/myproj/".into(), "/work/mylib/".into()];
        ui.form.cand_idx = 1;
        let effect = handle_key(&mut ui, &key(KeyCode::Tab, KeyModifiers::NONE), &ctx());
        assert_eq!(effect, Effect::None);
        assert_eq!(ui.form.dir, "/work/mylib/");
    }
}
