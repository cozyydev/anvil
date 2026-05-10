use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Which AI provider caveman talk to
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ProviderKind {
    OpenRouter,
    OpenAI,
    Anthropic,
    Gemini,
    Ollama,
}

impl std::fmt::Display for ProviderKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::OpenRouter => write!(f, "OpenRouter"),
            Self::OpenAI => write!(f, "OpenAI"),
            Self::Anthropic => write!(f, "Anthropic"),
            Self::Gemini => write!(f, "Gemini"),
            Self::Ollama => write!(f, "Ollama"),
        }
    }
}

impl ProviderKind {
    pub const ALL: &'static [ProviderKind] = &[
        ProviderKind::OpenRouter,
        ProviderKind::OpenAI,
        ProviderKind::Anthropic,
        ProviderKind::Gemini,
        ProviderKind::Ollama,
    ];
}

/// Provider-specific configuration
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProviderConfig {
    pub api_key: Option<String>,
    pub model: Option<String>,
}

/// Top-level persisted config
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub active_provider: Option<ProviderKind>,
    #[serde(default)]
    pub caveman_mode: bool,
    #[serde(default = "default_retention_days")]
    pub history_retention_days: u32,
    #[serde(default)]
    pub openrouter: ProviderConfig,
    #[serde(default)]
    pub openai: ProviderConfig,
    #[serde(default)]
    pub anthropic: ProviderConfig,
    #[serde(default)]
    pub gemini: ProviderConfig,
    #[serde(default)]
    pub ollama: ProviderConfig,
}

fn default_retention_days() -> u32 { 7 }

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            active_provider: None,
            caveman_mode: false,
            history_retention_days: 7,
            openrouter: ProviderConfig::default(),
            openai: ProviderConfig::default(),
            anthropic: ProviderConfig::default(),
            gemini: ProviderConfig::default(),
            ollama: ProviderConfig::default(),
        }
    }
}

impl AppConfig {
    /// Get config for specific provider
    pub fn provider_config(&self, kind: &ProviderKind) -> &ProviderConfig {
        match kind {
            ProviderKind::OpenRouter => &self.openrouter,
            ProviderKind::OpenAI => &self.openai,
            ProviderKind::Anthropic => &self.anthropic,
            ProviderKind::Gemini => &self.gemini,
            ProviderKind::Ollama => &self.ollama,
        }
    }

    /// Get mutable config for specific provider
    pub fn provider_config_mut(&mut self, kind: &ProviderKind) -> &mut ProviderConfig {
        match kind {
            ProviderKind::OpenRouter => &mut self.openrouter,
            ProviderKind::OpenAI => &mut self.openai,
            ProviderKind::Anthropic => &mut self.anthropic,
            ProviderKind::Gemini => &mut self.gemini,
            ProviderKind::Ollama => &mut self.ollama,
        }
    }

    /// Current active model name, if any
    pub fn active_model(&self) -> Option<&str> {
        self.active_provider
            .as_ref()
            .and_then(|p| self.provider_config(p).model.as_deref())
    }

    /// Current active provider name
    pub fn active_provider_name(&self) -> &str {
        self.active_provider
            .as_ref()
            .map(|p| match p {
                ProviderKind::OpenRouter => "OpenRouter",
                ProviderKind::OpenAI => "OpenAI",
                ProviderKind::Anthropic => "Anthropic",
                ProviderKind::Gemini => "Gemini",
                ProviderKind::Ollama => "Ollama",
            })
            .unwrap_or("none")
    }
}

/// Get path to config file: ~/.config/anvil/config.toml
pub fn config_path() -> Result<PathBuf> {
    let config_dir = dirs::config_dir()
        .context("Cannot find config directory")?
        .join("anvil");
    Ok(config_dir.join("config.toml"))
}

/// Load config from disk, or return default if not found
pub fn load_config() -> Result<AppConfig> {
    let path = config_path()?;
    if path.exists() {
        let contents = std::fs::read_to_string(&path)
            .with_context(|| format!("Failed to read config: {}", path.display()))?;
        let config: AppConfig =
            toml::from_str(&contents).with_context(|| "Failed to parse config TOML")?;
        Ok(config)
    } else {
        Ok(AppConfig::default())
    }
}

/// Save config to disk
pub fn save_config(config: &AppConfig) -> Result<()> {
    let path = config_path()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create config dir: {}", parent.display()))?;
    }
    let contents = toml::to_string_pretty(config).context("Failed to serialize config")?;
    std::fs::write(&path, contents)
        .with_context(|| format!("Failed to write config: {}", path.display()))?;
    Ok(())
}
