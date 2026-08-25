use ratatui::style::Color;

/// Default subagent lane colors (config `lane_colors` overrides).
pub const LANE_DEFAULT: [Color; 6] = [
    Color::Cyan,
    Color::Yellow,
    Color::Magenta,
    Color::Green,
    Color::Blue,
    Color::White,
];

/// Parse a config color string (name or hex `#rrggbb`) into a ratatui Color.
/// Unknown names fall back to gray.
pub fn parse_color(s: &str) -> Color {
    let t = s.trim().to_lowercase();
    if let Some(hex) = t.strip_prefix('#') {
        if hex.len() == 6
            && let (Ok(r), Ok(g), Ok(b)) = (
                u8::from_str_radix(&hex[0..2], 16),
                u8::from_str_radix(&hex[2..4], 16),
                u8::from_str_radix(&hex[4..6], 16),
            )
        {
            return Color::Rgb(r, g, b);
        }
        return Color::Gray;
    }
    match t.as_str() {
        "black" => Color::Black,
        "red" => Color::Red,
        "green" => Color::Green,
        "yellow" => Color::Yellow,
        "blue" => Color::Blue,
        "magenta" => Color::Magenta,
        "cyan" => Color::Cyan,
        "gray" | "grey" => Color::Gray,
        "darkgray" | "darkgrey" => Color::DarkGray,
        "lightred" => Color::LightRed,
        "lightgreen" => Color::LightGreen,
        "lightyellow" => Color::LightYellow,
        "lightblue" => Color::LightBlue,
        "lightmagenta" => Color::LightMagenta,
        "lightcyan" => Color::LightCyan,
        "white" => Color::White,
        _ => Color::Gray,
    }
}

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
