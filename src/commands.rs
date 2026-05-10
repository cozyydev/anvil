use anyhow::Result;
use std::path::Path;
use tokio::sync::mpsc;

use crate::app::{App, MessageRole, Mode, Screen};
use crate::config::{self, ProviderKind};
use crate::provider::openrouter::OpenRouterProvider;
use crate::provider::{ChatMessage, ChatResponse, ModelInfo, Provider, Role};
use crate::session;
use crate::tools::{self, ToolDef};

/// Parsed slash command
#[derive(Debug)]
pub enum SlashCommand {
    Help,
    Quit,
    Connect,
    Model,
    Clear,
    Tools,
    Caveman,
    Link,
    History,
    Unknown(String),
}

/// Parse input into slash command or None (plain chat)
pub fn parse_command(input: &str) -> Option<SlashCommand> {
    let trimmed = input.trim();
    if !trimmed.starts_with('/') {
        return None;
    }
    let cmd = trimmed.split_whitespace().next().unwrap_or("").to_lowercase();
    Some(match cmd.as_str() {
        "/help" => SlashCommand::Help,
        "/quit" | "/q" | "/exit" => SlashCommand::Quit,
        "/connect" => SlashCommand::Connect,
        "/model" => SlashCommand::Model,
        "/clear" => SlashCommand::Clear,
        "/tools" => SlashCommand::Tools,
        "/caveman" => SlashCommand::Caveman,
        "/link" => SlashCommand::Link,
        "/history" => SlashCommand::History,
        _ => SlashCommand::Unknown(cmd),
    })
}

/// Async events sent back from background tasks
#[derive(Debug)]
pub enum AsyncEvent {
    ModelsFetched(Result<Vec<ModelInfo>, String>),
    /// Intermediate streaming chunk from tool loop (shows progress in real time)
    StreamChunk(StreamChunkKind),
    /// Tool loop fully completed
    ToolLoopDone(Result<(), String>),
}

/// Kinds of streaming chunks during tool loop
#[derive(Debug)]
pub enum StreamChunkKind {
    /// Assistant text (intermediate thoughts, explanations)
    AssistantText(String),
    /// Tool is being called
    ToolCall { name: String, args_preview: String },
    /// Tool finished
    ToolResult { name: String, status: String, summary: String },
    /// File was written by write_file tool
    FileWritten { path: String, bytes: usize },
}

/// Handle submitted input on main screen
pub fn handle_main_input(app: &mut App, tx: &mpsc::UnboundedSender<AsyncEvent>) {
    let raw = app.take_input();
    let trimmed = raw.trim().to_string();
    if trimmed.is_empty() {
        return;
    }

    match parse_command(&trimmed) {
        Some(SlashCommand::Help) => {
            app.push_system(
                "Commands: /help /connect /model /clear /tools /caveman /link /quit\n\
                 Keys: Tab=mode  PgUp/PgDn=scroll  @file=reference\n\
                 Modes: Plan (analyze) | Build (implement via tools)"
            );
        }
        Some(SlashCommand::Quit) => {
            app.should_quit = true;
        }
        Some(SlashCommand::Connect) => {
            app.screen = Screen::ConnectPickProvider;
            app.reset_list();
            app.push_system("Starting /connect flow...");
        }
        Some(SlashCommand::Model) => {
            if app.config.active_provider.is_none() {
                app.push_system("No provider connected. Use /connect first.");
                return;
            }
            let provider_kind = app.config.active_provider.clone().unwrap();
            let api_key = app.config.provider_config(&provider_kind).api_key.clone();
            if api_key.is_none() {
                app.push_system("No API key set. Use /connect first.");
                return;
            }
            app.screen = Screen::ModelFetchingModels;
            app.push_system("Fetching models...");
            let tx = tx.clone();
            let key = api_key.unwrap();
            let pk = provider_kind;
            tokio::spawn(async move {
                let result = fetch_models_for_provider(&pk, &key).await;
                let _ = tx.send(AsyncEvent::ModelsFetched(
                    result.map_err(|e| e.to_string()),
                ));
            });
        }
        Some(SlashCommand::Clear) => {
            app.messages.clear();
            app.scroll_offset = 0;
            app.push_system("Conversation cleared.");
        }
        Some(SlashCommand::Tools) => {
            app.tools_enabled = !app.tools_enabled;
            if app.tools_enabled {
                app.push_system("Tools enabled.");
            } else {
                app.push_system("Tools disabled.");
            }
        }
        Some(SlashCommand::Caveman) => {
            app.config.caveman_mode = !app.config.caveman_mode;
            if app.config.caveman_mode {
                app.push_system("Caveman mode ON. AI talk terse now. Much less token.");
            } else {
                app.push_system("Caveman mode off. AI back to normal speech.");
            }
            let _ = config::save_config(&app.config);
        }
        Some(SlashCommand::Link) => {
            start_web_viewer(app);
        }
        Some(SlashCommand::History) => {
            match session::list_sessions() {
                Ok(sessions) => {
                    if sessions.is_empty() {
                        app.push_system("No saved sessions found.");
                    } else {
                        app.history_sessions = sessions;
                        app.history_filter.clear();
                        app.reset_list();
                        app.screen = Screen::HistoryPicker;
                    }
                }
                Err(e) => {
                    app.push_system(&format!("Failed to load history: {}", e));
                }
            }
        }
        Some(SlashCommand::Unknown(cmd)) => {
            app.push_system(&format!(
                "Unknown command: {}. Type /help for commands.",
                cmd
            ));
        }
        None => {
            app.push_user(&trimmed);
            send_chat(app, &trimmed, tx);
        }
    }
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// Connect / Model handlers (unchanged)
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

pub fn handle_connect_pick_provider(app: &mut App) {
    let providers = ProviderKind::ALL;
    if app.list_index >= providers.len() {
        return;
    }
    let selected = providers[app.list_index].clone();
    app.connect_provider = Some(selected);
    app.key_input.clear();
    app.screen = Screen::ConnectEnterKey;
}

pub fn handle_connect_enter_key(app: &mut App, tx: &mpsc::UnboundedSender<AsyncEvent>) {
    let key = app.take_key_input();
    if key.is_empty() {
        app.set_status("API key cannot be empty");
        return;
    }
    let provider_kind = match &app.connect_provider {
        Some(p) => p.clone(),
        None => { app.screen = Screen::Main; return; }
    };
    app.config.provider_config_mut(&provider_kind).api_key = Some(key.clone());
    app.config.active_provider = Some(provider_kind.clone());
    app.screen = Screen::ConnectFetchingModels;
    app.push_system(&format!("Connected to {}. Fetching models...", provider_kind));
    let tx = tx.clone();
    let pk = provider_kind;
    tokio::spawn(async move {
        let result = fetch_models_for_provider(&pk, &key).await;
        let _ = tx.send(AsyncEvent::ModelsFetched(result.map_err(|e| e.to_string())));
    });
}

pub fn handle_models_fetched(app: &mut App, result: Result<Vec<ModelInfo>, String>) {
    match result {
        Ok(models) => {
            if models.is_empty() {
                app.push_system("No models found.");
                app.screen = Screen::Main;
                return;
            }
            app.fetched_models = models;
            app.model_filter.clear();
            app.reset_list();
            if app.screen == Screen::ConnectFetchingModels {
                app.screen = Screen::ConnectPickModel;
            } else {
                app.screen = Screen::ModelPicker;
            }
        }
        Err(e) => {
            app.push_system(&format!("Failed to fetch models: {}", e));
            app.screen = Screen::Main;
        }
    }
}

pub fn handle_model_pick(app: &mut App) {
    let filtered = app.filtered_models();
    if app.list_index >= filtered.len() { return; }
    let (_orig_idx, model_ref) = filtered[app.list_index];
    let model = model_ref.clone();
    let provider_kind = app.config.active_provider.clone().expect("Provider must be set");
    app.config.provider_config_mut(&provider_kind).model = Some(model.id.clone());
    if let Err(e) = config::save_config(&app.config) {
        app.push_system(&format!("Warning: failed to save config: {}", e));
    } else {
        app.push_system("Config saved.");
    }
    app.push_system(&format!("Model set to: {} ({})", model.name, model.id));
    app.fetched_models.clear();
    app.model_filter.clear();
    app.screen = Screen::Main;
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// Chat + Streaming Tool Loop
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

fn send_chat(app: &mut App, user_msg: &str, tx: &mpsc::UnboundedSender<AsyncEvent>) {
    let provider_kind = match &app.config.active_provider {
        Some(p) => p.clone(),
        None => { app.push_assistant("[No provider connected. Use /connect first.]"); return; }
    };
    let pc = app.config.provider_config(&provider_kind);
    let api_key = match &pc.api_key {
        Some(k) => k.clone(),
        None => { app.push_assistant("[No API key. Use /connect first.]"); return; }
    };
    let model = match &pc.model {
        Some(m) => m.clone(),
        None => { app.push_assistant("[No model selected. Use /model to pick one.]"); return; }
    };

    // @file references — separate text files from images
    let file_refs = extract_file_refs(user_msg);
    let mut file_context = String::new();
    let mut image_data_urls: Vec<(String, String)> = Vec::new(); // (data_url, filename)
    let cwd = std::env::current_dir().unwrap_or_default();

    for file_ref in &file_refs {
        let file_path = cwd.join(file_ref);

        if tools::is_image_file(file_ref) {
            // Image file — base64 encode for vision
            match tools::read_image_as_data_url(&file_path) {
                Ok(data_url) => {
                    let size = std::fs::metadata(&file_path)
                        .map(|m| m.len())
                        .unwrap_or(0);
                    app.push_system(&format!("Attached image: {} ({} bytes)", file_ref, size));
                    image_data_urls.push((data_url, file_ref.clone()));
                }
                Err(e) => {
                    app.push_system(&format!("Failed to read image {}: {}", file_ref, e));
                }
            }
        } else {
            // Text file — read contents into context
            match std::fs::read_to_string(&file_path) {
                Ok(contents) => {
                    file_context.push_str(&format!(
                        "\n--- File: {} ---\n{}\n--- End: {} ---\n",
                        file_ref, contents, file_ref
                    ));
                    app.push_system(&format!("Read file: {} ({} bytes)", file_ref, contents.len()));
                }
                Err(e) => {
                    app.push_system(&format!("Failed to read {}: {}", file_ref, e));
                }
            }
        }
    }

    let system_prompt = build_system_prompt(
        app.mode, &cwd, &file_context, app.tools_enabled, app.config.caveman_mode,
    );

    let mut messages: Vec<ChatMessage> = Vec::new();
    messages.push(ChatMessage::text(Role::System, &system_prompt));

    // Build history messages
    for m in &app.messages {
        match m.role {
            MessageRole::User => { messages.push(ChatMessage::text(Role::User, &m.content)); }
            MessageRole::Assistant => { messages.push(ChatMessage::text(Role::Assistant, &m.content)); }
            MessageRole::System | MessageRole::Tool => {}
        }
    }

    // If last message is the current user message AND has images, replace it with multipart
    if !image_data_urls.is_empty() {
        // Pop the last user message we just added (it's the current one)
        if let Some(last) = messages.last() {
            if matches!(last.role, Role::User) {
                messages.pop();
            }
        }
        // Re-add as multipart with images
        messages.push(ChatMessage::user_with_images(user_msg, image_data_urls));
    }

    let tools_enabled = app.tools_enabled;
    let tx = tx.clone();
    let pk = provider_kind;
    let cwd_clone = cwd.clone();

    tokio::spawn(async move {
        let result = run_tool_loop(&pk, &api_key, &model, messages, tools_enabled, &cwd_clone, &tx).await;
        let _ = tx.send(AsyncEvent::ToolLoopDone(result.map_err(|e| e.to_string())));
    });

    app.thinking = true;
    app.thinking_tick = 0;
}

/// Streaming tool loop — sends chunks back via tx as work happens
async fn run_tool_loop(
    provider_kind: &ProviderKind,
    api_key: &str,
    model: &str,
    mut messages: Vec<ChatMessage>,
    tools_enabled: bool,
    project_root: &Path,
    tx: &mpsc::UnboundedSender<AsyncEvent>,
) -> Result<()> {
    let tool_defs = if tools_enabled { tools::all_tool_defs() } else { Vec::new() };
    let tools_param: Option<&[ToolDef]> = if tool_defs.is_empty() { None } else { Some(&tool_defs) };
    let max_iterations = 25;

    for _iteration in 0..max_iterations {
        let response = send_to_provider(provider_kind, api_key, model, &messages, tools_param).await?;

        // Stream any assistant text immediately
        if let Some(ref content) = response.content {
            if !content.is_empty() {
                let _ = tx.send(AsyncEvent::StreamChunk(
                    StreamChunkKind::AssistantText(content.clone()),
                ));
            }
        }

        // No tool calls = final response, done
        if response.tool_calls.is_empty() {
            break;
        }

        // Append assistant message with tool calls to history
        messages.push(ChatMessage::assistant_tool_calls(
            response.content.clone(),
            response.tool_calls.clone(),
        ));

        // Execute each tool call and stream progress
        for tc in &response.tool_calls {
            // Show tool being called
            let args_preview = if tc.function.arguments.len() > 120 {
                format!("{}...", &tc.function.arguments[..120])
            } else {
                tc.function.arguments.clone()
            };
            let _ = tx.send(AsyncEvent::StreamChunk(StreamChunkKind::ToolCall {
                name: tc.function.name.clone(),
                args_preview,
            }));

            // Execute
            let mut result = tools::execute_tool(
                &tc.function.name, &tc.function.arguments, project_root,
            );
            result.tool_call_id = tc.id.clone();

            // Check if write_file wrote a file
            if tc.function.name == "write_file" && !result.is_error {
                if let Ok(args) = serde_json::from_str::<serde_json::Value>(&tc.function.arguments) {
                    if let Some(path) = args.get("path").and_then(|v| v.as_str()) {
                        let bytes = args.get("content").and_then(|v| v.as_str()).map(|c| c.len()).unwrap_or(0);
                        let _ = tx.send(AsyncEvent::StreamChunk(StreamChunkKind::FileWritten {
                            path: path.to_string(),
                            bytes,
                        }));
                    }
                }
            }

            // For read_image: inject actual image into messages for vision
            if tc.function.name == "read_image" && !result.is_error {
                if let Ok(args) = serde_json::from_str::<serde_json::Value>(&tc.function.arguments) {
                    if let Some(img_path) = args.get("path").and_then(|v| v.as_str()) {
                        let full_path = project_root.join(img_path);
                        if let Ok(data_url) = tools::read_image_as_data_url(&full_path) {
                            // After tool result, add a user message with the image
                            // so the model can actually see it on the next iteration
                            let _ = tx.send(AsyncEvent::StreamChunk(StreamChunkKind::ToolResult {
                                name: "read_image".to_string(),
                                status: "OK".to_string(),
                                summary: format!("Image {} attached for vision analysis", img_path),
                            }));

                            // Append tool result first
                            messages.push(ChatMessage::tool_result(&tc.id, &result.content));

                            // Then inject image as user message so model sees it
                            messages.push(ChatMessage::user_with_images(
                                &format!("[Image attached: {}]", img_path),
                                vec![(data_url, img_path.to_string())],
                            ));
                            continue; // skip normal tool result append below
                        }
                    }
                }
            }

            // Truncate for API context
            let content = if result.content.len() > 10_000 {
                format!("{}\n... [truncated, {} total bytes]", &result.content[..10_000], result.content.len())
            } else {
                result.content.clone()
            };

            messages.push(ChatMessage::tool_result(&tc.id, &content));

            // Stream tool result summary
            let status = if result.is_error { "ERROR".to_string() } else { "OK".to_string() };
            let summary = if result.content.len() > 200 {
                format!("{}...", &result.content[..200])
            } else {
                result.content
            };
            let _ = tx.send(AsyncEvent::StreamChunk(StreamChunkKind::ToolResult {
                name: tc.function.name.clone(),
                status,
                summary,
            }));
        }
    }

    Ok(())
}

/// Handle streaming chunks — add to UI in real time
pub fn handle_stream_chunk(app: &mut App, chunk: StreamChunkKind) {
    match chunk {
        StreamChunkKind::AssistantText(text) => {
            app.push_assistant(&text);
        }
        StreamChunkKind::ToolCall { name, args_preview } => {
            app.push_tool(&format!("calling {}({})", name, args_preview));
        }
        StreamChunkKind::ToolResult { name, status, summary } => {
            let display = if summary.len() > 150 {
                format!("{}...", &summary[..150])
            } else {
                summary
            };
            app.push_tool(&format!("[{}] {} → {}", status, name, display));
        }
        StreamChunkKind::FileWritten { path, bytes } => {
            app.push_system(&format!("Wrote {} ({} bytes)", path, bytes));
        }
    }
}

/// Handle tool loop completion
pub fn handle_tool_loop_done(app: &mut App, result: Result<(), String>) {
    app.thinking = false;
    if let Err(e) = result {
        app.push_assistant(&format!("[Error: {}]", e));
    }
    // Auto-save session after AI response
    auto_save_session(app);
}

/// Handle selecting a session from history picker
pub fn handle_history_pick(app: &mut App) {
    let filtered = app.filtered_history();
    if app.list_index >= filtered.len() {
        return;
    }
    let summary = filtered[app.list_index].clone();
    let file_path = summary.file_path.clone();

    match session::load_session(&file_path) {
        Ok(loaded) => {
            // Restore messages
            app.messages = loaded
                .messages
                .iter()
                .map(|m| m.to_app_message())
                .collect();
            app.current_session = Some(loaded);
            app.scroll_offset = 0;
            app.push_system(&format!(
                "Loaded session: {} ({} messages)",
                summary.title, summary.message_count
            ));
        }
        Err(e) => {
            app.push_system(&format!("Failed to load session: {}", e));
        }
    }

    app.history_sessions.clear();
    app.history_filter.clear();
    app.screen = Screen::Main;
}

/// Auto-save current session to disk
pub fn auto_save_session(app: &mut App) {
    // Only save if there are user messages (not just system welcome)
    let has_user_msg = app.messages.iter().any(|m| m.role == MessageRole::User);
    if !has_user_msg {
        return;
    }

    let cwd = std::env::current_dir()
        .unwrap_or_default()
        .display()
        .to_string();
    let provider = app.config.active_provider_name().to_string();
    let model = app.config.active_model().unwrap_or("none").to_string();
    let mode = app.mode.to_string();

    if let Some(ref mut session) = app.current_session {
        // Update existing session
        if let Err(e) = session::save_session(session, &app.messages, &mode) {
            // Silent fail — don't spam user
            let _ = e;
        }
    } else {
        // Create new session
        let mut new_session = session::create_session(
            &app.messages,
            &cwd,
            Some(&provider),
            Some(&model),
            &mode,
        );
        if let Err(e) = session::save_session(&mut new_session, &app.messages, &mode) {
            let _ = e;
        }
        app.current_session = Some(new_session);
    }
}

/// Handle approval of pending dangerous tool calls
pub fn handle_tool_approval(app: &mut App, approved: bool, _tx: &mpsc::UnboundedSender<AsyncEvent>) {
    let pending = std::mem::take(&mut app.pending_approval);
    app.screen = Screen::Main;
    if !approved {
        app.push_system("Tool execution denied by user.");
        for tc in &pending {
            app.push_tool(&format!("[denied] {} - not executed", tc.name));
        }
        return;
    }
    let cwd = std::env::current_dir().unwrap_or_default();
    for tc in &pending {
        app.push_tool(&format!("[approved] executing {}...", tc.name));
        let mut result = tools::execute_tool(&tc.name, &tc.arguments, &cwd);
        result.tool_call_id = tc.id.clone();
        let status = if result.is_error { "ERROR" } else { "OK" };
        let display = if result.content.len() > 300 {
            format!("{}...", &result.content[..300])
        } else {
            result.content.clone()
        };
        app.push_tool(&format!("[{}] {}: {}", status, tc.name, display));
    }
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// Web Chat Viewer (/link)
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

fn start_web_viewer(app: &mut App) {
    if let Some(port) = app.web_server_port {
        app.push_system(&format!("Web viewer already running: http://127.0.0.1:{}", port));
        return;
    }

    // Collect messages as HTML snapshot
    let port = 9458u16;
    let messages = app.messages.clone();
    app.web_server_port = Some(port);

    // Write initial HTML
    write_chat_html(&messages, port);

    // Start tiny HTTP server in background
    tokio::spawn(async move {
        use tokio::net::TcpListener;
        use tokio::io::AsyncWriteExt;

        let addr = format!("127.0.0.1:{}", port);
        let listener = match TcpListener::bind(&addr).await {
            Ok(l) => l,
            Err(_) => return,
        };

        loop {
            if let Ok((mut socket, _)) = listener.accept().await {
                let html_path = chat_html_path();
                let body = std::fs::read_to_string(&html_path).unwrap_or_else(|_| "<h1>anvil</h1>".to_string());
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = socket.write_all(response.as_bytes()).await;
            }
        }
    });

    let url = format!("http://127.0.0.1:{}", port);
    app.push_system(&format!("Web viewer started: {}", url));
    app.push_system("Open this URL in your browser to view chat.");
}

fn chat_html_path() -> std::path::PathBuf {
    std::env::temp_dir().join("anvil_chat.html")
}

/// Write messages as a styled HTML page
fn write_chat_html(messages: &[crate::app::Message], _port: u16) {
    let mut html = String::from(r#"<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width">
<title>Anvil Chat</title>
<meta http-equiv="refresh" content="3">
<style>
*{margin:0;padding:0;box-sizing:border-box}
body{background:#16161e;color:#c8c8dc;font-family:'JetBrains Mono',monospace;padding:2rem;max-width:900px;margin:0 auto}
h1{color:#ff64c8;margin-bottom:1.5rem;font-size:1.5rem}
.msg{margin-bottom:1rem;padding:0.75rem 1rem;border-radius:8px;line-height:1.6;white-space:pre-wrap;word-break:break-word}
.user{background:#1e1e2e;border-left:3px solid #ff64c8}
.user .role{color:#ff64c8;font-weight:bold}
.assistant{background:#1e1e2e;border-left:3px solid #64ffc8}
.assistant .role{color:#64ffc8;font-weight:bold}
.system{background:#1a1a28;border-left:3px solid #ffe664;opacity:0.7}
.system .role{color:#ffe664}
.tool{background:#1a1a28;border-left:3px solid #ffaf82;opacity:0.8}
.tool .role{color:#ffaf82}
.role{display:inline-block;margin-bottom:0.25rem;font-size:0.85rem}
code{background:#24243a;padding:2px 6px;border-radius:3px;font-size:0.9em}
pre{background:#24243a;padding:1rem;border-radius:6px;overflow-x:auto;margin:0.5rem 0}
</style></head><body><h1>Anvil Chat Log</h1>
"#);

    for msg in messages {
        let (class, role_label) = match msg.role {
            crate::app::MessageRole::User => ("user", "you"),
            crate::app::MessageRole::Assistant => ("assistant", "ai"),
            crate::app::MessageRole::System => ("system", "system"),
            crate::app::MessageRole::Tool => ("tool", "tool"),
        };
        let escaped = html_escape(&msg.content);
        html.push_str(&format!(
            "<div class=\"msg {}\"><span class=\"role\">{}</span><br>{}</div>\n",
            class, role_label, escaped
        ));
    }

    html.push_str("</body></html>");
    let _ = std::fs::write(chat_html_path(), html);
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Update web chat HTML if server is running (called after message changes)
pub fn update_web_chat(app: &App) {
    if let Some(port) = app.web_server_port {
        write_chat_html(&app.messages, port);
    }
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// System prompt
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

fn build_system_prompt(
    mode: Mode,
    cwd: &Path,
    file_context: &str,
    tools_enabled: bool,
    caveman_mode: bool,
) -> String {
    let cwd_str = cwd.display();

    let mode_instructions = match mode {
        Mode::Plan => {
            "You are in PLAN mode. Your job is to:\n\
             1. Read and analyze any referenced files carefully\n\
             2. Understand the user's request\n\
             3. Write a clear, step-by-step plan\n\
             4. List specific files that will be modified or created\n\
             5. At the end, ask the user if they want to proceed (suggest Build mode)\n\
             \n\
             Do NOT write implementation code in Plan mode. Only plan and analyze.\n\
             Use tools to explore the codebase if needed."
        }
        Mode::Build => {
            "You are in BUILD mode. Your job is to:\n\
             1. Use tools to read files and explore the codebase\n\
             2. Understand the user's request\n\
             3. Use the write_file tool to write/update files on disk\n\
             4. Use tools to verify your changes\n\
             \n\
             IMPORTANT: Use the write_file tool to write files. Do NOT output full file contents \
             in your text response if you already wrote them via write_file — just briefly \
             describe what you changed. This saves tokens and avoids redundancy."
        }
    };

    let tools_note = if tools_enabled {
        "\nYou have access to tools: pwd, list_dir, read_file, file_info, search_text, \
         write_file, apply_patch, run_shell. Use them to explore and modify the codebase."
    } else {
        "\nTools are currently disabled."
    };

    let caveman_note = if caveman_mode {
        "\n\nIMPORTANT COMMUNICATION STYLE — CAVEMAN MODE:\n\
         Respond terse like smart caveman. Drop articles (a/an/the), filler words, hedging.\n\
         Use fragments. Short synonyms (big not extensive, fix not implement a solution for).\n\
         Technical terms stay exact. Code blocks unchanged.\n\
         Pattern: [thing] [action] [reason]. [next step].\n\
         NOT: \"Sure! I'd be happy to help you with that. The issue is...\"\n\
         YES: \"Bug in auth middleware. Token expiry check use < not <=. Fix:\"\n\
         Keep all technical accuracy. Only fluff die."
    } else {
        ""
    };

    let mut prompt = format!(
        "You are Anvil, a terminal-based AI coding assistant.\n\
         Working directory: {}\n\
         Current mode: {}\n\
         \n\
         {}\n\
         {}\n\
         {}",
        cwd_str, mode, mode_instructions, tools_note, caveman_note
    );

    if !file_context.is_empty() {
        prompt.push_str(&format!(
            "\n\nThe user has referenced these files:\n{}\n",
            file_context
        ));
    }

    prompt
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// Helpers
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

fn extract_file_refs(input: &str) -> Vec<String> {
    let mut refs = Vec::new();
    let mut chars = input.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c == '@' {
            let valid_start = i == 0 || input.as_bytes().get(i - 1) == Some(&b' ');
            if !valid_start { continue; }
            let start = i + 1;
            let mut end = start;
            while let Some(&(j, ch)) = chars.peek() {
                if ch.is_whitespace() { break; }
                end = j + ch.len_utf8();
                chars.next();
            }
            if end > start {
                let path = &input[start..end];
                if path.contains('/') || path.contains('.') {
                    refs.push(path.to_string());
                }
            }
        }
    }
    refs
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// Provider dispatch
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

async fn fetch_models_for_provider(kind: &ProviderKind, api_key: &str) -> Result<Vec<ModelInfo>> {
    match kind {
        ProviderKind::OpenRouter => {
            let provider = OpenRouterProvider::new();
            provider.list_models(api_key).await
        }
        _ => anyhow::bail!("Provider {} not yet implemented.", kind),
    }
}

async fn send_to_provider(
    kind: &ProviderKind,
    api_key: &str,
    model: &str,
    messages: &[ChatMessage],
    tools: Option<&[ToolDef]>,
) -> Result<ChatResponse> {
    match kind {
        ProviderKind::OpenRouter => {
            let provider = OpenRouterProvider::new();
            provider.chat(api_key, model, messages, tools).await
        }
        _ => anyhow::bail!("Provider {} not yet implemented.", kind),
    }
}
