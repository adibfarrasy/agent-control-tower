mod app;
mod config;
mod handoff;
mod model;
mod provider;
mod ui;

use std::io;
use std::path::PathBuf;

use app::App;
use config::Config;
use crossterm::event::{
    DisableMouseCapture, EnableMouseCapture, KeyboardEnhancementFlags, PopKeyboardEnhancementFlags,
    PushKeyboardEnhancementFlags,
};
use crossterm::execute;
use provider::seed::Scenario;
use provider::{ClaudeProvider, MockProvider};
use ratatui::{init, restore};

fn parse_args() -> (Option<Scenario>, Option<PathBuf>) {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut demo = None;
    let mut config = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--demo" => {
                if let Some(v) = args.get(i + 1) {
                    demo = match v.as_str() {
                        "empty" => Some(Scenario::Empty),
                        "errors" => Some(Scenario::Errors),
                        _ => Some(Scenario::Busy),
                    };
                    i += 1;
                }
            }
            "--config" => {
                if let Some(v) = args.get(i + 1) {
                    config = Some(PathBuf::from(v));
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    (demo, config)
}

fn main() -> io::Result<()> {
    let (demo, config_path) = parse_args();
    let config = Config::load(config_path.as_deref());
    let provider: Box<dyn provider::Provider> = if demo.is_some() {
        Box::new(MockProvider)
    } else {
        Box::new(ClaudeProvider::new(
            config.claude_binary.clone(),
            config.base_dir.join("sessions"),
            config.permission_mode.clone(),
            config.allowed_tools.clone(),
        ))
    };

    // Demo mode never touches the real store; it lives in its own subdir so a
    // real run only ever sees real sessions.
    let mut app_config = config.clone();
    if demo.is_some() {
        app_config.base_dir = config.base_dir.join("demo");
    }

    let mut terminal = init();
    if config.mouse_capture {
        execute!(
            std::io::stdout(),
            PushKeyboardEnhancementFlags(
                KeyboardEnhancementFlags::REPORT_ALL_KEYS_AS_ESCAPE_CODES
                    | KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES
                    | KeyboardEnhancementFlags::REPORT_EVENT_TYPES
            ),
            EnableMouseCapture
        )?;
    } else {
        execute!(
            std::io::stdout(),
            PushKeyboardEnhancementFlags(
                KeyboardEnhancementFlags::REPORT_ALL_KEYS_AS_ESCAPE_CODES
                    | KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES
                    | KeyboardEnhancementFlags::REPORT_EVENT_TYPES
            )
        )?;
    }

    let mut app = App::new(app_config, provider, demo)?;
    let result = app.run(&mut terminal);

    if config.mouse_capture {
        let _ = execute!(
            std::io::stdout(),
            PopKeyboardEnhancementFlags,
            DisableMouseCapture
        );
    } else {
        let _ = execute!(std::io::stdout(), PopKeyboardEnhancementFlags);
    }
    restore();
    result
}
