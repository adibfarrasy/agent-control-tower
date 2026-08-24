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

/// A single bordered review card, matching the reference deck: one card on the
/// front with the rest stacked underneath as "+N more".
pub fn deck_lines(
    card: &CardRow,
    width: usize,
    selected: bool,
    pal: &Palette,
) -> Vec<Line<'static>> {
    let inner = width.saturating_sub(2).max(4);
    let top = Line::raw(format!("┌{}┐", "─".repeat(inner))).style(Style::default().fg(pal.border));
    let sep = Line::raw(format!("│{}│", "─".repeat(inner))).style(Style::default().fg(pal.border));
    let name = Line::raw(format!(
        "│{}│",
        fill(
            &format!("{} {}", if selected { "▸" } else { " " }, card.name),
            inner
        )
    ))
    .style(Style::default().fg(pal.accent).add_modifier(Modifier::BOLD));
    let action = Line::raw(format!("│{}│", fill(&card.action, inner))).style(Style::default());
    let meta = Line::raw(format!(
        "│{}│",
        fill(
            &format!("risk: {:?} · {} · {}", card.risk, card.dir, card.elapsed),
            inner
        )
    ))
    .style(Style::default().fg(pal.dim));
    let bottom =
        Line::raw(format!("└{}┘", "─".repeat(inner))).style(Style::default().fg(pal.border));
    vec![top, name, sep, action, meta, bottom]
}

/// The stacked-edge line under the front card, e.g. `└── + 2 more ──┘`.
pub fn deck_more(count: usize, width: usize, pal: &Palette) -> Option<Line<'static>> {
    if count <= 1 {
        return None;
    }
    let inner = width.saturating_sub(2).max(4);
    let label = format!("+ {} more", count - 1);
    let pad_len = inner.saturating_sub(label.chars().count());
    let left = pad_len / 2;
    let right = pad_len - left;
    Some(
        Line::raw(format!(
            "└{}{}{}┘",
            "─".repeat(left),
            label,
            "─".repeat(right)
        ))
        .style(Style::default().fg(pal.border)),
    )
}
