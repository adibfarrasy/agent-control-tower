mod app;
mod config;
mod handoff;
mod model;
mod provider;
mod ui;

use std::io;

use app::App;
use config::Config;
use ratatui::{init, restore};

fn main() -> io::Result<()> {
    let config = Config::default();
    let mut terminal = init();
    let mut app = App::new(config);
    let result = app.run(&mut terminal);
    restore();
    result
}
