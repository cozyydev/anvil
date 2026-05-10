use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::app::{Message, MessageRole};

/// Persisted chat session
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatSession {
    pub id: String,
    pub title: String,
    pub created_at: String,
    pub updated_at: String,
    pub cwd: String,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub mode: String,
    pub message_count: usize,
    pub messages: Vec<SessionMessage>,
}

/// Serializable message (mirrors app::Message)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionMessage {
    pub role: String,
    pub content: String,
}

impl From<&Message> for SessionMessage {
    fn from(m: &Message) -> Self {
        let role = match m.role {
            MessageRole::User => "user",
            MessageRole::Assistant => "assistant",
            MessageRole::System => "system",
            MessageRole::Tool => "tool",
        };
        SessionMessage {
            role: role.to_string(),
            content: m.content.clone(),
        }
    }
}

impl SessionMessage {
    pub fn to_app_message(&self) -> Message {
        let role = match self.role.as_str() {
            "user" => MessageRole::User,
            "assistant" => MessageRole::Assistant,
            "tool" => MessageRole::Tool,
            _ => MessageRole::System,
        };
        Message {
            role,
            content: self.content.clone(),
        }
    }
}

/// Summary info for history picker (without full messages)
#[derive(Debug, Clone)]
pub struct SessionSummary {
    #[allow(dead_code)]
    pub id: String,
    pub title: String,
    pub updated_at: String,
    pub cwd: String,
    pub message_count: usize,
    pub model: Option<String>,
    pub file_path: PathBuf,
}

/// Get history directory path
pub fn history_dir() -> Result<PathBuf> {
    let config_dir = dirs::config_dir()
        .context("Cannot find config directory")?
        .join("anvil")
        .join("history");
    Ok(config_dir)
}

/// Generate a short random ID
fn short_id() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    format!("{:x}", ts & 0xFFFFFFFF)
}

/// Generate ISO timestamp string
fn now_iso() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let d = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let secs = d.as_secs();
    // Simple UTC format
    let days_since_epoch = secs / 86400;
    let time_of_day = secs % 86400;
    let hours = time_of_day / 3600;
    let minutes = (time_of_day % 3600) / 60;
    let seconds = time_of_day % 60;

    // Approximate date calculation (good enough for display)
    let (year, month, day) = days_to_ymd(days_since_epoch);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        year, month, day, hours, minutes, seconds
    )
}

fn days_to_ymd(days: u64) -> (u64, u64, u64) {
    // Algorithm from http://howardhinnant.github.io/date_algorithms.html
    let z = days + 719468;
    let era = z / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d)
}

/// Create a new session from current app state
pub fn create_session(
    messages: &[Message],
    cwd: &str,
    provider: Option<&str>,
    model: Option<&str>,
    mode: &str,
) -> ChatSession {
    let id = short_id();
    let now = now_iso();

    // Title = first user message, truncated
    let title = messages
        .iter()
        .find(|m| m.role == MessageRole::User)
        .map(|m| {
            let t = m.content.trim();
            if t.len() > 60 {
                format!("{}...", &t[..57])
            } else {
                t.to_string()
            }
        })
        .unwrap_or_else(|| "New session".to_string());

    let session_messages: Vec<SessionMessage> = messages.iter().map(SessionMessage::from).collect();

    ChatSession {
        id,
        title,
        created_at: now.clone(),
        updated_at: now,
        cwd: cwd.to_string(),
        provider: provider.map(|s| s.to_string()),
        model: model.map(|s| s.to_string()),
        mode: mode.to_string(),
        message_count: session_messages.len(),
        messages: session_messages,
    }
}

/// Save session to disk
pub fn save_session(session: &mut ChatSession, messages: &[Message], mode: &str) -> Result<()> {
    let dir = history_dir()?;
    std::fs::create_dir_all(&dir)?;

    session.updated_at = now_iso();
    session.message_count = messages.len();
    session.mode = mode.to_string();
    session.messages = messages.iter().map(SessionMessage::from).collect();

    let filename = format!(
        "{}_{}.json",
        session.created_at.replace(':', "-").replace('Z', ""),
        session.id
    );
    let path = dir.join(filename);
    let json = serde_json::to_string_pretty(session)
        .context("Failed to serialize session")?;
    std::fs::write(&path, json)
        .with_context(|| format!("Failed to write session: {}", path.display()))?;

    Ok(())
}

/// List all session summaries, sorted by most recent first
pub fn list_sessions() -> Result<Vec<SessionSummary>> {
    let dir = history_dir()?;
    if !dir.exists() {
        return Ok(Vec::new());
    }

    let mut summaries = Vec::new();

    for entry in std::fs::read_dir(&dir)?.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }

        // Read and parse just enough for summary
        if let Ok(contents) = std::fs::read_to_string(&path) {
            if let Ok(session) = serde_json::from_str::<ChatSession>(&contents) {
                summaries.push(SessionSummary {
                    id: session.id,
                    title: session.title,
                    updated_at: session.updated_at,
                    cwd: session.cwd,
                    message_count: session.message_count,
                    model: session.model,
                    file_path: path,
                });
            }
        }
    }

    // Sort by updated_at descending (newest first)
    summaries.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    Ok(summaries)
}

/// Load a full session from file
pub fn load_session(path: &PathBuf) -> Result<ChatSession> {
    let contents = std::fs::read_to_string(path)
        .with_context(|| format!("Failed to read session: {}", path.display()))?;
    let session: ChatSession = serde_json::from_str(&contents)
        .with_context(|| "Failed to parse session JSON")?;
    Ok(session)
}

/// Delete sessions older than retention_days
pub fn cleanup_old_sessions(retention_days: u32) -> Result<usize> {
    let dir = history_dir()?;
    if !dir.exists() {
        return Ok(0);
    }

    let cutoff_secs = retention_days as u64 * 86400;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    let mut deleted = 0;

    for entry in std::fs::read_dir(&dir)?.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }

        // Check file modification time
        if let Ok(meta) = std::fs::metadata(&path) {
            if let Ok(modified) = meta.modified() {
                let file_secs = modified
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs();
                if now - file_secs > cutoff_secs {
                    if std::fs::remove_file(&path).is_ok() {
                        deleted += 1;
                    }
                }
            }
        }
    }

    // Also cap at 50 sessions max
    let mut sessions = list_sessions().unwrap_or_default();
    if sessions.len() > 50 {
        // Already sorted newest first, delete from end
        for s in sessions.drain(50..) {
            let _ = std::fs::remove_file(&s.file_path);
            deleted += 1;
        }
    }

    Ok(deleted)
}
