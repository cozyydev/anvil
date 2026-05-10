use crate::config::{AppConfig, ProviderKind};
use crate::provider::ModelInfo;
use crate::session::{ChatSession, SessionSummary};
use crate::tools::PendingToolCall;
use std::path::PathBuf;

/// Plan or Build - two big modes
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Plan,
    Build,
}

impl Mode {
    pub fn toggle(self) -> Self {
        match self {
            Mode::Plan => Mode::Build,
            Mode::Build => Mode::Plan,
        }
    }
}

impl std::fmt::Display for Mode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Mode::Plan => write!(f, "Plan"),
            Mode::Build => write!(f, "Build"),
        }
    }
}

/// What screen/modal currently showing
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Screen {
    /// Normal chat view
    Main,
    /// /connect flow - pick provider
    ConnectPickProvider,
    /// /connect flow - enter API key
    ConnectEnterKey,
    /// /connect flow - fetching models (loading)
    ConnectFetchingModels,
    /// /connect flow - pick model from list
    ConnectPickModel,
    /// /model flow - pick model from list
    ModelPicker,
    /// /model flow - fetching models (loading)
    ModelFetchingModels,
    /// Tool approval prompt (dangerous tool needs Y/N)
    #[allow(dead_code)]
    ToolApproval,
    /// /history flow - pick session from history
    HistoryPicker,
}

/// Message in conversation pane
#[derive(Debug, Clone)]
pub struct Message {
    pub role: MessageRole,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageRole {
    User,
    Assistant,
    System,
    Tool,
}

/// Full application state
pub struct App {
    /// Should app quit
    pub should_quit: bool,
    /// Current mode (Plan/Build)
    pub mode: Mode,
    /// Current screen/modal
    pub screen: Screen,
    /// User input buffer
    pub input: String,
    /// Cursor position in input
    pub cursor_pos: usize,
    /// Conversation messages
    pub messages: Vec<Message>,
    /// Persisted config
    pub config: AppConfig,
    /// Scroll offset for messages pane
    pub scroll_offset: u16,
    /// Status bar message (temporary)
    pub status_message: Option<String>,

    // --- Connect flow state ---
    /// Selected index in provider list
    pub list_index: usize,
    /// Temp API key input during connect flow
    pub key_input: String,
    /// Temp selected provider during connect flow
    pub connect_provider: Option<ProviderKind>,
    /// Fetched models list (for connect or model picker)
    pub fetched_models: Vec<ModelInfo>,
    /// Search filter for model picker
    pub model_filter: String,

    // --- @file autocomplete state ---
    /// Whether autocomplete popup is visible
    pub autocomplete_active: bool,
    /// List of matching file paths for autocomplete
    pub autocomplete_matches: Vec<String>,
    /// Selected index in autocomplete list
    pub autocomplete_index: usize,
    /// Byte position in input where the @ starts
    pub autocomplete_at_pos: usize,
    /// All project files (cached on startup, refreshable)
    pub project_files: Vec<String>,

    // --- /command autocomplete state ---
    /// Whether slash command popup is visible
    pub slash_active: bool,
    /// Matching slash commands
    pub slash_matches: Vec<(&'static str, &'static str)>,
    /// Selected index in slash popup
    pub slash_index: usize,
    /// Working directory
    #[allow(dead_code)]
    pub cwd: PathBuf,

    // --- Thinking indicator state ---
    /// Whether we're waiting for an AI response
    pub thinking: bool,
    /// Tick counter for animation (incremented each render frame)
    pub thinking_tick: usize,

    // --- Tool calling state ---
    /// Pending tool calls awaiting approval (dangerous tools)
    pub pending_approval: Vec<PendingToolCall>,
    /// Whether tools are enabled for chat
    pub tools_enabled: bool,

    // --- Web chat log ---
    /// Port the chat log server is running on (None if not started)
    pub web_server_port: Option<u16>,

    // --- Session/history state ---
    /// Current active session (for auto-save)
    pub current_session: Option<ChatSession>,
    /// Loaded session summaries for history picker
    pub history_sessions: Vec<SessionSummary>,
    /// Search filter for history picker
    pub history_filter: String,
}

impl App {
    pub fn new(config: AppConfig) -> Self {
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let project_files = scan_project_files(&cwd);
        let mut app = Self {
            should_quit: false,
            mode: Mode::Plan,
            screen: Screen::Main,
            input: String::new(),
            cursor_pos: 0,
            messages: Vec::new(),
            config,
            scroll_offset: 0,
            status_message: None,
            list_index: 0,
            key_input: String::new(),
            connect_provider: None,
            fetched_models: Vec::new(),
            model_filter: String::new(),
            autocomplete_active: false,
            autocomplete_matches: Vec::new(),
            autocomplete_index: 0,
            autocomplete_at_pos: 0,
            project_files,
            slash_active: false,
            slash_matches: Vec::new(),
            slash_index: 0,
            cwd,
            thinking: false,
            thinking_tick: 0,
            pending_approval: Vec::new(),
            tools_enabled: true,
            web_server_port: None,
            current_session: None,
            history_sessions: Vec::new(),
            history_filter: String::new(),
        };
        app.push_system("Welcome to Anvil. Type /help for commands.");
        app
    }

    /// Add system message to conversation
    pub fn push_system(&mut self, content: &str) {
        self.messages.push(Message {
            role: MessageRole::System,
            content: content.to_string(),
        });
        self.scroll_offset = 0; // auto-follow
    }

    /// Add user message to conversation
    pub fn push_user(&mut self, content: &str) {
        self.messages.push(Message {
            role: MessageRole::User,
            content: content.to_string(),
        });
        self.scroll_offset = 0;
    }

    /// Add assistant message to conversation
    pub fn push_assistant(&mut self, content: &str) {
        self.messages.push(Message {
            role: MessageRole::Assistant,
            content: content.to_string(),
        });
        self.scroll_offset = 0;
    }

    /// Add tool activity message to conversation
    pub fn push_tool(&mut self, content: &str) {
        self.messages.push(Message {
            role: MessageRole::Tool,
            content: content.to_string(),
        });
        self.scroll_offset = 0;
    }

    /// Set temporary status message
    pub fn set_status(&mut self, msg: &str) {
        self.status_message = Some(msg.to_string());
    }

    /// Clear status message
    pub fn clear_status(&mut self) {
        self.status_message = None;
    }

    /// Reset list selection state
    pub fn reset_list(&mut self) {
        self.list_index = 0;
    }

    /// Move list selection up
    pub fn list_up(&mut self, max: usize) {
        if max == 0 {
            return;
        }
        if self.list_index > 0 {
            self.list_index -= 1;
        } else {
            self.list_index = max - 1;
        }
    }

    /// Move list selection down
    pub fn list_down(&mut self, max: usize) {
        if max == 0 {
            return;
        }
        if self.list_index < max - 1 {
            self.list_index += 1;
        } else {
            self.list_index = 0;
        }
    }

    /// Insert char at cursor
    pub fn input_char(&mut self, c: char) {
        self.input.insert(self.cursor_pos, c);
        self.cursor_pos += c.len_utf8();
    }

    /// Delete char before cursor
    pub fn input_backspace(&mut self) {
        if self.cursor_pos > 0 {
            let prev = self.input[..self.cursor_pos]
                .char_indices()
                .last()
                .map(|(i, _)| i)
                .unwrap_or(0);
            self.input.remove(prev);
            self.cursor_pos = prev;
        }
    }

    /// Delete char at cursor
    pub fn input_delete(&mut self) {
        if self.cursor_pos < self.input.len() {
            self.input.remove(self.cursor_pos);
        }
    }

    /// Move cursor left
    pub fn cursor_left(&mut self) {
        if self.cursor_pos > 0 {
            self.cursor_pos = self.input[..self.cursor_pos]
                .char_indices()
                .last()
                .map(|(i, _)| i)
                .unwrap_or(0);
        }
    }

    /// Move cursor right
    pub fn cursor_right(&mut self) {
        if self.cursor_pos < self.input.len() {
            let next = self.input[self.cursor_pos..]
                .char_indices()
                .nth(1)
                .map(|(i, _)| self.cursor_pos + i)
                .unwrap_or(self.input.len());
            self.cursor_pos = next;
        }
    }

    /// Take input and clear buffer
    pub fn take_input(&mut self) -> String {
        let input = self.input.clone();
        self.input.clear();
        self.cursor_pos = 0;
        input
    }

    /// Insert char into key_input (for connect flow)
    pub fn key_input_char(&mut self, c: char) {
        self.key_input.push(c);
    }

    /// Backspace in key_input
    pub fn key_input_backspace(&mut self) {
        self.key_input.pop();
    }

    /// Take key_input and clear
    pub fn take_key_input(&mut self) -> String {
        let k = self.key_input.clone();
        self.key_input.clear();
        k
    }

    /// Scroll messages up
    pub fn scroll_up(&mut self) {
        self.scroll_offset = self.scroll_offset.saturating_add(1);
    }

    /// Scroll messages down
    pub fn scroll_down(&mut self) {
        self.scroll_offset = self.scroll_offset.saturating_sub(1);
    }

    /// Get filtered models based on current search filter
    pub fn filtered_models(&self) -> Vec<(usize, &ModelInfo)> {
        if self.model_filter.is_empty() {
            self.fetched_models.iter().enumerate().collect()
        } else {
            let query = self.model_filter.to_lowercase();
            self.fetched_models
                .iter()
                .enumerate()
                .filter(|(_, m)| {
                    m.id.to_lowercase().contains(&query)
                        || m.name.to_lowercase().contains(&query)
                })
                .collect()
        }
    }

    /// Clamp list_index to filtered model count
    #[allow(dead_code)]
    pub fn clamp_list_index_to_filtered(&mut self) {
        let count = self.filtered_models().len();
        if count == 0 {
            self.list_index = 0;
        } else if self.list_index >= count {
            self.list_index = count - 1;
        }
    }

    /// Update autocomplete state based on current input and cursor position.
    /// Looks backwards from cursor to find `@` that starts a file reference.
    pub fn update_autocomplete(&mut self) {
        let before_cursor = &self.input[..self.cursor_pos];

        // Find last '@' before cursor that is either at start or preceded by whitespace
        let at_pos = before_cursor.rfind('@');
        match at_pos {
            Some(pos) => {
                // Check @ is at start of input or preceded by space
                let valid_start = pos == 0 || self.input.as_bytes().get(pos - 1) == Some(&b' ');
                if !valid_start {
                    self.autocomplete_active = false;
                    self.autocomplete_matches.clear();
                    return;
                }

                let query = &before_cursor[pos + 1..];

                // Don't show popup if there's a space after the file reference
                // (user already completed it)
                if query.contains(' ') {
                    self.autocomplete_active = false;
                    self.autocomplete_matches.clear();
                    return;
                }

                self.autocomplete_at_pos = pos;
                let query_lower = query.to_lowercase();

                self.autocomplete_matches = self
                    .project_files
                    .iter()
                    .filter(|f| {
                        if query_lower.is_empty() {
                            true // show all when just "@"
                        } else {
                            f.to_lowercase().contains(&query_lower)
                        }
                    })
                    .take(20) // limit popup size
                    .cloned()
                    .collect();

                self.autocomplete_active = !self.autocomplete_matches.is_empty();
                // Clamp index
                if self.autocomplete_index >= self.autocomplete_matches.len() {
                    self.autocomplete_index = 0;
                }
            }
            None => {
                self.autocomplete_active = false;
                self.autocomplete_matches.clear();
            }
        }
    }

    /// Accept currently selected autocomplete match
    pub fn accept_autocomplete(&mut self) {
        if !self.autocomplete_active || self.autocomplete_matches.is_empty() {
            return;
        }

        let selected = self.autocomplete_matches[self.autocomplete_index].clone();
        let at_pos = self.autocomplete_at_pos;

        // Replace from @ to cursor_pos with @filepath
        let after_cursor = self.input[self.cursor_pos..].to_string();
        let before_at = self.input[..at_pos].to_string();
        let replacement = format!("@{} ", selected);
        let new_cursor = before_at.len() + replacement.len();

        self.input = format!("{}{}{}", before_at, replacement, after_cursor);
        self.cursor_pos = new_cursor;

        self.autocomplete_active = false;
        self.autocomplete_matches.clear();
        self.autocomplete_index = 0;
    }

    /// Dismiss autocomplete
    pub fn dismiss_autocomplete(&mut self) {
        self.autocomplete_active = false;
        self.autocomplete_matches.clear();
        self.autocomplete_index = 0;
    }

    /// Move autocomplete selection up
    pub fn autocomplete_up(&mut self) {
        if self.autocomplete_matches.is_empty() {
            return;
        }
        if self.autocomplete_index > 0 {
            self.autocomplete_index -= 1;
        } else {
            self.autocomplete_index = self.autocomplete_matches.len() - 1;
        }
    }

    /// Move autocomplete selection down
    pub fn autocomplete_down(&mut self) {
        if self.autocomplete_matches.is_empty() {
            return;
        }
        if self.autocomplete_index < self.autocomplete_matches.len() - 1 {
            self.autocomplete_index += 1;
        } else {
            self.autocomplete_index = 0;
        }
    }

    // --- Slash command autocomplete ---

    const SLASH_COMMANDS: &'static [(&'static str, &'static str)] = &[
        ("/help", "Show available commands"),
        ("/connect", "Connect to AI provider"),
        ("/model", "Switch model"),
        ("/clear", "Clear conversation"),
        ("/tools", "Toggle tool calling"),
        ("/caveman", "Toggle caveman mode"),
        ("/history", "Browse session history"),
        ("/link", "Open web chat viewer"),
        ("/quit", "Exit anvil"),
    ];

    /// Update slash command autocomplete based on input
    pub fn update_slash_autocomplete(&mut self) {
        // Only trigger when input starts with / and cursor is in the command word
        let input = &self.input;
        if !input.starts_with('/') || input.contains(' ') {
            self.slash_active = false;
            self.slash_matches.clear();
            return;
        }

        let query = input.to_lowercase();
        self.slash_matches = Self::SLASH_COMMANDS
            .iter()
            .filter(|(cmd, _)| cmd.starts_with(&query) || cmd.contains(&query[1..]))
            .copied()
            .collect();

        self.slash_active = !self.slash_matches.is_empty();
        if self.slash_index >= self.slash_matches.len() {
            self.slash_index = 0;
        }
    }

    /// Accept selected slash command
    pub fn accept_slash(&mut self) {
        if !self.slash_active || self.slash_matches.is_empty() {
            return;
        }
        let (cmd, _) = self.slash_matches[self.slash_index];
        self.input = cmd.to_string();
        self.cursor_pos = self.input.len();
        self.slash_active = false;
        self.slash_matches.clear();
        self.slash_index = 0;
    }

    /// Dismiss slash autocomplete
    pub fn dismiss_slash(&mut self) {
        self.slash_active = false;
        self.slash_matches.clear();
        self.slash_index = 0;
    }

    /// Move slash selection up
    pub fn slash_up(&mut self) {
        if self.slash_matches.is_empty() { return; }
        if self.slash_index > 0 { self.slash_index -= 1; }
        else { self.slash_index = self.slash_matches.len() - 1; }
    }

    /// Move slash selection down
    pub fn slash_down(&mut self) {
        if self.slash_matches.is_empty() { return; }
        if self.slash_index < self.slash_matches.len() - 1 { self.slash_index += 1; }
        else { self.slash_index = 0; }
    }
}

/// Scan project files from cwd, respecting common ignores
fn scan_project_files(cwd: &PathBuf) -> Vec<String> {
    let mut files = Vec::new();
    walk_dir(cwd, cwd, &mut files, 0);
    files.sort();
    files
}

/// Recursive directory walk, skip hidden dirs and common build artifacts
fn walk_dir(base: &PathBuf, dir: &PathBuf, files: &mut Vec<String>, depth: usize) {
    // Limit depth to avoid huge trees
    if depth > 10 {
        return;
    }

    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };

    for entry in entries.flatten() {
        let path = entry.path();
        let file_name = entry.file_name();
        let name = file_name.to_string_lossy();

        // Skip hidden files/dirs
        if name.starts_with('.') {
            continue;
        }

        // Skip common build/dependency directories
        if path.is_dir() {
            match name.as_ref() {
                "node_modules" | "target" | "dist" | "build" | ".git" | "__pycache__"
                | "vendor" | ".next" | "out" | "coverage" => continue,
                _ => {
                    walk_dir(base, &path, files, depth + 1);
                }
            }
        } else {
            // Store relative path from cwd
            if let Ok(rel) = path.strip_prefix(base) {
                files.push(rel.to_string_lossy().to_string());
            }
        }
    }
}

impl App {
    /// Get filtered history sessions based on search filter
    pub fn filtered_history(&self) -> Vec<&SessionSummary> {
        if self.history_filter.is_empty() {
            self.history_sessions.iter().collect()
        } else {
            let query = self.history_filter.to_lowercase();
            self.history_sessions
                .iter()
                .filter(|s| {
                    s.title.to_lowercase().contains(&query)
                        || s.cwd.to_lowercase().contains(&query)
                        || s.model.as_deref().unwrap_or("").to_lowercase().contains(&query)
                })
                .collect()
        }
    }
}
