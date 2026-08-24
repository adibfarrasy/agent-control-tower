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
    pub card_bg: Color,
    pub card_bg_sel: Color,
    pub card_border: Color,
    pub card_name: Color,
    pub card_body: Color,
    pub edge_bg1: Color,
    pub edge_bg2: Color,
    pub edge_border1: Color,
    pub edge_border2: Color,
}

pub fn palette() -> Palette {
    Palette {
        accent: Color::Rgb(0x79, 0xa9, 0x9c),
        dim: Color::DarkGray,
        danger: Color::Red,
        ok: Color::Green,
        border: Color::Gray,
        running: Color::Cyan,
        done: Color::Green,
        failed: Color::Red,
        card_bg: Color::Rgb(0x14, 0x27, 0x1f),
        card_bg_sel: Color::Rgb(0x1a, 0x33, 0x29),
        card_border: Color::Rgb(0x20, 0x3a, 0x2e),
        card_name: Color::Rgb(0xee, 0xf2, 0xed),
        card_body: Color::Rgb(0xad, 0xb9, 0xb2),
        edge_bg1: Color::Rgb(0x0f, 0x1b, 0x15),
        edge_bg2: Color::Rgb(0x09, 0x11, 0x0d),
        edge_border1: Color::Rgb(0x1b, 0x2e, 0x25),
        edge_border2: Color::Rgb(0x14, 0x23, 0x1c),
    }
}
