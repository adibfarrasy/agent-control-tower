#![allow(dead_code)]

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState, Wrap};

use crate::model::event::{SubagentState, Timestamp};
use crate::model::session::SubagentSpan;

use super::keys::{DiveFocus, UiState};
use super::stream::StreamLine;
use super::theme::Palette;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaneRow {
    pub id: String,
    pub agent_type: String,
    pub state: SubagentState,
    pub depth: usize,
    pub bar: String,
    pub running: bool,
    pub summary: Option<String>,
    pub main: bool,
}

/// Swimlanes: the main agent lane always present, plus one lane per spawned
/// subagent. `session_start`/`session_end` bound the main lane; `now` extends
/// running lanes.
pub fn lanes(
    spans: &[SubagentSpan],
    session_start: Timestamp,
    session_end: Timestamp,
    now: Timestamp,
    width: usize,
) -> Vec<LaneRow> {
    if width == 0 {
        return Vec::new();
    }
    let min_start = spans
        .iter()
        .map(|s| s.start_ts)
        .min()
        .unwrap_or(session_start)
        .min(session_start);
    let max_end = spans
        .iter()
        .map(|s| s.end_ts.unwrap_or(now))
        .max()
        .unwrap_or(now)
        .max(now)
        .max(session_end);
    let mut out = Vec::new();
    let main_running = session_end >= now;
    out.push(LaneRow {
        id: "main".into(),
        agent_type: "main agent".into(),
        state: if main_running {
            SubagentState::Running
        } else {
            SubagentState::Merged
        },
        depth: 0,
        bar: bar(min_start, session_start, session_end, max_end, width),
        running: main_running,
        summary: None,
        main: true,
    });
    for span in spans {
        let running = span.end_ts.is_none();
        out.push(LaneRow {
            id: span.id.clone(),
            agent_type: span.agent_type.clone(),
            state: span.state,
            depth: span.parent.is_some() as usize,
            bar: bar(
                min_start,
                span.start_ts,
                span.end_ts.unwrap_or(now),
                max_end,
                width,
            ),
            running,
            summary: span.summary.clone(),
            main: false,
        });
    }
    out
}

fn bar(
    min_start: Timestamp,
    start: Timestamp,
    end: Timestamp,
    max_end: Timestamp,
    width: usize,
) -> String {
    let range = (max_end.saturating_sub(min_start)).max(1);
    let start_col = ((start.saturating_sub(min_start)) * width as u64 / range) as usize;
    let end_col = ((end.saturating_sub(min_start)) * width as u64 / range) as usize;
    let end_col = end_col.min(width.saturating_sub(1)).max(start_col);
    let mut chars: Vec<char> = vec!['·'; width];
    for slot in chars.iter_mut().take(end_col + 1).skip(start_col) {
        *slot = '■';
    }
    chars.into_iter().collect()
}

fn lane_style(running: bool, state: SubagentState, pal: &Palette) -> Style {
    if running {
        Style::default().fg(pal.running)
    } else if state == SubagentState::Failed {
        Style::default().fg(pal.failed)
    } else {
        Style::default().fg(pal.done)
    }
}

const SPINNER: [&str; 8] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧"];

#[allow(clippy::too_many_arguments)]
pub fn render_dive(
    frame: &mut Frame,
    area: Rect,
    ui: &UiState,
    lanes_rows: &[LaneRow],
    stream: &[StreamLine],
    working: bool,
    turn_secs: u64,
    pal: &Palette,
) {
    let pending_lines = if ui.dive_pending.is_some() { 3 } else { 0 };
    let [lanes_area, stream_area, composer_area] = Layout::vertical([
        Constraint::Length(2 + 1 + lanes_rows.len() as u16 + pending_lines),
        Constraint::Fill(1),
        Constraint::Length(4),
    ])
    .areas(area);
    let mut lane_lines: Vec<Line> =
        vec![Line::raw("swimlanes — Ctrl+G toggle focus").style(Style::default().fg(pal.dim))];
    if let Some(dir) = &ui.dive_pending {
        lane_lines.push(
            Line::raw(format!("▸ new session in {dir}"))
                .style(Style::default().fg(pal.accent).add_modifier(Modifier::BOLD)),
        );
        if let Some(prompt) = &ui.dive_pending_prompt {
            lane_lines
                .push(Line::raw(format!("you: {prompt}")).style(Style::default().fg(pal.accent)));
            lane_lines.push(Line::raw("  starting claude…").style(Style::default().fg(pal.dim)));
        } else {
            lane_lines.push(
                Line::raw("  type your first prompt below to start claude")
                    .style(Style::default().fg(pal.dim)),
            );
        }
    }
    for (i, lane) in lanes_rows.iter().enumerate() {
        let indent = "  ".repeat(lane.depth);
        let selected = ui.dive.focus == DiveFocus::Lanes && ui.dive.lanes_sel == i;
        let arrow = if selected { "▸" } else { " " };
        let mut line = format!(
            "{indent}{arrow} {name} {bar}",
            name = lane.agent_type,
            bar = lane.bar
        );
        if let Some(summary) = &lane.summary {
            line.push_str(&format!("  {summary}"));
        } else {
            line.push_str("  (running)");
        }
        let style = if selected {
            lane_style(lane.running, lane.state, pal).add_modifier(Modifier::BOLD)
        } else {
            lane_style(lane.running, lane.state, pal)
        };
        lane_lines.push(Line::raw(line).style(style));
    }
    frame.render_widget(
        Paragraph::new(lane_lines)
            .block(
                Block::bordered()
                    .title("lanes")
                    .border_style(Style::default().fg(pal.border)),
            )
            .style(Style::default().fg(pal.border)),
        lanes_area,
    );

    let stream_lines: Vec<Line> = stream
        .iter()
        .flat_map(|l| super::stream::line_for(l, pal))
        .collect();
    let block = Block::bordered()
        .title("stream")
        .border_style(Style::default().fg(pal.border));
    let inner = block.inner(stream_area);
    let [content_area, sb_area] =
        Layout::horizontal([Constraint::Fill(1), Constraint::Length(1)]).areas(inner);
    let content_w = content_area.width.max(1) as usize;
    // Wrap-aware scrolling: a logical line can span several rows, so the
    // viewport and scrollbar must count rows, not lines.
    let row_counts: Vec<usize> = stream_lines
        .iter()
        .map(|l| {
            let cells: usize = l.spans.iter().map(|s| s.content.chars().count()).sum();
            cells.div_ceil(content_w).max(1)
        })
        .collect();
    let total_rows: usize = row_counts.iter().sum();
    let max_lines = stream_area.height.saturating_sub(2) as usize;
    let max_start = total_rows.saturating_sub(max_lines);
    // Following (default) anchors to the latest rows; once the user scrolls
    // up, the window is pinned to an absolute row so new messages append
    // below instead of yanking the view.
    let start_row = if ui.dive.stream_follow {
        max_start
    } else {
        ui.dive.stream_scroll.min(max_start)
    };
    // First logical line that covers the starting row.
    let mut line_start = 0usize;
    let mut acc = 0usize;
    for (i, rc) in row_counts.iter().enumerate() {
        if acc + rc > start_row {
            line_start = i;
            break;
        }
        acc += rc;
    }
    frame.render_widget(block, stream_area);
    frame.render_widget(
        Paragraph::new(stream_lines[line_start..].to_vec()).wrap(Wrap { trim: false }),
        content_area,
    );
    if total_rows > max_lines {
        let sb = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(Some("↑"))
            .end_symbol(Some("↓"));
        // Position is the offset from the content's top (first visible row),
        // so the thumb sits at the top when viewing the earliest messages.
        let mut state = ScrollbarState::new(total_rows)
            .position(start_row)
            .viewport_content_length(max_lines);
        frame.render_stateful_widget(sb, sb_area, &mut state);
    }

    let composer_text = if ui.dive.focus == DiveFocus::Composer {
        format!("› {}█", ui.composer.text)
    } else {
        format!("› {} (press i to type)", ui.composer.text)
    };
    let status_text = if ui.dive_pending.is_some() {
        "starting claude…".to_string()
    } else if working {
        let frame = SPINNER[(turn_secs as usize) % SPINNER.len()];
        format!("{frame} claude · working · {turn_secs}s")
    } else {
        "idle".to_string()
    };
    let status_style = if working {
        Style::default().fg(pal.running)
    } else {
        Style::default().fg(pal.dim)
    };
    frame.render_widget(
        Paragraph::new(vec![
            Line::raw(status_text).style(status_style),
            Line::raw(composer_text).style(Style::default().fg(pal.accent)),
        ])
        .wrap(Wrap { trim: false }),
        composer_area,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::event::SubagentState;

    fn span(id: &str, start: Timestamp, end: Option<Timestamp>, running: bool) -> SubagentSpan {
        SubagentSpan {
            id: id.into(),
            parent: None,
            agent_type: "general-purpose".into(),
            state: if running {
                SubagentState::Running
            } else {
                SubagentState::Merged
            },
            start_ts: start,
            end_ts: end,
            summary: if running { None } else { Some("ok".into()) },
        }
    }

    #[test]
    fn main_lane_always_present() {
        let lanes = lanes(&[], 0, 100, 100, 20);
        assert_eq!(lanes.len(), 1);
        assert!(lanes[0].main);
        assert_eq!(lanes[0].agent_type, "main agent");
    }

    #[test]
    fn running_lane_has_no_end() {
        let spans = vec![span("t1", 0, None, true)];
        let lanes = lanes(&spans, 0, 100, 100, 20);
        assert_eq!(lanes.len(), 2);
        assert!(lanes[1].running);
        assert!(lanes[1].summary.is_none());
        assert!(lanes[1].bar.contains('■'));
    }

    #[test]
    fn merged_lane_has_summary() {
        let spans = vec![span("t1", 0, Some(50), false)];
        let lanes = lanes(&spans, 0, 100, 100, 20);
        assert!(!lanes[1].running);
        assert_eq!(lanes[1].summary.as_deref(), Some("ok"));
    }

    #[test]
    fn pending_dive_renders_banner() {
        let mut ui = super::super::keys::new_ui_state();
        ui.screen = super::super::keys::Screen::Dive;
        ui.dive_pending = Some("/work/x".into());
        ui.dive_session = None;
        let backend = ratatui::backend::TestBackend::new(80, 30);
        let mut terminal = ratatui::Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| {
                render_dive(
                    frame,
                    frame.area(),
                    &ui,
                    &[],
                    &[],
                    true,
                    3,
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
        assert!(joined.contains("new session in /work/x"));
        assert!(joined.contains("type your first prompt"));
    }
}
