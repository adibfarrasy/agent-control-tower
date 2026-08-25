#![allow(dead_code)]

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState, Wrap};

use crate::model::event::{Event, Risk, SessionId, StoredEvent, Timestamp};
use crate::model::session::{EventExt, SessionStatus, Snapshot, elapsed_label};

use super::deck::deck_edges;
use super::deck::deck_lines;
use super::keys::{HomeFocus, RowRef, SectionKind, Sections, UiState};
use super::theme::Palette;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardRow {
    pub id: String,
    pub session: SessionId,
    pub name: String,
    pub action: String,
    pub risk: Risk,
    pub dir: String,
    pub elapsed: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRow {
    pub session: SessionId,
    pub name: String,
    pub dir: String,
    pub summary: String,
    pub elapsed: String,
}

#[derive(Debug, Clone, Default)]
pub struct HomeView {
    pub cards: Vec<CardRow>,
    pub working: Vec<SessionRow>,
    pub oneoff: Vec<SessionRow>,
    pub archive: Vec<SessionRow>,
}

fn latest_summary(snap: &Snapshot, events: &[StoredEvent], session: &SessionId) -> String {
    let status = snap
        .sessions
        .iter()
        .find(|s| &s.id == session)
        .map(|s| s.status);
    match status {
        Some(SessionStatus::Ended) => events
            .iter()
            .rev()
            .find(|st| {
                st.event.session() == *session
                    && matches!(st.event, Event::Result { .. } | Event::Error { .. })
            })
            .map(|st| match &st.event {
                Event::Result { text, .. } | Event::Error { text, .. } => text.clone(),
                _ => String::new(),
            })
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| "ended".to_string()),
        _ => "running…".to_string(),
    }
}

pub fn build_view(snap: &Snapshot, events: &[StoredEvent], now: Timestamp) -> HomeView {
    let mut view = HomeView::default();
    // Sessions with an unresolved review card show as the card, not in the
    // Working/One-off/Archive lists, so they never appear twice.
    let with_cards: std::collections::HashSet<SessionId> = snap
        .review_cards
        .iter()
        .map(|c| c.session.clone())
        .collect();
    for card in &snap.review_cards {
        view.cards.push(CardRow {
            id: card.id.clone(),
            session: card.session.clone(),
            name: card.name.clone(),
            action: card.action.clone(),
            risk: card.risk,
            dir: card.dir.clone(),
            elapsed: elapsed_label(now.saturating_sub(card.elapsed), now),
        });
    }
    for s in &snap.sessions {
        if with_cards.contains(&s.id) {
            continue;
        }
        let row = SessionRow {
            session: s.id.clone(),
            name: s.name.clone(),
            dir: s.dir.clone(),
            summary: latest_summary(snap, events, &s.id),
            elapsed: elapsed_label(s.last_activity, now),
        };
        match s.kind {
            crate::model::session::SessionKind::Working => view.working.push(row),
            crate::model::session::SessionKind::OneOff => view.oneoff.push(row),
            crate::model::session::SessionKind::Archived => view.archive.push(row),
        }
    }
    view
}

fn matches_filter(filter: &str, fields: &[&str]) -> bool {
    if filter.is_empty() {
        return true;
    }
    let f = filter.to_lowercase();
    fields.iter().any(|s| s.to_lowercase().contains(&f))
}

pub fn visible_rows(view: &HomeView, collapsed: &Sections, filter: &str) -> Vec<RowRef> {
    let mut rows = Vec::new();
    // The deck is one selectable row: the front card. Enter on it dives in.
    if let Some(card) = view.cards.first()
        && matches_filter(filter, &[&card.name, &card.action, &card.dir])
    {
        rows.push(RowRef {
            session: card.session.clone(),
            section: SectionKind::Deck,
        });
    }
    if !collapsed.working {
        for r in &view.working {
            if matches_filter(filter, &[&r.name, &r.summary, &r.dir]) {
                rows.push(RowRef {
                    session: r.session.clone(),
                    section: SectionKind::Working,
                });
            }
        }
    }
    if !collapsed.oneoff {
        for r in &view.oneoff {
            if matches_filter(filter, &[&r.name, &r.summary, &r.dir]) {
                rows.push(RowRef {
                    session: r.session.clone(),
                    section: SectionKind::OneOff,
                });
            }
        }
    }
    if !collapsed.archive {
        for r in &view.archive {
            if matches_filter(filter, &[&r.name, &r.summary, &r.dir]) {
                rows.push(RowRef {
                    session: r.session.clone(),
                    section: SectionKind::Archive,
                });
            }
        }
    }
    rows
}

fn section_header(name: &str, count: usize, collapsed: bool, pal: &Palette) -> Line<'static> {
    let mark = if collapsed { "[+]" } else { "[−]" };
    Line::from(Span::styled(
        format!("{mark} {name} ({count})"),
        Style::default().fg(pal.accent).add_modifier(Modifier::BOLD),
    ))
}

pub fn render_home(frame: &mut Frame, area: Rect, view: &HomeView, ui: &UiState, pal: &Palette) {
    let [header, body, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Fill(1),
        Constraint::Length(1),
    ])
    .areas(area);
    frame.render_widget(
        Paragraph::new(" Agent Control Tower ").style(Style::default().fg(pal.accent)),
        header,
    );

    let mut lines: Vec<Line> = Vec::new();
    let mut selected_line: Option<usize> = None;
    // No surrounding panel border (the reference keeps cards standalone), so
    // content spans the full body width minus the scrollbar column when it's
    // needed. Line count is width-independent, so we can decide overflow first.
    let body_lines = body.height as usize;
    let count_section =
        |items: &[SessionRow], collapsed: bool| if collapsed { 0 } else { items.len() };
    let card_rows = if view.cards.is_empty() {
        0
    } else {
        6 + view.cards.len().saturating_sub(1).min(2)
    };
    let none_lines = [
        (!view.working.is_empty() && ui.home.collapsed.working),
        (!view.oneoff.is_empty() && ui.home.collapsed.oneoff),
        (!view.archive.is_empty() && ui.home.collapsed.archive),
    ]
    .iter()
    .filter(|x| **x)
    .count();
    let sections_rows = count_section(&view.working, ui.home.collapsed.working)
        + count_section(&view.oneoff, ui.home.collapsed.oneoff)
        + count_section(&view.archive, ui.home.collapsed.archive);
    let total_est = 1 + card_rows + 3 + none_lines + sections_rows;
    let overflow = total_est > body_lines;
    let card_w = body.width.saturating_sub(if overflow { 1 } else { 0 }) as usize;
    if !view.cards.is_empty() {
        lines.push(
            Line::raw(format!("Need Your Review ({})", view.cards.len()))
                .style(Style::default().fg(pal.accent).add_modifier(Modifier::BOLD)),
        );
        if ui.home.cursor == 0 {
            // deck_lines[1] is the name row.
            selected_line = Some(lines.len() + 1);
        }
        for l in deck_lines(&view.cards[0], card_w, ui.home.cursor == 0, pal) {
            lines.push(l);
        }
        for l in deck_edges(view.cards.len(), card_w, pal) {
            lines.push(l);
        }
    } else {
        lines.push(Line::raw("Need Your Review (0)").style(Style::default().fg(pal.dim)));
    }
    let section = |title: &str,
                   items: &[SessionRow],
                   collapsed: bool,
                   start_idx: usize,
                   base: usize,
                   selected_line: &mut Option<usize>| {
        let mut out: Vec<Line> = vec![section_header(title, items.len(), collapsed, pal)];
        if !collapsed {
            if items.is_empty() {
                out.push(Line::raw("  none").style(Style::default().fg(pal.dim)));
            } else {
                for (i, item) in items.iter().enumerate() {
                    let idx = start_idx + i;
                    let selected = ui.home.focus == HomeFocus::List && ui.home.cursor == idx;
                    if selected {
                        *selected_line = Some(base + out.len());
                    }
                    let arrow = if selected { "▸" } else { " " };
                    let text = format!(
                        "{arrow} {name} — {summary} · {elapsed}",
                        name = trunc(&item.name, 24),
                        summary = trunc(&item.summary, 40),
                        elapsed = item.elapsed
                    );
                    out.push(Line::raw(text).style(if selected {
                        Style::default().bg(pal.accent).fg(Color::Black)
                    } else {
                        Style::default()
                    }));
                }
            }
        }
        out
    };

    // Row indices must match `visible_rows`: only non-collapsed sections
    // contribute their item count to the running cursor index.
    let mut idx = if view.cards.is_empty() { 0 } else { 1 };
    for (title, items, collapsed) in [
        ("Working", &view.working, ui.home.collapsed.working),
        ("One-off", &view.oneoff, ui.home.collapsed.oneoff),
        ("Archive", &view.archive, ui.home.collapsed.archive),
    ] {
        let out = section(
            title,
            items,
            collapsed,
            idx,
            lines.len(),
            &mut selected_line,
        );
        idx += count_section(items, collapsed);
        lines.extend(out);
    }

    // Scroll so the selected row stays visible; PgUp/PgDn move the cursor and
    // the window follows it.
    let total = lines.len();
    let mut scroll = 0usize;
    if let Some(sl) = selected_line
        && sl >= scroll + body_lines
    {
        scroll = sl.saturating_sub(body_lines).saturating_add(1);
    }
    scroll = scroll.min(total.saturating_sub(body_lines));
    let (start, end) = if total > body_lines {
        (scroll, scroll + body_lines)
    } else {
        (0, total)
    };
    let rendered = Paragraph::new(lines[start..end].to_vec()).wrap(Wrap { trim: false });
    if overflow {
        let [content_area, sb_area] =
            Layout::horizontal([Constraint::Fill(1), Constraint::Length(1)]).areas(body);
        frame.render_widget(rendered, content_area);
        let sb = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(Some("↑"))
            .end_symbol(Some("↓"));
        let mut state = ScrollbarState::new(total)
            .position(scroll)
            .viewport_content_length(body_lines);
        frame.render_stateful_widget(sb, sb_area, &mut state);
    } else {
        frame.render_widget(rendered, body);
    }

    let footer_text = if ui.home.focus == HomeFocus::Filter {
        format!("/{}█", ui.home.filter)
    } else {
        "? help".to_string()
    };
    frame.render_widget(
        Paragraph::new(footer_text).style(Style::default().fg(pal.accent)),
        footer,
    );
}

pub fn render_form(frame: &mut Frame, area: Rect, ui: &UiState, pal: &Palette) {
    let dir_line = format!("directory › {}{}", ui.form.dir, "█");
    let mut lines = vec![Line::raw(dir_line).style(Style::default().fg(pal.accent))];
    for (i, c) in ui.form.candidates.iter().enumerate().take(8) {
        let mark = if i == ui.form.cand_idx { "▸" } else { " " };
        lines.push(
            Line::raw(format!("   {mark} {c}")).style(if i == ui.form.cand_idx {
                Style::default().fg(pal.accent)
            } else {
                Style::default().fg(pal.dim)
            }),
        );
    }
    if let Some(err) = &ui.form.error {
        lines.push(Line::raw(format!("   ✗ {err}")).style(Style::default().fg(pal.danger)));
    }
    lines.push(
        Line::raw("   pick a project directory — claude will run there")
            .style(Style::default().fg(pal.dim)),
    );
    lines.push(
        Line::raw("   Tab/↑↓ cycle matches · Enter spawn · Esc cancel")
            .style(Style::default().fg(pal.dim)),
    );
    let para = Paragraph::new(lines).block(
        Block::bordered()
            .title(" new session — context directory ")
            .border_style(Style::default().fg(pal.accent)),
    );
    frame.render_widget(para, area);
}

pub fn render_rename(frame: &mut Frame, area: Rect, ui: &UiState, pal: &Palette) {
    let lines = vec![
        Line::raw(format!("name › {}{}", ui.rename.text, "█"))
            .style(Style::default().fg(pal.accent)),
        Line::raw("   Enter rename · Esc cancel").style(Style::default().fg(pal.dim)),
    ];
    let para = Paragraph::new(lines).block(
        Block::bordered()
            .title(" rename session ")
            .border_style(Style::default().fg(pal.accent)),
    );
    frame.render_widget(para, area);
}

pub fn render_help(frame: &mut Frame, area: Rect, pal: &Palette) {
    let lines: Vec<Line> = [
        ("Agent Control Tower — help", Modifier::BOLD, pal.accent),
        ("", Modifier::empty(), pal.border),
        ("Home", Modifier::BOLD, pal.accent),
        (
            "  j/k or ↑/↓ navigate        Enter dive into session",
            Modifier::empty(),
            pal.border,
        ),
        (
            "  b bookmark/unbookmark      Cmd/Ctrl+D archive/unarchive",
            Modifier::empty(),
            pal.border,
        ),
        (
            "  r review later (on card)   1/2/3 collapse sections",
            Modifier::empty(),
            pal.border,
        ),
        (
            "  x kill selected session    / filter sessions",
            Modifier::empty(),
            pal.border,
        ),
        (
            "  e rename session           n new session (pick dir)",
            Modifier::empty(),
            pal.border,
        ),
        (
            "  n new session (pick dir)   i composer (type a task)",
            Modifier::empty(),
            pal.border,
        ),
        ("  ? help        q quit", Modifier::empty(), pal.border),
        ("", Modifier::empty(), pal.border),
        ("Dive", Modifier::BOLD, pal.accent),
        (
            "  Ctrl+G switch lanes ⇄ stream focus",
            Modifier::empty(),
            pal.border,
        ),
        (
            "  j/k or ↑/↓ scroll stream (lanes: navigate)  PgUp/PgDn jump",
            Modifier::empty(),
            pal.border,
        ),
        (
            "  Enter branch into a lane    e expand/collapse tool details",
            Modifier::empty(),
            pal.border,
        ),
        (
            "  i composer (headless follow-up)  h handoff to terminal",
            Modifier::empty(),
            pal.border,
        ),
        (
            "  x kill run     p pause/resume     Esc back (second Esc leaves)",
            Modifier::empty(),
            pal.border,
        ),
        (
            "  c copy transcript   v visual-select   y copy selection",
            Modifier::empty(),
            pal.border,
        ),
        ("  ? help        q quit", Modifier::empty(), pal.border),
        ("", Modifier::empty(), pal.border),
        ("New session", Modifier::BOLD, pal.accent),
        (
            "  pick a directory (Tab/↑↓ cycle matches) → Enter → dive in",
            Modifier::empty(),
            pal.border,
        ),
        (
            "  type the first prompt in the session composer to start claude",
            Modifier::empty(),
            pal.border,
        ),
        ("", Modifier::empty(), pal.border),
        ("? or Esc to close", Modifier::empty(), pal.dim),
    ]
    .into_iter()
    .map(|(text, modifier, color)| {
        Line::styled(
            text.to_string(),
            Style::default().fg(color).add_modifier(modifier),
        )
    })
    .collect();
    frame.render_widget(
        Paragraph::new(lines).block(
            Block::bordered()
                .title("help")
                .border_style(Style::default().fg(pal.border)),
        ),
        area,
    );
}

fn trunc(s: &str, max: usize) -> String {
    if s.chars().count() > max {
        s.chars().take(max.saturating_sub(1)).collect::<String>() + "…"
    } else {
        s.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::event::now_ms;
    use crate::model::session::project;
    use crate::model::store::Store;
    use crate::provider::seed::{Scenario, seed};

    fn busy_snap(name: &str) -> (Snapshot, Vec<StoredEvent>) {
        let path =
            std::env::temp_dir().join(format!("act-home-{}-{}.jsonl", name, std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut store = Store::open(&path).unwrap();
        seed(&mut store, Scenario::Busy).unwrap();
        let events = store.all().to_vec();
        (project(&events, now_ms()), events)
    }

    #[test]
    fn busy_view_orders_sections() {
        let (snap, events) = busy_snap("orders");
        let view = build_view(&snap, &events, now_ms());
        assert_eq!(view.cards.len(), 1);
        assert!(!view.working.is_empty());
        assert!(!view.oneoff.is_empty());
        assert!(!view.archive.is_empty());
    }

    #[test]
    fn card_session_not_duplicated_in_lists() {
        let (snap, events) = busy_snap("nodupe");
        let view = build_view(&snap, &events, now_ms());
        let card_session = &view.cards[0].session;
        assert!(!view.oneoff.iter().any(|r| &r.session == card_session));
        assert!(!view.working.iter().any(|r| &r.session == card_session));
        assert!(!view.archive.iter().any(|r| &r.session == card_session));
    }

    #[test]
    fn collapsed_hides_rows() {
        let (snap, events) = busy_snap("collapsed");
        let view = build_view(&snap, &events, now_ms());
        let mut collapsed = Sections::default();
        collapsed.archive = true;
        let rows = visible_rows(&view, &collapsed, "");
        assert!(!rows.iter().any(|r| r.section == SectionKind::Archive));
        assert!(rows.iter().any(|r| r.section == SectionKind::Working));
    }

    #[test]
    fn filter_narrows_rows() {
        let (snap, events) = busy_snap("filter");
        let view = build_view(&snap, &events, now_ms());
        let rows = visible_rows(&view, &Sections::default(), "readme");
        assert!(!rows.is_empty());
        assert!(rows.iter().all(|r| {
            let name = match r.section {
                SectionKind::Deck => view.cards[0].name.clone(),
                SectionKind::Working => view
                    .working
                    .iter()
                    .find(|x| x.session == r.session)
                    .map(|x| x.name.clone())
                    .unwrap_or_default(),
                SectionKind::OneOff => view
                    .oneoff
                    .iter()
                    .find(|x| x.session == r.session)
                    .map(|x| x.name.clone())
                    .unwrap_or_default(),
                SectionKind::Archive => view
                    .archive
                    .iter()
                    .find(|x| x.session == r.session)
                    .map(|x| x.name.clone())
                    .unwrap_or_default(),
            };
            name.to_lowercase().contains("readme")
        }));
    }

    #[test]
    fn render_draws_sections() {
        let (snap, events) = busy_snap("render");
        let view = build_view(&snap, &events, now_ms());
        let ui = super::super::keys::new_ui_state();
        let backend = ratatui::backend::TestBackend::new(80, 40);
        let mut terminal = ratatui::Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| {
                render_home(
                    frame,
                    frame.area(),
                    &view,
                    &ui,
                    &super::super::theme::palette(),
                );
            })
            .unwrap();
        let rows: Vec<String> = terminal
            .backend()
            .buffer()
            .content
            .chunks(80)
            .map(|row| row.iter().map(|c| c.symbol()).collect::<String>())
            .collect();
        let joined = rows.join("\n");
        assert!(joined.contains("Need Your Review"));
        assert!(joined.contains("Working"));
        assert!(joined.contains("One-off"));
        assert!(joined.contains("Archive"));
    }

    #[test]
    fn render_form_shows_dir_field() {
        let mut ui = super::super::keys::new_ui_state();
        ui.screen = super::super::keys::Screen::Form;
        ui.form.dir = "/work".into();
        let backend = ratatui::backend::TestBackend::new(60, 20);
        let mut terminal = ratatui::Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| {
                render_form(frame, frame.area(), &ui, &super::super::theme::palette());
            })
            .unwrap();
        let rows: Vec<String> = terminal
            .backend()
            .buffer()
            .content
            .chunks(60)
            .map(|row| row.iter().map(|c| c.symbol()).collect::<String>())
            .collect();
        let joined = rows.join("\n");
        assert!(joined.contains("directory"));
        assert!(joined.contains("/work"));
    }
}
