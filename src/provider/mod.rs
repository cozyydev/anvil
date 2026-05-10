pub mod openrouter;

use anyhow::Result;
use async_trait::async_trait;
use serde::{Deserialize, Serialize, Serializer, Deserializer};
use serde::ser::SerializeSeq;

use crate::tools::ToolDef;

/// Model info returned by provider
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
}

/// Chat message role
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
    Assistant,
    Tool,
}

/// A tool call request from the model
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    #[serde(rename = "type")]
    pub call_type: String,
    pub function: ToolCallFunction,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCallFunction {
    pub name: String,
    pub arguments: String,
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// Multipart content support (text + images)
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

/// A single content part — text or image
#[derive(Debug, Clone)]
pub enum ContentPart {
    Text(String),
    ImageUrl {
        /// data:image/png;base64,... or https://...
        url: String,
        detail: String, // "auto", "low", "high"
    },
}

impl Serialize for ContentPart {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        match self {
            ContentPart::Text(text) => {
                #[derive(Serialize)]
                struct T<'a> { r#type: &'a str, text: &'a str }
                T { r#type: "text", text }.serialize(s)
            }
            ContentPart::ImageUrl { url, detail } => {
                #[derive(Serialize)]
                struct Img<'a> { r#type: &'a str, image_url: ImgUrl<'a> }
                #[derive(Serialize)]
                struct ImgUrl<'a> { url: &'a str, detail: &'a str }
                Img { r#type: "image_url", image_url: ImgUrl { url, detail } }.serialize(s)
            }
        }
    }
}

/// Message content — either a plain string or multipart array.
/// Serializes as string when text-only, array when multipart.
#[derive(Debug, Clone)]
pub enum MessageContent {
    Text(String),
    Parts(Vec<ContentPart>),
}

impl Serialize for MessageContent {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        match self {
            MessageContent::Text(t) => s.serialize_str(t),
            MessageContent::Parts(parts) => {
                let mut seq = s.serialize_seq(Some(parts.len()))?;
                for part in parts {
                    seq.serialize_element(part)?;
                }
                seq.end()
            }
        }
    }
}

impl<'de> Deserialize<'de> for MessageContent {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        // When deserializing responses, content is always a string (or null)
        let val = serde_json::Value::deserialize(d)?;
        match val {
            serde_json::Value::String(s) => Ok(MessageContent::Text(s)),
            serde_json::Value::Array(arr) => {
                // Parse array of content parts — just extract text parts
                let mut text = String::new();
                for item in arr {
                    if let Some(t) = item.get("text").and_then(|v| v.as_str()) {
                        if !text.is_empty() { text.push('\n'); }
                        text.push_str(t);
                    }
                }
                Ok(MessageContent::Text(text))
            }
            serde_json::Value::Null => Ok(MessageContent::Text(String::new())),
            _ => Ok(MessageContent::Text(val.to_string())),
        }
    }
}

/// Single chat message — supports text, multipart, tool calls, and tool results
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: Role,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<MessageContent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<ToolCall>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
}

impl ChatMessage {
    /// Create a simple text message
    pub fn text(role: Role, content: &str) -> Self {
        Self {
            role,
            content: Some(MessageContent::Text(content.to_string())),
            tool_calls: None,
            tool_call_id: None,
        }
    }

    /// Create a user message with text + images
    pub fn user_with_images(text: &str, images: Vec<(String, String)>) -> Self {
        let mut parts = vec![ContentPart::Text(text.to_string())];
        for (data_url, _filename) in images {
            parts.push(ContentPart::ImageUrl {
                url: data_url,
                detail: "auto".to_string(),
            });
        }
        Self {
            role: Role::User,
            content: Some(MessageContent::Parts(parts)),
            tool_calls: None,
            tool_call_id: None,
        }
    }

    /// Create an assistant message with tool calls
    pub fn assistant_tool_calls(content: Option<String>, tool_calls: Vec<ToolCall>) -> Self {
        Self {
            role: Role::Assistant,
            content: content.map(MessageContent::Text),
            tool_calls: Some(tool_calls),
            tool_call_id: None,
        }
    }

    /// Create a tool result message
    pub fn tool_result(tool_call_id: &str, content: &str) -> Self {
        Self {
            role: Role::Tool,
            content: Some(MessageContent::Text(content.to_string())),
            tool_calls: None,
            tool_call_id: Some(tool_call_id.to_string()),
        }
    }

    /// Get content as plain text string (for display)
    #[allow(dead_code)]
    pub fn content_text(&self) -> Option<String> {
        self.content.as_ref().map(|c| match c {
            MessageContent::Text(t) => t.clone(),
            MessageContent::Parts(parts) => {
                parts
                    .iter()
                    .filter_map(|p| match p {
                        ContentPart::Text(t) => Some(t.as_str()),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            }
        })
    }
}

/// Response from a chat completion
#[derive(Debug, Clone)]
pub struct ChatResponse {
    pub content: Option<String>,
    pub tool_calls: Vec<ToolCall>,
    #[allow(dead_code)]
    pub is_final: bool,
}

/// Trait all providers must implement
#[allow(dead_code)]
#[async_trait]
pub trait Provider: Send + Sync {
    async fn list_models(&self, api_key: &str) -> Result<Vec<ModelInfo>>;
    async fn chat(
        &self,
        api_key: &str,
        model: &str,
        messages: &[ChatMessage],
        tools: Option<&[ToolDef]>,
    ) -> Result<ChatResponse>;
    fn name(&self) -> &str;
}
