use ratatui::style::{Modifier, Style};
use ratatui::text::Line;

use super::home::CardRow;
use super::theme::Palette;

fn trunc(s: &str, max: usize) -> String {
    if s.chars().count() > max {
        let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    } else {
        s.to_string()
    }
}

// Pad content to `inner` cells with non-breaking spaces so terminal rendering
// never trims the right-side border of the card.
fn fill(s: &str, inner: usize) -> String {
    let n = s.chars().count();
    if n >= inner {
        trunc(s, inner.saturating_sub(1))
    } else {
        let mut out = s.to_string();
        out.push_str(&"\u{00a0}".repeat(inner - n));
        out
    }
}

/// A single thick-bordered review card, matching the reference deck: one card
/// on the front with the rest stacked underneath as "+N more".
pub fn deck_lines(
    card: &CardRow,
    width: usize,
    selected: bool,
    pal: &Palette,
) -> Vec<Line<'static>> {
    let inner = width.saturating_sub(2).max(4);
    let top = Line::raw(format!("┏{}┓", "━".repeat(inner))).style(Style::default().fg(pal.border));
    let sep = Line::raw(format!("┃{}┃", "━".repeat(inner))).style(Style::default().fg(pal.border));
    let name = Line::raw(format!(
        "┃{}┃",
        fill(
            &format!("{} {}", if selected { "▸" } else { " " }, card.name),
            inner
        )
    ))
    .style(Style::default().fg(pal.accent).add_modifier(Modifier::BOLD));
    let action = Line::raw(format!("┃{}┃", fill(&card.action, inner))).style(Style::default());
    let meta = Line::raw(format!(
        "┃{}┃",
        fill(
            &format!("risk: {:?} · {} · {}", card.risk, card.dir, card.elapsed),
            inner
        )
    ))
    .style(Style::default().fg(pal.dim));
    let bottom =
        Line::raw(format!("┗{}┛", "━".repeat(inner))).style(Style::default().fg(pal.border));
    vec![top, name, sep, action, meta, bottom]
}

/// The stacked edge lines under the front card, matching the reference: up to
/// two cards peek out below, each indented one more column.
pub fn deck_edges(count: usize, width: usize, pal: &Palette) -> Vec<Line<'static>> {
    let mut out = Vec::new();
    for i in 1..=count.saturating_sub(1).min(2) {
        let more = if i == 2 && count > 3 {
            Some(count - 3)
        } else {
            None
        };
        out.push(edge_line(i, width, more, pal));
    }
    out
}

fn edge_line(indent: usize, width: usize, more: Option<usize>, pal: &Palette) -> Line<'static> {
    let inner = width.saturating_sub(2 * indent + 2).max(2);
    let pad = " ".repeat(indent);
    let border = Style::default().fg(pal.border);
    if let Some(n) = more {
        let label = format!("+ {n} more");
        let dashes = inner.saturating_sub(label.chars().count());
        let left = dashes / 2;
        let right = dashes - left;
        Line::raw(format!(
            "{pad}┗{}{}{}┛",
            "━".repeat(left),
            label,
            "━".repeat(right)
        ))
        .style(border)
    } else {
        Line::raw(format!("{pad}┗{}┛", "━".repeat(inner))).style(border)
    }
}
