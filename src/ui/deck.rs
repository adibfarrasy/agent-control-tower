#![allow(dead_code)]

use ratatui::style::{Modifier, Style};
use ratatui::text::Line;

use super::home::CardRow;
use super::theme::Palette;

pub fn deck_lines(
    card: &CardRow,
    width: usize,
    selected: bool,
    pal: &Palette,
) -> Vec<Line<'static>> {
    let inner = width.saturating_sub(2);
    let name = trunc(&card.name, inner.saturating_sub(2));
    let meta = format!("risk: {:?} · {} · {}", card.risk, card.dir, card.elapsed);
    let meta = trunc(&meta, inner.saturating_sub(2));
    let action = trunc(&card.action, inner.saturating_sub(2));
    let name_style = Style::default().fg(pal.accent).add_modifier(Modifier::BOLD);
    vec![
        Line::raw("─".repeat(inner)).style(Style::default().fg(pal.border)),
        Line::styled(
            format!("{} {}", if selected { "▸" } else { " " }, name),
            name_style,
        ),
        Line::raw("─".repeat(inner)).style(Style::default().fg(pal.border)),
        Line::raw(action).style(Style::default()),
        Line::raw(meta).style(Style::default().fg(pal.dim)),
        Line::raw("─".repeat(inner)).style(Style::default().fg(pal.border)),
    ]
}

fn trunc(s: &str, max: usize) -> String {
    if s.chars().count() > max {
        let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    } else {
        s.to_string()
    }
}
