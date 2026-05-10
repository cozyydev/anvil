# Anvil

Terminal-first AI coding assistant. Built with Rust, Ratatui, and Crossterm.

## Build & Run

```bash
cargo build
cargo run
```

Or install globally:

```bash
cargo install --path .
anvil
```

## Getting Started

1. Run `anvil` in any project directory
2. Type `/connect` to set up your AI provider
3. Pick a provider, enter API key, choose a model
4. Start chatting — use `@file` to reference files, `Tab` to switch modes

## Configuration

Config stored at `~/.config/anvil/config.toml`. Set up via `/connect` or edit manually:

```toml
active_provider = "openrouter"
caveman_mode = false
history_retention_days = 7

[openrouter]
api_key = "your-key-here"
model = "anthropic/claude-sonnet-4"
```

## Providers

Anvil is architected for multiple providers. Currently implemented:

| Provider | Status | Notes |
|----------|--------|-------|
| OpenRouter | Full | Model listing, chat, tool calling, vision |
| OpenAI | Planned | Enum + trait ready |
| Anthropic | Planned | Enum + trait ready |
| Gemini | Planned | Enum + trait ready |
| Ollama | Planned | Enum + trait ready |

Provider trait in `src/provider/mod.rs` — add new providers by implementing `list_models()`, `chat()`, and `name()`.

## Commands

Type `/` to see autocomplete popup with all commands:

| Command | What it does |
|---------|-------------|
| `/help` | Show available commands |
| `/connect` | Connect to AI provider (pick provider → API key → model) |
| `/model` | Switch model for current provider |
| `/clear` | Clear conversation |
| `/tools` | Toggle tool calling on/off |
| `/caveman` | Toggle caveman mode (terse AI output, saves tokens) |
| `/history` | Browse and load previous sessions |
| `/link` | Start web viewer for chat log (auto-refreshing HTML) |
| `/quit` | Exit anvil |

## Keys

| Key | Action |
|-----|--------|
| `Tab` | Toggle Plan / Build mode |
| `PgUp/PgDn` | Scroll messages |
| Mouse scroll | Scroll messages / navigate lists |
| `@` | File autocomplete popup |
| `/` | Command autocomplete popup |
| `Esc` | Clear input / dismiss popup / exit |
| `Ctrl+C` | Force quit |

## Modes

**Plan** — AI reads files, analyzes code, writes step-by-step plan. Won't write code. Suggests switching to Build mode.

**Build** — AI uses tools to read, write, and modify files on disk. Uses `write_file` tool directly instead of dumping code in chat.

Press `Tab` to toggle. Current mode shown in header.

## Tool Calling

When enabled (default), AI has access to 10 tools:

| Tool | Safety | Description |
|------|--------|-------------|
| `pwd` | Safe | Get working directory |
| `list_dir` | Safe | List directory contents |
| `read_file` | Safe | Read file contents |
| `file_info` | Safe | File metadata (size, type, modified) |
| `search_text` | Safe | Regex search across files |
| `fetch_url` | Safe | Fetch URL contents (docs, APIs, web pages) |
| `read_image` | Safe | Load image for vision analysis |
| `write_file` | Dangerous | Write/create files |
| `apply_patch` | Dangerous | Apply unified diff to file |
| `run_shell` | Dangerous | Execute shell command |

Tool activity streams in real time — you see each tool call and result as it happens. Toggle with `/tools`.

## File References

Type `@` to get autocomplete popup of project files:

- `@src/main.rs` — text files get read into context
- `@screenshot.png` — images get base64 encoded and attached for vision analysis
- Multiple `@file` refs work in same message

Supported image formats: png, jpg, jpeg, gif, webp, bmp, svg.

## Vision / Image Support

Two ways AI can see images:

1. **`@image.png`** in your message — attached directly to the chat
2. **`read_image` tool** — AI can look at image files during tool loop

Works with any vision-capable model (Claude, GPT-4o, etc).

## Caveman Mode

Type `/caveman` to toggle. AI responds terse — drops filler, uses fragments, keeps technical accuracy. Saves ~65% output tokens. Inspired by [caveman](https://github.com/JuliusBrussee/caveman). Persists across restarts.

## Session History

Sessions auto-save after each AI response and on exit. Stored as JSON in `~/.config/anvil/history/`.

- `/history` — browse and load previous sessions
- Type to search/filter by title, project path, or model
- Auto-cleanup: sessions older than 7 days deleted on startup
- Configure retention: `history_retention_days` in config.toml

## Web Chat Viewer

Type `/link` to start a local web server at `http://127.0.0.1:9458`. Opens a styled HTML view of the full chat log that auto-refreshes every 3 seconds. Useful for reading long responses, searching, and scrolling.

## Architecture

```
src/
  main.rs            Entry point, terminal setup, async main loop
  app.rs             App state, modes, screens, input handling
  config.rs          TOML config persistence (~/.config/anvil/)
  commands.rs        Slash commands, chat send, tool loop, streaming
  event.rs           Keyboard, mouse, async event routing
  ui.rs              TUI rendering (fish shell + Charm inspired colors)
  tools.rs           Tool registry, 10 tool implementations
  session.rs         Session save/load/cleanup (7-day history)
  provider/
    mod.rs           Provider trait, message types (multipart/vision)
    openrouter.rs    OpenRouter API (models, chat, tools, vision)
```

## Dependencies

- **ratatui** + **crossterm** — TUI rendering + terminal control
- **tokio** — async runtime
- **reqwest** — HTTP client
- **serde** + **serde_json** + **toml** — serialization
- **dirs** — config directory resolution
- **anyhow** — error handling
- **async-trait** — async trait support
- **regex** — text search tool

## License

MIT
