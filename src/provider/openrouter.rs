use anyhow::{Context, Result};
use async_trait::async_trait;
use reqwest::Client;
use serde::{Deserialize, Serialize};

use crate::tools::ToolDef;
use super::{ChatMessage, ChatResponse, ModelInfo, Provider, ToolCall, ToolCallFunction};

const BASE_URL: &str = "https://openrouter.ai/api/v1";

/// OpenRouter provider - fully implemented with tool calling
pub struct OpenRouterProvider {
    client: Client,
}

impl OpenRouterProvider {
    pub fn new() -> Self {
        Self {
            client: Client::new(),
        }
    }
}

// --- API response types ---

#[derive(Debug, Deserialize)]
struct ModelsResponse {
    data: Vec<OpenRouterModel>,
}

#[derive(Debug, Deserialize)]
struct OpenRouterModel {
    id: String,
    name: String,
}

#[derive(Debug, Deserialize)]
struct ChatCompletionResponse {
    #[serde(default)]
    choices: Vec<Choice>,
}

#[derive(Debug, Deserialize)]
struct Choice {
    message: ResponseMessage,
    #[serde(default)]
    finish_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ResponseMessage {
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    tool_calls: Option<Vec<ResponseToolCall>>,
}

#[derive(Debug, Deserialize)]
struct ResponseToolCall {
    id: String,
    #[serde(rename = "type", default)]
    call_type: Option<String>,
    function: ResponseFunction,
}

#[derive(Debug, Deserialize)]
struct ResponseFunction {
    name: String,
    arguments: String,
}

// --- Request types ---

#[derive(Serialize)]
struct ChatRequest<'a> {
    model: &'a str,
    messages: &'a [ChatMessage],
    #[serde(skip_serializing_if = "Option::is_none")]
    tools: Option<&'a [ToolDef]>,
}

#[async_trait]
impl Provider for OpenRouterProvider {
    async fn list_models(&self, api_key: &str) -> Result<Vec<ModelInfo>> {
        let resp = self
            .client
            .get(format!("{}/models", BASE_URL))
            .header("Authorization", format!("Bearer {}", api_key))
            .send()
            .await
            .context("Failed to fetch models from OpenRouter")?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!("OpenRouter API error ({}): {}", status, body);
        }

        let models_resp: ModelsResponse = resp
            .json()
            .await
            .context("Failed to parse OpenRouter models response")?;

        let models = models_resp
            .data
            .into_iter()
            .map(|m| ModelInfo {
                id: m.id,
                name: m.name,
            })
            .collect();

        Ok(models)
    }

    async fn chat(
        &self,
        api_key: &str,
        model: &str,
        messages: &[ChatMessage],
        tools: Option<&[ToolDef]>,
    ) -> Result<ChatResponse> {
        let body = ChatRequest {
            model,
            messages,
            tools,
        };

        let resp = self
            .client
            .post(format!("{}/chat/completions", BASE_URL))
            .header("Authorization", format!("Bearer {}", api_key))
            .header("HTTP-Referer", "https://github.com/anvil-tui")
            .header("X-Title", "Anvil")
            .json(&body)
            .send()
            .await
            .context("Failed to send chat request to OpenRouter")?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!("OpenRouter chat error ({}): {}", status, body);
        }

        let body_text = resp
            .text()
            .await
            .context("Failed to read OpenRouter chat response body")?;

        let completion: ChatCompletionResponse = serde_json::from_str(&body_text)
            .with_context(|| {
                format!(
                    "Failed to parse OpenRouter chat response: {}",
                    &body_text[..body_text.len().min(200)]
                )
            })?;

        let choice = completion.choices.first();

        let content = choice.and_then(|c| c.message.content.clone());

        let tool_calls: Vec<ToolCall> = choice
            .and_then(|c| c.message.tool_calls.as_ref())
            .map(|tcs| {
                tcs.iter()
                    .map(|tc| ToolCall {
                        id: tc.id.clone(),
                        call_type: tc.call_type.clone().unwrap_or_else(|| "function".to_string()),
                        function: ToolCallFunction {
                            name: tc.function.name.clone(),
                            arguments: tc.function.arguments.clone(),
                        },
                    })
                    .collect()
            })
            .unwrap_or_default();

        let finish_reason = choice.and_then(|c| c.finish_reason.clone());
        let is_final = tool_calls.is_empty()
            || finish_reason.as_deref() == Some("stop")
            || finish_reason.as_deref() == Some("length");

        Ok(ChatResponse {
            content,
            tool_calls,
            is_final,
        })
    }

    fn name(&self) -> &str {
        "OpenRouter"
    }
}
