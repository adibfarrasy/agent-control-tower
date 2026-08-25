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
    pub card_name: Color,
    pub card_body: Color,
    pub edge_bg1: Color,
    pub edge_bg2: Color,
    pub edge_border1: Color,
    pub edge_border2: Color,
    pub timeline_axis: Color,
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
        card_name: Color::Rgb(0xee, 0xf2, 0xed),
        card_body: Color::Rgb(0xad, 0xb9, 0xb2),
        edge_bg1: Color::Rgb(0x18, 0x29, 0x21),
        edge_bg2: Color::Rgb(0x12, 0x20, 0x1a),
        edge_border1: Color::Rgb(0x9f, 0xb8, 0xb0),
        edge_border2: Color::Rgb(0x7d, 0x9b, 0x92),
        timeline_axis: Color::Rgb(0x82, 0x94, 0x8d),
    }
}
