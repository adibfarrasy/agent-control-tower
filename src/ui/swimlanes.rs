#![allow(dead_code)]

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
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
    pub main: bool,
}

/// Swimlanes: the main agent lane always present, plus one lane per spawned
/// subagent. `session_start`/`session_end` bound the main lane; `now` extends
/// running lanes. Returns the lanes plus the shared timeline range (start,
/// end) so a time axis can be drawn above them.
pub fn lanes(
    spans: &[SubagentSpan],
    session_start: Timestamp,
    session_end: Timestamp,
    now: Timestamp,
    width: usize,
) -> (Vec<LaneRow>, Timestamp, Timestamp) {
    if width == 0 {
        return (Vec::new(), session_start, session_end);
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
    // The main lane bar stops where the main agent last went idle waiting on a
    // still-running subagent, so it doesn't keep filling while a subagent owns
    // the turn; it only resumes once no subagent is in flight.
    let main_end = spans
        .iter()
        .filter(|s| s.end_ts.is_none())
        .map(|s| s.start_ts)
        .min()
        .filter(|&ws| ws > session_start)
        .unwrap_or(session_end);
    out.push(LaneRow {
        id: "main".into(),
        agent_type: "main agent".into(),
        state: if main_running {
            SubagentState::Running
        } else {
            SubagentState::Merged
        },
        depth: 0,
        bar: bar(min_start, session_start, main_end, max_end, width),
        running: main_running,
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
            main: false,
        });
    }
    (out, min_start, max_end)
}

/// A Chrome-style time axis row: tick labels placed at their actual timeline
/// columns, offset past the lane label column so ticks align with the bars.
pub fn time_axis(
    range_start: Timestamp,
    range_end: Timestamp,
    width: usize,
    offset: usize,
    pal: &Palette,
) -> Line<'static> {
    let dur = range_end.saturating_sub(range_start).max(1);
    let secs = dur / 1000;
    let step_secs = nice_step(secs.max(1));
    let mut s = " ".repeat(offset);
    let mut t = 0u64;
    loop {
        let tick = range_start + t * 1000;
        if tick > range_end {
            break;
        }
        let col = offset + (t * 1000 * width as u64 / dur) as usize;
        if col >= offset + width {
            break;
        }
        if col >= s.chars().count() {
            s.push_str(&" ".repeat(col - s.chars().count()));
            s.push_str(&axis_label(t));
        }
        t += step_secs;
    }
    while s.chars().count() < offset + width {
        s.push('\u{00a0}');
    }
    Line::raw(s).style(Style::default().fg(pal.timeline_axis))
}

fn axis_label(secs: u64) -> String {
    if secs < 60 {
        format!("{secs}s")
    } else if secs < 3600 {
        let m = secs / 60;
        let r = secs % 60;
        if r == 0 {
            format!("{m}m")
        } else {
            format!("{m}m{r}s")
        }
    } else {
        let h = secs / 3600;
        let m = (secs % 3600) / 60;
        if m == 0 {
            format!("{h}h")
        } else {
            format!("{h}h{m}m")
        }
    }
}

fn nice_step(secs: u64) -> u64 {
    const STEPS: [u64; 18] = [
        1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200, 14_400, 28_800, 86_400,
        172_800,
    ];
    for s in STEPS {
        if secs / s <= 10 {
            return s;
        }
    }
    STEPS[STEPS.len() - 1]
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
    // Active cells are squares; idle cells are spaces so every column has the
    // same width (·/□ render inconsistently narrower in some fonts).
    let mut chars: Vec<char> = vec![' '; width];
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

/// Max height (rows) of the lanes block; the lanes scroll inside this window.
pub const LANES_MAX_H: u16 = 6;
/// Number of lane rows visible inside the window (minus the time axis).
pub const LANES_VISIBLE_ROWS: usize = LANES_MAX_H as usize - 1;

/// Lane label for an agent. Short agent-written names pass through; longer
/// descriptions are reduced to "verb noun" (e.g. "Review Task 6 btree split"
/// → "review btree") so lanes stay readable regardless of the agent's label
/// quality.
fn render_lane_label(name: &str) -> String {
    let n = name.trim();
    if n.chars().count() <= 15 {
        return n.to_string();
    }
    let words: Vec<String> = n
        .to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty() && !is_stopword(w) && !is_task_marker(w))
        .map(|w| w.to_string())
        .collect();
    let verb: String = words
        .first()
        .cloned()
        .unwrap_or_else(|| "agent".to_string())
        .chars()
        .take(15)
        .collect();
    let noun = words.get(1).cloned().unwrap_or_default();
    let room = 15usize.saturating_sub(verb.chars().count() + 1);
    if room > 0 && !noun.is_empty() {
        let noun = noun.chars().take(room).collect::<String>();
        format!("{verb} {noun}")
    } else {
        verb
    }
}

fn is_stopword(w: &str) -> bool {
    matches!(
        w,
        "the"
            | "a"
            | "an"
            | "to"
            | "for"
            | "of"
            | "and"
            | "in"
            | "on"
            | "with"
            | "into"
            | "from"
            | "by"
            | "at"
            | "as"
            | "this"
            | "do"
            | "does"
            | "that"
            | "it"
    )
}

fn is_task_marker(w: &str) -> bool {
    w == "task" || w.chars().all(|c| c.is_ascii_digit())
}

#[allow(clippy::too_many_arguments)]
pub fn render_dive(
    frame: &mut Frame,
    area: Rect,
    ui: &UiState,
    lanes_rows: &[LaneRow],
    lane_start: Timestamp,
    lane_end: Timestamp,
    lane_w: usize,
    stream: &[StreamLine],
    working: bool,
    paused: bool,
    turn_secs: u64,
    expand_details: bool,
    pal: &Palette,
    lane_colors: &[Color],
) {
    // The lanes block caps at LANES_MAX_H rows (time axis + pending + lanes)
    // and scrolls within that window like the stream.
    let pending_lines = if ui.dive_pending.is_some() { 3 } else { 0 };
    let content_h = (1 + pending_lines + lanes_rows.len()).min(LANES_MAX_H as usize);
    let [lanes_area, stream_area, composer_area] = Layout::vertical([
        Constraint::Length(2 + content_h as u16),
        Constraint::Fill(1),
        Constraint::Length(4),
    ])
    .areas(area);
    let mut lane_lines: Vec<Line> = Vec::new();
    // Fixed label column so every bar starts at the same x and the time axis
    // aligns with the bars (Chrome waterfall style).
    let mut max_name = 10usize;
    for lane in lanes_rows {
        max_name = max_name.max(lane.agent_type.chars().count());
    }
    let name_w = max_name.clamp(12, 22);
    let label_w = name_w + 2; // arrow + space
    let gap = 2;
    lane_lines.push(time_axis(lane_start, lane_end, lane_w, label_w + gap, pal));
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
    let mut sub_lane_idx = 0usize;
    for (i, lane) in lanes_rows.iter().enumerate() {
        let indent = "  ".repeat(lane.depth);
        let selected = ui.dive.focus == DiveFocus::Lanes && ui.dive.lanes_sel == i;
        let arrow = if selected { "▸" } else { " " };
        // Labels are the agent's responsibility (verb noun, ≤15 chars); truncate
        // only as a safety net.
        let name = render_lane_label(&lane.agent_type);
        let mut label = format!("{indent}{arrow} {name}");
        while label.chars().count() < label_w {
            label.push(' ');
        }
        let line = format!("{label}{pad}{bar}", pad = " ".repeat(gap), bar = lane.bar);
        // Subagent lanes alternate through six colors; the main lane keeps its
        // state-based colors. Failed always reads as red.
        let mut style = if lane.main {
            lane_style(lane.running, lane.state, pal)
        } else if lane.state == SubagentState::Failed {
            Style::default().fg(pal.failed)
        } else if lane.running {
            // Active subagent lanes share the main agent's color so in-flight
            // work reads as one accent; only finished lanes get per-lane colors.
            Style::default().fg(pal.running)
        } else {
            let color = if lane_colors.is_empty() {
                super::theme::LANE_DEFAULT[sub_lane_idx % super::theme::LANE_DEFAULT.len()]
            } else {
                lane_colors[sub_lane_idx % lane_colors.len()]
            };
            Style::default().fg(color).add_modifier(Modifier::DIM)
        };
        sub_lane_idx += usize::from(!lane.main);
        if selected {
            style = style.add_modifier(Modifier::BOLD);
        }
        lane_lines.push(Line::raw(line).style(style));
    }
    // Scroll window over the lane rows (everything after the axis + pending).
    let start_row = lane_lines.len().saturating_sub(lanes_rows.len());
    let visible = content_h.saturating_sub(start_row);
    let max_scroll = lanes_rows.len().saturating_sub(visible);
    let scroll = ui.dive.lanes_scroll.min(max_scroll);
    let mut shown: Vec<Line> = lane_lines[..start_row].to_vec();
    shown.extend(
        lane_lines
            .iter()
            .skip(start_row + scroll)
            .take(visible)
            .cloned(),
    );
    let block = Block::bordered()
        .title("lanes")
        .border_style(Style::default().fg(pal.border));
    let inner = block.inner(lanes_area);
    let [lanes_content, lanes_sb] =
        Layout::horizontal([Constraint::Fill(1), Constraint::Length(1)]).areas(inner);
    frame.render_widget(block, lanes_area);
    frame.render_widget(
        Paragraph::new(shown).style(Style::default().fg(pal.border)),
        lanes_content,
    );
    if max_scroll > 0 {
        let mut sb = ScrollbarState::new(max_scroll + 1).position(scroll);
        frame.render_stateful_widget(
            Scrollbar::new(ScrollbarOrientation::VerticalRight).style(Style::default().fg(pal.dim)),
            lanes_sb,
            &mut sb,
        );
    }

    let block = Block::bordered()
        .title("stream")
        .border_style(Style::default().fg(pal.border));
    let inner = block.inner(stream_area);
    let [content_area, sb_area] =
        Layout::horizontal([Constraint::Fill(1), Constraint::Length(1)]).areas(inner);
    let content_w = content_area.width.max(1) as usize;
    // Pre-wrap into concrete rows so the viewport, scrollbar, and bottom anchor
    // are exact.
    let wrapped = super::stream::wrapped_lines(stream, pal, content_w, expand_details);
    let total_rows = wrapped.len();
    let max_lines = stream_area.height.saturating_sub(2) as usize;
    let max_start = total_rows.saturating_sub(max_lines);
    let last = total_rows.saturating_sub(1);
    // Offset from the bottom; the window scrolls by one row per k/j press,
    // keeping the newest at the bottom until it's scrolled past.
    let s = if ui.dive.stream_follow {
        0
    } else {
        ui.dive.stream_scroll.min(max_start)
    };
    let cursor = if ui.dive.stream_follow {
        last
    } else {
        last.saturating_sub(s)
    };
    // While selecting, keep the anchor (newest side) visible at the bottom so
    // the selection reads as growing up from the end of the chat; normal
    // scrolling uses the offset-from-bottom window.
    let start_row = match ui.dive.visual {
        Some(anchor) => {
            let lo = anchor.min(cursor);
            if lo >= max_start { max_start } else { lo }
        }
        None => max_start.saturating_sub(s),
    };
    // Visual selection range (absolute rows), for highlighting.
    let selection = ui.dive.visual.map(|anchor| {
        let lo = anchor.min(cursor);
        let hi = anchor.max(cursor);
        (lo, hi)
    });
    let mut visible: Vec<Line> = wrapped[start_row..].to_vec();
    if let Some((lo, hi)) = selection {
        for (acc, row) in (start_row..).zip(visible.iter_mut()) {
            if acc > hi {
                break;
            }
            if acc >= lo {
                *row = row
                    .clone()
                    .patch_style(Style::default().bg(pal.card_bg_sel).fg(pal.card_name));
            }
        }
    }
    frame.render_widget(block, stream_area);
    frame.render_widget(
        Paragraph::new(visible).wrap(Wrap { trim: false }),
        content_area,
    );
    if total_rows > max_lines {
        let sb = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(Some("↑"))
            .end_symbol(Some("↓"));
        // ratatui positions the thumb by `position * track / (content-1+viewport)`,
        // so map our scroll fraction into its range to hit top/bottom exactly.
        let sb_pos = start_row
            .checked_mul(total_rows.saturating_sub(1))
            .and_then(|n| n.checked_div(max_start))
            .unwrap_or(0);
        let mut state = ScrollbarState::new(total_rows)
            .position(sb_pos)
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
    } else if paused {
        "⏸ paused — press p to resume".to_string()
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

    fn last_square_col(bar: &str) -> usize {
        let chars: Vec<char> = bar.chars().collect();
        chars
            .iter()
            .enumerate()
            .rev()
            .find_map(|(i, &c)| (c == '■').then_some(i))
            .unwrap_or(0)
    }

    #[test]
    fn lane_label_reduces_to_verb_noun() {
        assert_eq!(
            super::render_lane_label("Review Task 6 btree split"),
            "review btree"
        );
        assert_eq!(
            super::render_lane_label("Implement Task 1: crate scaffold"),
            "implement crate"
        );
        assert_eq!(super::render_lane_label("main agent"), "main agent");
    }

    #[test]
    fn main_lane_stops_while_subagent_runs() {
        // Session 0→100, a subagent runs 50→? (in flight). The main lane bar
        // must stop at 50 instead of filling to the present.
        let spans = vec![span("t1", 50, None, true)];
        let (rows, start, end) = lanes(&spans, 0, 100, 100, 100);
        assert_eq!(start, 0);
        assert_eq!(end, 100);
        let main = &rows[0];
        assert!(main.main);
        // Bar width 100: col of main end (50) → squares only in [0..=50].
        let idx = last_square_col(&main.bar);
        assert!(idx <= 50, "main bar overruns subagent start: {}", main.bar);
        // Subagent lane fills to the present (100).
        assert!(last_square_col(&rows[1].bar) >= 95);
    }

    #[test]
    fn time_axis_places_tick_labels() {
        let pal = super::super::theme::palette();
        // 60s timeline → ticks every 10s, offset past the label column.
        let line = time_axis(0, 60_000, 60, 15, &pal);
        let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(text.starts_with(&" ".repeat(15)), "label column not padded");
        assert!(text.contains("0s"), "got {text}");
        assert!(text.contains("30s"), "got {text}");
        assert!(text.contains("50s"), "got {text}");
        assert_eq!(text.chars().count(), 15 + 60);
    }

    #[test]
    fn dbg_print_bars() {
        let path = std::env::temp_dir().join(format!("act-dbg-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut store = crate::model::store::Store::open(&path).unwrap();
        crate::provider::seed::seed(&mut store, crate::provider::seed::Scenario::Busy).unwrap();
        let snap = crate::model::session::project(store.all(), crate::model::event::now_ms());
        let spans = snap
            .subagents
            .get(&"s1".to_string())
            .cloned()
            .unwrap_or_default();
        let now = crate::model::event::now_ms();
        let (rows, _, _) = lanes(&spans, now - 3_600_000, now, now, 60);
        for r in &rows {
            println!("DBG {}: {}", r.agent_type, r.bar);
        }
    }

    #[test]
    fn main_lane_always_present() {
        let lanes = lanes(&[], 0, 100, 100, 20).0;
        assert_eq!(lanes.len(), 1);
        assert!(lanes[0].main);
        assert_eq!(lanes[0].agent_type, "main agent");
    }

    #[test]
    fn running_lane_has_no_end() {
        let spans = vec![span("t1", 0, None, true)];
        let lanes = lanes(&spans, 0, 100, 100, 20).0;
        assert_eq!(lanes.len(), 2);
        assert!(lanes[1].running);
        assert!(lanes[1].bar.contains('■'));
    }

    #[test]
    fn merged_lane_ends_at_end_ts() {
        // Merged subagent 0→50; its bar stops at 50, not at the present (100).
        let spans = vec![span("t1", 0, Some(50), false)];
        let lanes = lanes(&spans, 0, 100, 100, 100).0;
        assert!(!lanes[1].running);
        let idx = last_square_col(&lanes[1].bar);
        assert!(idx <= 50, "merged lane overruns end: {}", lanes[1].bar);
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
                    0,
                    100,
                    60,
                    &[],
                    true,
                    false,
                    3,
                    false,
                    &super::super::theme::palette(),
                    &super::super::theme::LANE_DEFAULT,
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
        assert!(
            joined.contains("new session in /work/x"),
            "missing new session in:\n{joined}"
        );
        assert!(
            joined.contains("type your first prompt"),
            "missing prompt in rows 0-5:\n{}",
            rows[..6].join("\n")
        );
        assert!(
            joined.contains("type your first prompt"),
            "missing prompt in rows 0-5:\n{}",
            rows[..6].join("\n")
        );
    }

    #[test]
    fn wrapped_lines_stay_within_width() {
        let pal = super::super::theme::palette();
        let s = super::super::stream::StreamLine {
            text: "one two three four five six seven eight nine ten".into(),
            tone: super::super::stream::StreamTone::Agent,
        };
        let lines = super::super::stream::wrapped_lines(&[s], &pal, 10, false);
        assert!(lines.len() >= 3);
        for l in &lines {
            let cells: usize = l.spans.iter().map(|x| x.content.chars().count()).sum();
            assert!(cells <= 10, "row exceeds width: {cells}");
        }
    }

    #[test]
    fn long_tool_detail_collapses_and_expands() {
        let pal = super::super::theme::palette();
        let text = (0..20)
            .map(|i| format!("content line {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let s = super::super::stream::StreamLine {
            text,
            tone: super::super::stream::StreamTone::Tool,
        };
        let collapsed = super::super::stream::wrapped_lines(&[s.clone()], &pal, 100, false);
        assert_eq!(collapsed.len(), 11, "10 lines + expand marker");
        let joined: String = collapsed
            .iter()
            .map(|l| {
                l.spans
                    .iter()
                    .map(|x| x.content.as_ref())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(joined.contains("+10 more lines"), "got {joined}");
        let expanded = super::super::stream::wrapped_lines(&[s], &pal, 100, true);
        assert_eq!(expanded.len(), 20);
    }

    #[test]
    fn stream_follow_shows_latest() {
        let mut ui = super::super::keys::new_ui_state();
        ui.screen = super::super::keys::Screen::Dive;
        ui.dive_session = Some("s1".into());
        ui.dive.focus = super::super::keys::DiveFocus::Stream;
        let stream: Vec<super::super::stream::StreamLine> = (0..200)
            .map(|i| super::super::stream::StreamLine {
                text: format!("message number {i}"),
                tone: super::super::stream::StreamTone::Agent,
            })
            .collect();
        let last = stream.last().unwrap().text.clone();
        let backend = ratatui::backend::TestBackend::new(80, 30);
        let mut terminal = ratatui::Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| {
                render_dive(
                    frame,
                    frame.area(),
                    &ui,
                    &[],
                    0,
                    100,
                    60,
                    &stream,
                    false,
                    false,
                    0,
                    false,
                    &super::super::theme::palette(),
                    &super::super::theme::LANE_DEFAULT,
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
        assert!(
            joined.contains(&last),
            "latest message must be visible when following"
        );
    }
}
