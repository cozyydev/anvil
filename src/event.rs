use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyModifiers, MouseEvent, MouseEventKind};
use tokio::sync::mpsc;

use crate::app::{App, Screen};
use crate::commands::{
    handle_connect_enter_key, handle_connect_pick_provider, handle_history_pick,
    handle_main_input, handle_model_pick, handle_models_fetched, handle_stream_chunk,
    handle_tool_loop_done, handle_tool_approval, update_web_chat, AsyncEvent,
};
use crate::config::ProviderKind;

/// Poll for terminal events with timeout, also check async channel.
pub async fn handle_events(
    app: &mut App,
    tx: &mpsc::UnboundedSender<AsyncEvent>,
    rx: &mut mpsc::UnboundedReceiver<AsyncEvent>,
) -> Result<()> {
    let terminal_event = tokio::task::spawn_blocking(|| {
        if event::poll(std::time::Duration::from_millis(50)).unwrap_or(false) {
            event::read().ok()
        } else {
            None
        }
    });

    tokio::select! {
        term_result = terminal_event => {
            if let Ok(Some(ev)) = term_result {
                match ev {
                    Event::Key(key) => handle_key(app, key, tx),
                    Event::Mouse(mouse) => handle_mouse(app, mouse),
                    _ => {}
                }
            }
        }
        Some(async_event) = rx.recv() => {
            handle_async_event(app, async_event);
        }
    }

    while let Ok(async_event) = rx.try_recv() {
        handle_async_event(app, async_event);
    }

    Ok(())
}

fn handle_async_event(app: &mut App, event: AsyncEvent) {
    match event {
        AsyncEvent::ModelsFetched(result) => {
            handle_models_fetched(app, result);
        }
        AsyncEvent::StreamChunk(chunk) => {
            handle_stream_chunk(app, chunk);
            update_web_chat(app);
        }
        AsyncEvent::ToolLoopDone(result) => {
            handle_tool_loop_done(app, result);
            update_web_chat(app);
        }
    }
}

/// Route key events based on current screen
fn handle_key(app: &mut App, key: KeyEvent, tx: &mpsc::UnboundedSender<AsyncEvent>) {
    if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
        app.should_quit = true;
        return;
    }

    match &app.screen {
        Screen::Main => handle_key_main(app, key, tx),
        Screen::ConnectPickProvider => handle_key_list_picker(app, key, ListContext::Provider),
        Screen::ConnectEnterKey => handle_key_enter_key(app, key, tx),
        Screen::ConnectFetchingModels | Screen::ModelFetchingModels => {
            if key.code == KeyCode::Esc {
                app.screen = Screen::Main;
                app.push_system("Cancelled.");
            }
        }
        Screen::ConnectPickModel | Screen::ModelPicker => handle_key_model_picker(app, key),
        Screen::ToolApproval => match key.code {
            KeyCode::Char('y') | KeyCode::Char('Y') | KeyCode::Enter => {
                handle_tool_approval(app, true, tx);
            }
            KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                handle_tool_approval(app, false, tx);
            }
            _ => {}
        },
        Screen::HistoryPicker => handle_key_history_picker(app, key),
    }

    update_web_chat(app);
}

/// Handle mouse events
fn handle_mouse(app: &mut App, mouse: MouseEvent) {
    const SCROLL_LINES: u16 = 3;
    match mouse.kind {
        MouseEventKind::ScrollUp => match &app.screen {
            Screen::Main => {
                for _ in 0..SCROLL_LINES {
                    app.scroll_up();
                }
            }
            Screen::ConnectPickModel | Screen::ModelPicker => {
                let max = app.filtered_models().len();
                for _ in 0..SCROLL_LINES {
                    app.list_up(max);
                }
            }
            Screen::ConnectPickProvider => {
                app.list_up(ProviderKind::ALL.len());
            }
            Screen::HistoryPicker => {
                let max = app.filtered_history().len();
                for _ in 0..SCROLL_LINES {
                    app.list_up(max);
                }
            }
            _ => {}
        },
        MouseEventKind::ScrollDown => match &app.screen {
            Screen::Main => {
                for _ in 0..SCROLL_LINES {
                    app.scroll_down();
                }
            }
            Screen::ConnectPickModel | Screen::ModelPicker => {
                let max = app.filtered_models().len();
                for _ in 0..SCROLL_LINES {
                    app.list_down(max);
                }
            }
            Screen::ConnectPickProvider => {
                app.list_down(ProviderKind::ALL.len());
            }
            Screen::HistoryPicker => {
                let max = app.filtered_history().len();
                for _ in 0..SCROLL_LINES {
                    app.list_down(max);
                }
            }
            _ => {}
        },
        _ => {}
    }
}

/// Key handling for main screen
fn handle_key_main(app: &mut App, key: KeyEvent, tx: &mpsc::UnboundedSender<AsyncEvent>) {
    // Slash command autocomplete active
    if app.slash_active {
        match key.code {
            KeyCode::Up => { app.slash_up(); return; }
            KeyCode::Down => { app.slash_down(); return; }
            KeyCode::Tab | KeyCode::Enter => {
                app.accept_slash();
                // If Enter, also execute the command immediately
                if key.code == KeyCode::Enter {
                    handle_main_input(app, tx);
                }
                return;
            }
            KeyCode::Esc => { app.dismiss_slash(); return; }
            _ => {} // fall through to normal handling
        }
    }

    // File autocomplete active
    if app.autocomplete_active {
        match key.code {
            KeyCode::Up => { app.autocomplete_up(); return; }
            KeyCode::Down => { app.autocomplete_down(); return; }
            KeyCode::Tab | KeyCode::Enter => { app.accept_autocomplete(); return; }
            KeyCode::Esc => { app.dismiss_autocomplete(); return; }
            _ => {}
        }
    }

    match key.code {
        KeyCode::Enter => {
            app.dismiss_autocomplete();
            app.dismiss_slash();
            handle_main_input(app, tx);
        }
        KeyCode::Char(c) => {
            app.input_char(c);
            app.update_autocomplete();
            app.update_slash_autocomplete();
        }
        KeyCode::Backspace => {
            app.input_backspace();
            app.update_autocomplete();
            app.update_slash_autocomplete();
        }
        KeyCode::Delete => {
            app.input_delete();
            app.update_autocomplete();
            app.update_slash_autocomplete();
        }
        KeyCode::Left => {
            app.cursor_left();
            app.update_autocomplete();
            app.update_slash_autocomplete();
        }
        KeyCode::Right => {
            app.cursor_right();
            app.update_autocomplete();
            app.update_slash_autocomplete();
        }
        KeyCode::Home => { app.cursor_pos = 0; app.dismiss_autocomplete(); app.dismiss_slash(); }
        KeyCode::End => { app.cursor_pos = app.input.len(); app.dismiss_autocomplete(); app.dismiss_slash(); }
        KeyCode::Tab => { app.mode = app.mode.toggle(); app.clear_status(); }
        KeyCode::PageUp => { app.scroll_up(); }
        KeyCode::PageDown => { app.scroll_down(); }
        KeyCode::Esc => {
            if app.input.is_empty() { app.should_quit = true; }
            else { app.input.clear(); app.cursor_pos = 0; app.dismiss_autocomplete(); app.dismiss_slash(); }
        }
        _ => {}
    }
}

enum ListContext { Provider }

fn handle_key_list_picker(app: &mut App, key: KeyEvent, ctx: ListContext) {
    match key.code {
        KeyCode::Up | KeyCode::Char('k') => {
            let max = match &ctx { ListContext::Provider => ProviderKind::ALL.len() };
            app.list_up(max);
        }
        KeyCode::Down | KeyCode::Char('j') => {
            let max = match &ctx { ListContext::Provider => ProviderKind::ALL.len() };
            app.list_down(max);
        }
        KeyCode::Enter => match ctx {
            ListContext::Provider => handle_connect_pick_provider(app),
        },
        KeyCode::Esc => {
            app.screen = Screen::Main;
            app.fetched_models.clear();
            app.model_filter.clear();
            app.push_system("Cancelled.");
        }
        _ => {}
    }
}

fn handle_key_model_picker(app: &mut App, key: KeyEvent) {
    match key.code {
        KeyCode::Up => { let max = app.filtered_models().len(); app.list_up(max); }
        KeyCode::Down => { let max = app.filtered_models().len(); app.list_down(max); }
        KeyCode::Enter => { handle_model_pick(app); }
        KeyCode::Backspace => { app.model_filter.pop(); app.list_index = 0; }
        KeyCode::Esc => {
            app.screen = Screen::Main;
            app.fetched_models.clear();
            app.model_filter.clear();
            app.push_system("Cancelled.");
        }
        KeyCode::Char(c) => { app.model_filter.push(c); app.list_index = 0; }
        _ => {}
    }
}

fn handle_key_history_picker(app: &mut App, key: KeyEvent) {
    match key.code {
        KeyCode::Up => { let max = app.filtered_history().len(); app.list_up(max); }
        KeyCode::Down => { let max = app.filtered_history().len(); app.list_down(max); }
        KeyCode::Enter => { handle_history_pick(app); }
        KeyCode::Backspace => { app.history_filter.pop(); app.list_index = 0; }
        KeyCode::Esc => {
            app.screen = Screen::Main;
            app.history_sessions.clear();
            app.history_filter.clear();
            app.push_system("Cancelled.");
        }
        KeyCode::Char(c) => { app.history_filter.push(c); app.list_index = 0; }
        _ => {}
    }
}

fn handle_key_enter_key(
    app: &mut App,
    key: KeyEvent,
    tx: &mpsc::UnboundedSender<AsyncEvent>,
) {
    match key.code {
        KeyCode::Enter => { handle_connect_enter_key(app, tx); }
        KeyCode::Char(c) => { app.key_input_char(c); }
        KeyCode::Backspace => { app.key_input_backspace(); }
        KeyCode::Esc => {
            app.screen = Screen::Main;
            app.key_input.clear();
            app.push_system("Cancelled.");
        }
        _ => {}
    }
}
