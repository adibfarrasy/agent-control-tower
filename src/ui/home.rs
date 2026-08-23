#![allow(dead_code)]

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};

use crate::model::event::{Risk, SessionId, Timestamp};
use crate::model::session::{Snapshot, elapsed_label};

use super::deck::deck_lines;
use super::keys::{HomeFocus, RowRef, SectionKind, Sections, UiState};
use super::theme::Palette;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardRow {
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

fn latest_summary(snap: &Snapshot, session: &SessionId) -> String {
    for c in &snap.review_cards {
        if &c.session == session {
            return c.action.clone();
        }
    }
    "running…".to_string()
}

pub fn build_view(snap: &Snapshot, now: Timestamp) -> HomeView {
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
            summary: latest_summary(snap, &s.id),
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

pub fn visible_rows(view: &HomeView, collapsed: &Sections) -> Vec<RowRef> {
    let mut rows = Vec::new();
    // The deck is one selectable row: the front card. Enter on it hands off.
    if let Some(card) = view.cards.first() {
        rows.push(RowRef {
            session: card.session.clone(),
            section: SectionKind::Deck,
        });
    }
    if !collapsed.working {
        for r in &view.working {
            rows.push(RowRef {
                session: r.session.clone(),
                section: SectionKind::Working,
            });
        }
    }
    if !collapsed.oneoff {
        for r in &view.oneoff {
            rows.push(RowRef {
                session: r.session.clone(),
                section: SectionKind::OneOff,
            });
        }
    }
    if !collapsed.archive {
        for r in &view.archive {
            rows.push(RowRef {
                session: r.session.clone(),
                section: SectionKind::Archive,
            });
        }
    }
    rows
}

fn section_header(name: &str, collapsed: bool, pal: &Palette) -> Line<'static> {
    let mark = if collapsed { "[+]" } else { "[−]" };
    Line::from(Span::styled(
        format!("{mark} {name}"),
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
    if !view.cards.is_empty() {
        lines.push(
            Line::raw("Need Your Review")
                .style(Style::default().fg(pal.accent).add_modifier(Modifier::BOLD)),
        );
        let card_lines = deck_lines(
            &view.cards[0],
            area.width as usize,
            ui.home.cursor == 0,
            pal,
        );
        for l in card_lines {
            lines.push(l);
        }
        if view.cards.len() > 1 {
            lines.push(
                Line::raw(format!("└ +{} more", view.cards.len() - 1))
                    .style(Style::default().fg(pal.dim)),
            );
        }
    } else {
        lines.push(
            Line::raw("Need Your Review — all caught up").style(Style::default().fg(pal.dim)),
        );
    }

    let section = |title: &str, items: &[SessionRow], collapsed: bool, start_idx: usize| {
        let mut out: Vec<Line> = vec![section_header(title, collapsed, pal)];
        if !collapsed {
            if items.is_empty() {
                out.push(Line::raw("  none").style(Style::default().fg(pal.dim)));
            } else {
                for (i, item) in items.iter().enumerate() {
                    let idx = start_idx + i;
                    let selected = ui.home.focus == HomeFocus::List && ui.home.cursor == idx;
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

    let mut idx = if view.cards.is_empty() { 0 } else { 1 };
    lines.extend(section(
        "Working",
        &view.working,
        ui.home.collapsed.working,
        idx,
    ));
    idx += view.working.len().min(1);
    lines.extend(section(
        "One-off",
        &view.oneoff,
        ui.home.collapsed.oneoff,
        idx,
    ));
    idx += view.oneoff.len().min(1);
    lines.extend(section(
        "Archive",
        &view.archive,
        ui.home.collapsed.archive,
        idx,
    ));

    let p = Paragraph::new(lines)
        .block(Block::bordered().border_style(Style::default().fg(pal.border)));
    frame.render_widget(p, body);

    let hint = "↑↓ navigate · Enter dive · b bookmark/unbookmark · Cmd/Ctrl+D archive · 1/2/3 collapse · i type · Tab switch · q quit";
    frame.render_widget(
        Paragraph::new(hint).style(Style::default().fg(pal.dim)),
        footer,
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

    fn busy_snap() -> Snapshot {
        let path = std::env::temp_dir().join(format!("act-home-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut store = Store::open(&path).unwrap();
        seed(&mut store, Scenario::Busy).unwrap();
        project(store.all(), now_ms())
    }

    #[test]
    fn busy_view_orders_sections() {
        let snap = busy_snap();
        let view = build_view(&snap, now_ms());
        assert_eq!(view.cards.len(), 1);
        assert!(!view.working.is_empty());
        assert!(!view.oneoff.is_empty());
        assert!(!view.archive.is_empty());
    }

    #[test]
    fn card_session_not_duplicated_in_lists() {
        let snap = busy_snap();
        let view = build_view(&snap, now_ms());
        let card_session = &view.cards[0].session;
        assert!(!view.oneoff.iter().any(|r| &r.session == card_session));
        assert!(!view.working.iter().any(|r| &r.session == card_session));
        assert!(!view.archive.iter().any(|r| &r.session == card_session));
    }

    #[test]
    fn collapsed_hides_rows() {
        let snap = busy_snap();
        let view = build_view(&snap, now_ms());
        let mut collapsed = Sections::default();
        collapsed.archive = true;
        let rows = visible_rows(&view, &collapsed);
        assert!(!rows.iter().any(|r| r.section == SectionKind::Archive));
        assert!(rows.iter().any(|r| r.section == SectionKind::Working));
    }

    #[test]
    fn render_draws_sections() {
        let snap = busy_snap();
        let view = build_view(&snap, now_ms());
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
}
