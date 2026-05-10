mod app;
mod commands;
mod config;
mod event;
mod provider;
mod session;
mod tools;
mod ui;

use anyhow::Result;
use crossterm::{
    event::{DisableMouseCapture, EnableMouseCapture},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::prelude::*;
use tokio::sync::mpsc;

use crate::app::App;
use crate::commands::AsyncEvent;

#[tokio::main]
async fn main() -> Result<()> {
    // Load persisted config
    let cfg = config::load_config().unwrap_or_default();

    // Cleanup old sessions on startup
    let retention = cfg.history_retention_days;
    if let Ok(deleted) = session::cleanup_old_sessions(retention) {
        if deleted > 0 {
            eprintln!("Cleaned up {} old session(s)", deleted);
        }
    }

    // Create app state
    let mut app = App::new(cfg);

    // Async event channel for provider responses
    let (tx, mut rx) = mpsc::unbounded_channel::<AsyncEvent>();

    // Setup terminal
    enable_raw_mode()?;
    let mut stdout = std::io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    terminal.clear()?;

    // Main loop
    let result = run_loop(&mut terminal, &mut app, &tx, &mut rx).await;

    // Restore terminal - always, even on error
    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen, DisableMouseCapture)?;
    terminal.show_cursor()?;

    // Save config on exit
    if let Err(e) = config::save_config(&app.config) {
        eprintln!("Warning: failed to save config: {}", e);
    }

    // Auto-save session on exit
    commands::auto_save_session(&mut app);

    result
}

async fn run_loop(
    terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>,
    app: &mut App,
    tx: &mpsc::UnboundedSender<AsyncEvent>,
    rx: &mut mpsc::UnboundedReceiver<AsyncEvent>,
) -> Result<()> {
    loop {
        // Draw
        terminal.draw(|f| ui::render(f, app))?;

        // Tick thinking animation
        if app.thinking {
            app.thinking_tick = app.thinking_tick.wrapping_add(1);
        }

        // Handle events
        event::handle_events(app, tx, rx).await?;

        // Check quit
        if app.should_quit {
            break;
        }
    }
    Ok(())
}
