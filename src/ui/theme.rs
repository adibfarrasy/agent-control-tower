#![allow(dead_code)]

use ratatui::style::Color;

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub accent: Color,
    pub dim: Color,
    pub danger: Color,
    pub ok: Color,
    pub border: Color,
    pub running: Color,
    pub done: Color,
    pub failed: Color,
}

pub fn palette() -> Palette {
    Palette {
        accent: Color::Cyan,
        dim: Color::DarkGray,
        danger: Color::Red,
        ok: Color::Green,
        border: Color::Gray,
        running: Color::Cyan,
        done: Color::Green,
        failed: Color::Red,
    }
}
