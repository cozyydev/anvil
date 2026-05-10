use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style, Stylize},
    text::{Line, Span, Text},
    widgets::{Block, Borders, Clear, List, ListItem, Paragraph, Scrollbar,
              ScrollbarOrientation, ScrollbarState, Wrap},
    Frame,
};

use crate::app::{App, MessageRole, Mode, Screen};
use crate::config::ProviderKind;

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// Fish shell + Charm inspired — BRIGHT saturated neon on dark
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

// Background layers
const BG: Color = Color::Rgb(22, 22, 30);
const BG_SURFACE: Color = Color::Rgb(30, 30, 44);
const BG_OVERLAY: Color = Color::Rgb(36, 36, 54);

// Primary — full bright magenta/fuchsia
const FUCHSIA: Color = Color::Rgb(255, 80, 220);
const FUCHSIA_DIM: Color = Color::Rgb(200, 60, 160);

// Bright neon accents (fish shell vibrancy)
const LAVENDER: Color = Color::Rgb(200, 160, 255);    // bright purple
const MINT: Color = Color::Rgb(50, 255, 180);         // BRIGHT green (fish brgreen)
const PEACH: Color = Color::Rgb(255, 190, 110);       // bright orange-peach
const SKY: Color = Color::Rgb(80, 220, 255);          // BRIGHT cyan (fish brcyan)
const LEMON: Color = Color::Rgb(255, 240, 60);        // BRIGHT yellow (fish yellow)
const ROSE: Color = Color::Rgb(255, 100, 130);        // bright red-pink (fish brred)
const LIME: Color = Color::Rgb(120, 255, 80);         // BRIGHT lime green
const CORAL: Color = Color::Rgb(255, 100, 80);        // bright red/coral

// Text — MUCH brighter
const TEXT_BRIGHT: Color = Color::Rgb(255, 255, 255);  // Pure white
const TEXT_NORMAL: Color = Color::Rgb(230, 230, 245);  // Bright near-white
const TEXT_MUTED: Color = Color::Rgb(150, 150, 180);   // Still readable muted
const TEXT_DARK: Color = Color::Rgb(22, 22, 30);       // Text on bright bg

// Borders — brighter
const BORDER: Color = Color::Rgb(80, 70, 120);
const BORDER_BRIGHT: Color = Color::Rgb(140, 110, 200);

/// Main render entry point
pub fn render(f: &mut Frame, app: &App) {
    let size = f.area();

    // Fill deep background
    let bg_block = Block::default().style(Style::default().bg(BG));
    f.render_widget(bg_block, size);

    // Layout: header(3) | main(flex) | input(3)
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(5),
            Constraint::Length(3),
        ])
        .split(size);

    render_header(f, app, chunks[0]);
    render_messages(f, app, chunks[1]);
    render_input(f, app, chunks[2]);

    // Render @file autocomplete popup above input if active
    if app.autocomplete_active && app.screen == Screen::Main {
        render_autocomplete(f, app, chunks[2]);
    }

    // Render /slash command popup above input if active
    if app.slash_active && app.screen == Screen::Main {
        render_slash_popup(f, app, chunks[2]);
    }

    // Render modal overlay if in a flow
    match &app.screen {
        Screen::Main => {}
        Screen::ConnectPickProvider => render_provider_picker(f, app, size),
        Screen::ConnectEnterKey => render_key_input(f, app, size),
        Screen::ConnectFetchingModels | Screen::ModelFetchingModels => {
            render_loading(f, app, size)
        }
        Screen::ConnectPickModel | Screen::ModelPicker => render_model_picker(f, app, size),
        Screen::ToolApproval => render_tool_approval(f, app, size),
        Screen::HistoryPicker => render_history_picker(f, app, size),
    }
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// HEADER - bright badges, Charm-style pill labels
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

fn render_header(f: &mut Frame, app: &App, area: Rect) {
    let (mode_label, mode_bg, mode_fg) = match app.mode {
        Mode::Plan => (" Plan ", LAVENDER, TEXT_DARK),
        Mode::Build => (" Build ", MINT, TEXT_DARK),
    };

    let provider_name = app.config.active_provider_name();
    let model_name = app.config.active_model().unwrap_or("none");

    let model_display = if model_name.len() > 40 {
        format!("{}...", &model_name[..37])
    } else {
        model_name.to_string()
    };

    let header_line = Line::from(vec![
        // App name badge — hot fuchsia
        Span::styled(" ANVIL ", Style::default().fg(TEXT_DARK).bg(FUCHSIA).bold()),
        Span::styled("  ", Style::default().bg(BG_SURFACE)),
        // Provider badge — peach
        Span::styled(
            format!(" {} ", provider_name),
            Style::default().fg(TEXT_DARK).bg(PEACH).bold(),
        ),
        Span::styled("  ", Style::default().bg(BG_SURFACE)),
        // Model — sky blue text, no bg
        Span::styled(
            format!("{}", model_display),
            Style::default().fg(SKY).bg(BG_SURFACE),
        ),
        Span::styled("  ", Style::default().bg(BG_SURFACE)),
        // Mode badge — lavender or mint
        Span::styled(
            mode_label.to_string(),
            Style::default().fg(mode_fg).bg(mode_bg).bold(),
        ),
    ]);

    let header = Paragraph::new(header_line).block(
        Block::default()
            .borders(Borders::BOTTOM)
            .border_style(Style::default().fg(BORDER_BRIGHT))
            .style(Style::default().bg(BG_SURFACE)),
    );
    f.render_widget(header, area);
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// MESSAGES PANE - vivid role colors, styled prefixes
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

fn render_messages(f: &mut Frame, app: &App, area: Rect) {
    let inner_height = area.height.saturating_sub(2) as usize;

    let mut lines: Vec<Line> = Vec::new();
    for msg in &app.messages {
        match msg.role {
            MessageRole::User => {
                let content = &msg.content;
                let available_width = area.width.saturating_sub(4) as usize;
                let prefix = "▸ you ";
                let prefix_len = prefix.len();
                let wrapped = textwrap_simple(content, available_width.saturating_sub(prefix_len));
                for (i, line_str) in wrapped.iter().enumerate() {
                    if i == 0 {
                        lines.push(Line::from(vec![
                            Span::styled(
                                "▸ ",
                                Style::default().fg(FUCHSIA).add_modifier(Modifier::BOLD),
                            ),
                            Span::styled(
                                "you ",
                                Style::default().fg(FUCHSIA).add_modifier(Modifier::BOLD),
                            ),
                            Span::styled(
                                line_str.to_string(),
                                Style::default().fg(TEXT_BRIGHT),
                            ),
                        ]));
                    } else {
                        let pad = " ".repeat(prefix_len);
                        lines.push(Line::from(vec![
                            Span::raw(pad),
                            Span::styled(
                                line_str.to_string(),
                                Style::default().fg(TEXT_BRIGHT),
                            ),
                        ]));
                    }
                }
            }
            MessageRole::Assistant => {
                let content = &msg.content;
                let available_width = area.width.saturating_sub(4) as usize;
                let prefix = "▸ ai  ";
                let prefix_len = prefix.len();
                let wrapped = textwrap_simple(content, available_width.saturating_sub(prefix_len));
                for (i, line_str) in wrapped.iter().enumerate() {
                    if i == 0 {
                        lines.push(Line::from(vec![
                            Span::styled(
                                "▸ ",
                                Style::default().fg(MINT).add_modifier(Modifier::BOLD),
                            ),
                            Span::styled(
                                "ai  ",
                                Style::default().fg(MINT).add_modifier(Modifier::BOLD),
                            ),
                            Span::styled(
                                line_str.to_string(),
                                Style::default().fg(TEXT_NORMAL),
                            ),
                        ]));
                    } else {
                        let pad = " ".repeat(prefix_len);
                        lines.push(Line::from(vec![
                            Span::raw(pad),
                            Span::styled(
                                line_str.to_string(),
                                Style::default().fg(TEXT_NORMAL),
                            ),
                        ]));
                    }
                }
            }
            MessageRole::System => {
                let content = &msg.content;
                let available_width = area.width.saturating_sub(4) as usize;
                let prefix = "  ◆ ";
                let prefix_len = prefix.len();
                let wrapped = textwrap_simple(content, available_width.saturating_sub(prefix_len));
                for (i, line_str) in wrapped.iter().enumerate() {
                    if i == 0 {
                        lines.push(Line::from(vec![
                            Span::styled("  ", Style::default()),
                            Span::styled(
                                "◆ ",
                                Style::default().fg(LEMON),
                            ),
                            Span::styled(
                                line_str.to_string(),
                                Style::default().fg(TEXT_MUTED),
                            ),
                        ]));
                    } else {
                        let pad = " ".repeat(prefix_len);
                        lines.push(Line::from(vec![
                            Span::raw(pad),
                            Span::styled(
                                line_str.to_string(),
                                Style::default().fg(TEXT_MUTED),
                            ),
                        ]));
                    }
                }
            }
            MessageRole::Tool => {
                let content = &msg.content;
                let available_width = area.width.saturating_sub(4) as usize;
                let prefix = "  ⚙ ";
                let prefix_len = prefix.len();
                let wrapped = textwrap_simple(content, available_width.saturating_sub(prefix_len));
                for (i, line_str) in wrapped.iter().enumerate() {
                    if i == 0 {
                        lines.push(Line::from(vec![
                            Span::styled("  ", Style::default()),
                            Span::styled(
                                "⚙ ",
                                Style::default().fg(PEACH),
                            ),
                            Span::styled(
                                line_str.to_string(),
                                Style::default().fg(TEXT_MUTED),
                            ),
                        ]));
                    } else {
                        let pad = " ".repeat(prefix_len);
                        lines.push(Line::from(vec![
                            Span::raw(pad),
                            Span::styled(
                                line_str.to_string(),
                                Style::default().fg(TEXT_MUTED),
                            ),
                        ]));
                    }
                }
            }
        }
        // Blank line between messages
        lines.push(Line::from(""));
    }

    // Animated thinking indicator — pulsing fuchsia
    if app.thinking {
        let spinner_frames = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
        let frame = spinner_frames[app.thinking_tick % spinner_frames.len()];
        let dots = match (app.thinking_tick / 3) % 4 {
            0 => "",
            1 => ".",
            2 => "..",
            _ => "...",
        };
        // Cycle through accent colors for extra flair
        let spinner_colors = [FUCHSIA, LAVENDER, SKY, MINT, PEACH];
        let spinner_color = spinner_colors[app.thinking_tick % spinner_colors.len()];

        lines.push(Line::from(vec![
            Span::styled(
                format!("  {} ", frame),
                Style::default().fg(spinner_color).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("thinking{}", dots),
                Style::default().fg(FUCHSIA_DIM),
            ),
        ]));
        lines.push(Line::from(""));
    }

    // Calculate scroll
    // scroll_offset == 0 → follow latest (bottom)
    // scroll_offset > 0 → user scrolled up N lines from bottom
    let total = lines.len();
    let max_scroll = total.saturating_sub(inner_height);
    let scroll = if app.scroll_offset == 0 {
        max_scroll
    } else {
        max_scroll.saturating_sub(app.scroll_offset as usize)
    };

    let text = Text::from(lines);
    let messages = Paragraph::new(text)
        .scroll((scroll as u16, 0))
        .block(
            Block::default()
                .borders(Borders::NONE)
                .style(Style::default().bg(BG)),
        )
        .wrap(Wrap { trim: false });
    f.render_widget(messages, area);

    // Scrollbar — subtle lavender
    if total > inner_height {
        let mut scrollbar_state = ScrollbarState::new(total)
            .position(scroll);
        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .style(Style::default().fg(BORDER_BRIGHT));
        f.render_stateful_widget(scrollbar, area, &mut scrollbar_state);
    }
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// INPUT BAR - mode-colored label pill, bright cursor area
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

fn render_input(f: &mut Frame, app: &App, area: Rect) {
    let (label, label_bg) = match &app.status_message {
        Some(msg) => (msg.clone(), CORAL),
        None => match app.mode {
            Mode::Plan => ("plan".to_string(), LAVENDER),
            Mode::Build => ("build".to_string(), MINT),
        },
    };

    let input_line = Line::from(vec![
        Span::styled(
            format!(" {} ", label),
            Style::default().fg(TEXT_DARK).bg(label_bg).bold(),
        ),
        Span::styled(" ", Style::default().bg(BG_SURFACE)),
        Span::styled(&app.input, Style::default().fg(TEXT_BRIGHT).bg(BG_SURFACE)),
    ]);

    let input = Paragraph::new(input_line).block(
        Block::default()
            .borders(Borders::TOP)
            .border_style(Style::default().fg(BORDER_BRIGHT))
            .style(Style::default().bg(BG_SURFACE)),
    );
    f.render_widget(input, area);

    // Position cursor
    let prefix_width = label.len() as u16 + 3;
    let cursor_x = area.x + prefix_width + app.cursor_pos as u16;
    let cursor_y = area.y + 1;
    if cursor_x < area.x + area.width {
        f.set_cursor_position((cursor_x, cursor_y));
    }
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// @FILE AUTOCOMPLETE POPUP
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

fn render_autocomplete(f: &mut Frame, app: &App, input_area: Rect) {
    if app.autocomplete_matches.is_empty() {
        return;
    }

    let count = app.autocomplete_matches.len();
    let max_visible = count.min(10) as u16;
    let popup_height = max_visible + 2;

    let max_name_width = app
        .autocomplete_matches
        .iter()
        .map(|m| m.len())
        .max()
        .unwrap_or(20)
        .min(60) as u16;
    let popup_width = max_name_width + 6;

    let popup_x = input_area.x + 1;
    let popup_y = input_area.y.saturating_sub(popup_height);
    let popup_width = popup_width.min(input_area.width.saturating_sub(2));

    let popup_area = Rect::new(popup_x, popup_y, popup_width, popup_height);
    f.render_widget(Clear, popup_area);

    let visible = max_visible as usize;
    let scroll_start = if app.autocomplete_index >= visible {
        app.autocomplete_index - visible + 1
    } else {
        0
    };

    let items: Vec<ListItem> = app
        .autocomplete_matches
        .iter()
        .enumerate()
        .skip(scroll_start)
        .take(visible)
        .map(|(i, path)| {
            let selected = i == app.autocomplete_index;
            let style = if selected {
                Style::default().fg(TEXT_DARK).bg(FUCHSIA).bold()
            } else {
                Style::default().fg(LIME)
            };
            let marker = if selected { "▸ " } else { "  " };
            ListItem::new(Line::from(Span::styled(
                format!("{}{}", marker, path),
                style,
            )))
        })
        .collect();

    let title = format!(" @files ({}) ", count);
    let list = List::new(items).block(
        Block::default()
            .title(Span::styled(title, Style::default().fg(LIME).bold()))
            .borders(Borders::ALL)
            .border_style(Style::default().fg(MINT))
            .style(Style::default().bg(BG_OVERLAY)),
    );
    f.render_widget(list, popup_area);
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// /SLASH COMMAND POPUP
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

fn render_slash_popup(f: &mut Frame, app: &App, input_area: Rect) {
    if app.slash_matches.is_empty() {
        return;
    }

    let count = app.slash_matches.len();
    let max_visible = count.min(10) as u16;
    let popup_height = max_visible + 2;
    let popup_width = 45u16.min(input_area.width.saturating_sub(2));

    let popup_x = input_area.x + 1;
    let popup_y = input_area.y.saturating_sub(popup_height);

    let popup_area = Rect::new(popup_x, popup_y, popup_width, popup_height);
    f.render_widget(Clear, popup_area);

    let items: Vec<ListItem> = app
        .slash_matches
        .iter()
        .enumerate()
        .map(|(i, (cmd, desc))| {
            let selected = i == app.slash_index;
            if selected {
                let sel = Style::default().fg(TEXT_DARK).bg(FUCHSIA).bold();
                ListItem::new(Line::from(vec![
                    Span::styled("▸ ", sel),
                    Span::styled(format!("{:<12}", cmd), sel),
                    Span::styled(desc.to_string(), Style::default().fg(TEXT_DARK).bg(FUCHSIA)),
                ]))
            } else {
                ListItem::new(Line::from(vec![
                    Span::styled("  ", Style::default().bg(BG_OVERLAY)),
                    Span::styled(
                        format!("{:<12}", cmd),
                        Style::default().fg(MINT).bg(BG_OVERLAY).bold(),
                    ),
                    Span::styled(
                        desc.to_string(),
                        Style::default().fg(TEXT_NORMAL).bg(BG_OVERLAY),
                    ),
                ]))
            }
        })
        .collect();

    let title = format!(" Commands ({}) ", count);
    let list = List::new(items).block(
        Block::default()
            .title(Span::styled(title, Style::default().fg(SKY).bold()))
            .borders(Borders::ALL)
            .border_style(Style::default().fg(SKY))
            .style(Style::default().bg(BG_OVERLAY)),
    );
    f.render_widget(list, popup_area);
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// PROVIDER PICKER MODAL
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

fn render_provider_picker(f: &mut Frame, app: &App, area: Rect) {
    let modal = centered_rect(50, 60, area);
    f.render_widget(Clear, modal);

    let provider_colors = [FUCHSIA, SKY, LAVENDER, LEMON, MINT];

    let items: Vec<ListItem> = ProviderKind::ALL
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let selected = i == app.list_index;
            let color = provider_colors[i % provider_colors.len()];
            let style = if selected {
                Style::default().fg(TEXT_DARK).bg(color).bold()
            } else {
                Style::default().fg(color)
            };
            let marker = if selected { "▸ " } else { "  " };
            ListItem::new(Line::from(Span::styled(
                format!("{}{}", marker, p),
                style,
            )))
        })
        .collect();

    let list = List::new(items).block(
        Block::default()
            .title(Span::styled(" Select Provider ", Style::default().fg(FUCHSIA).bold()))
            .borders(Borders::ALL)
            .border_style(Style::default().fg(BORDER_BRIGHT))
            .style(Style::default().bg(BG_OVERLAY)),
    );
    f.render_widget(list, modal);

    let hint_area = Rect::new(modal.x + 1, modal.bottom() - 2, modal.width - 2, 1);
    let hint = Paragraph::new(Line::from(vec![
        Span::styled("↑/↓ ", Style::default().fg(PEACH).bold()),
        Span::styled("navigate  ", Style::default().fg(TEXT_MUTED)),
        Span::styled("Enter ", Style::default().fg(MINT).bold()),
        Span::styled("select  ", Style::default().fg(TEXT_MUTED)),
        Span::styled("Esc ", Style::default().fg(ROSE).bold()),
        Span::styled("cancel", Style::default().fg(TEXT_MUTED)),
    ]));
    f.render_widget(hint, hint_area);
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// API KEY INPUT MODAL
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

fn render_key_input(f: &mut Frame, app: &App, area: Rect) {
    let modal = centered_rect(60, 30, area);
    f.render_widget(Clear, modal);

    let provider_name = app
        .connect_provider
        .as_ref()
        .map(|p| p.to_string())
        .unwrap_or_else(|| "?".to_string());

    let masked: String = "●".repeat(app.key_input.len());

    let content = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled("  Provider: ", Style::default().fg(TEXT_MUTED)),
            Span::styled(
                &provider_name,
                Style::default().fg(PEACH).add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(""),
        Line::from(Span::styled(
            "  Enter API key:",
            Style::default().fg(LAVENDER),
        )),
        Line::from(Span::styled(
            format!("  {}", masked),
            Style::default().fg(MINT).add_modifier(Modifier::BOLD),
        )),
    ];

    let p = Paragraph::new(content).block(
        Block::default()
            .title(Span::styled(" API Key ", Style::default().fg(LEMON).bold()))
            .borders(Borders::ALL)
            .border_style(Style::default().fg(BORDER_BRIGHT))
            .style(Style::default().bg(BG_OVERLAY)),
    );
    f.render_widget(p, modal);

    let cursor_x = modal.x + 3 + app.key_input.len() as u16;
    let cursor_y = modal.y + 5;
    if cursor_x < modal.x + modal.width {
        f.set_cursor_position((cursor_x, cursor_y));
    }
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// LOADING MODAL
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

fn render_loading(f: &mut Frame, app: &App, area: Rect) {
    let modal = centered_rect(40, 15, area);
    f.render_widget(Clear, modal);

    let spinner_frames = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
    let frame = spinner_frames[app.thinking_tick % spinner_frames.len()];

    let content = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled(
                format!("  {} ", frame),
                Style::default().fg(FUCHSIA).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                "Fetching models...",
                Style::default().fg(SKY).add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(""),
        Line::from(Span::styled(
            "  Please wait.",
            Style::default().fg(TEXT_MUTED),
        )),
    ];

    let p = Paragraph::new(content).block(
        Block::default()
            .title(Span::styled(" Loading ", Style::default().fg(LEMON).bold()))
            .borders(Borders::ALL)
            .border_style(Style::default().fg(BORDER_BRIGHT))
            .style(Style::default().bg(BG_OVERLAY)),
    );
    f.render_widget(p, modal);
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// MODEL PICKER MODAL with search
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

fn render_model_picker(f: &mut Frame, app: &App, area: Rect) {
    let modal = centered_rect(70, 80, area);
    f.render_widget(Clear, modal);

    let inner = Rect::new(modal.x + 1, modal.y + 1, modal.width - 2, modal.height - 2);
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(3),
            Constraint::Length(1),
        ])
        .split(inner);

    let filtered = app.filtered_models();
    let total = app.fetched_models.len();
    let shown = filtered.len();
    let title = format!(" Select Model ({}/{}) ", shown, total);
    let border = Block::default()
        .title(Span::styled(title, Style::default().fg(FUCHSIA).bold()))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(BORDER_BRIGHT))
        .style(Style::default().bg(BG_OVERLAY));
    f.render_widget(border, modal);

    // Search input
    let search_line = Line::from(vec![
        Span::styled(" search ", Style::default().fg(TEXT_DARK).bg(LAVENDER).bold()),
        Span::styled(" ", Style::default().bg(BG_OVERLAY)),
        Span::styled(&app.model_filter, Style::default().fg(TEXT_BRIGHT).bg(BG_OVERLAY)),
    ]);
    let search = Paragraph::new(search_line).block(
        Block::default()
            .borders(Borders::BOTTOM)
            .border_style(Style::default().fg(BORDER))
            .style(Style::default().bg(BG_OVERLAY)),
    );
    f.render_widget(search, chunks[0]);

    let search_cursor_x = chunks[0].x + 10 + app.model_filter.len() as u16;
    let search_cursor_y = chunks[0].y;
    if search_cursor_x < chunks[0].x + chunks[0].width {
        f.set_cursor_position((search_cursor_x, search_cursor_y));
    }

    // Model list
    let visible_height = chunks[1].height as usize;
    let scroll_start = if app.list_index >= visible_height {
        app.list_index - visible_height + 1
    } else {
        0
    };

    let items: Vec<ListItem> = filtered
        .iter()
        .enumerate()
        .skip(scroll_start)
        .take(visible_height)
        .map(|(display_i, (_orig_i, m))| {
            let selected = display_i == app.list_index;
            let style = if selected {
                Style::default().fg(TEXT_DARK).bg(FUCHSIA).bold()
            } else {
                Style::default().fg(SKY)
            };
            let marker = if selected { "▸ " } else { "  " };
            let display = if m.name.is_empty() || m.name == m.id {
                m.id.clone()
            } else {
                format!("{} ({})", m.name, m.id)
            };
            ListItem::new(Line::from(Span::styled(
                format!("{}{}", marker, display),
                style,
            )))
        })
        .collect();

    let list = List::new(items).style(Style::default().bg(BG_OVERLAY));
    f.render_widget(list, chunks[1]);

    // Hint
    let hint = Paragraph::new(Line::from(vec![
        Span::styled("type ", Style::default().fg(PEACH).bold()),
        Span::styled("filter  ", Style::default().fg(TEXT_MUTED)),
        Span::styled("↑/↓ ", Style::default().fg(PEACH).bold()),
        Span::styled("navigate  ", Style::default().fg(TEXT_MUTED)),
        Span::styled("Enter ", Style::default().fg(MINT).bold()),
        Span::styled("select  ", Style::default().fg(TEXT_MUTED)),
        Span::styled("Esc ", Style::default().fg(ROSE).bold()),
        Span::styled("cancel", Style::default().fg(TEXT_MUTED)),
    ]));
    f.render_widget(hint, chunks[2]);
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// HISTORY PICKER MODAL
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

fn render_history_picker(f: &mut Frame, app: &App, area: Rect) {
    let modal = centered_rect(75, 80, area);
    f.render_widget(Clear, modal);

    let inner = Rect::new(modal.x + 1, modal.y + 1, modal.width - 2, modal.height - 2);
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),  // search bar
            Constraint::Min(3),    // session list
            Constraint::Length(1), // hint bar
        ])
        .split(inner);

    let filtered = app.filtered_history();
    let total = app.history_sessions.len();
    let shown = filtered.len();
    let title = format!(" Session History ({}/{}) ", shown, total);
    let border = Block::default()
        .title(Span::styled(title, Style::default().fg(LAVENDER).bold()))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(BORDER_BRIGHT))
        .style(Style::default().bg(BG_OVERLAY));
    f.render_widget(border, modal);

    // Search input
    let search_line = Line::from(vec![
        Span::styled(" search ", Style::default().fg(TEXT_DARK).bg(LAVENDER).bold()),
        Span::styled(" ", Style::default().bg(BG_OVERLAY)),
        Span::styled(&app.history_filter, Style::default().fg(TEXT_BRIGHT).bg(BG_OVERLAY)),
    ]);
    let search = Paragraph::new(search_line).block(
        Block::default()
            .borders(Borders::BOTTOM)
            .border_style(Style::default().fg(BORDER))
            .style(Style::default().bg(BG_OVERLAY)),
    );
    f.render_widget(search, chunks[0]);

    let search_cursor_x = chunks[0].x + 10 + app.history_filter.len() as u16;
    let search_cursor_y = chunks[0].y;
    if search_cursor_x < chunks[0].x + chunks[0].width {
        f.set_cursor_position((search_cursor_x, search_cursor_y));
    }

    // Session list
    let visible_height = chunks[1].height as usize;
    let scroll_start = if app.list_index >= visible_height {
        app.list_index - visible_height + 1
    } else {
        0
    };

    let items: Vec<ListItem> = filtered
        .iter()
        .enumerate()
        .skip(scroll_start)
        .take(visible_height)
        .map(|(display_i, s)| {
            let selected = display_i == app.list_index;
            let style = if selected {
                Style::default().fg(TEXT_DARK).bg(FUCHSIA).bold()
            } else {
                Style::default().fg(TEXT_NORMAL)
            };
            let marker = if selected { "▸ " } else { "  " };

            // Format: "date  title  (N msgs)  model"
            let date = if s.updated_at.len() >= 10 {
                &s.updated_at[..10]
            } else {
                &s.updated_at
            };
            let model_short = s.model.as_deref().unwrap_or("?");
            let model_display = if model_short.len() > 25 {
                format!("{}...", &model_short[..22])
            } else {
                model_short.to_string()
            };
            let title_display = if s.title.len() > 35 {
                format!("{}...", &s.title[..32])
            } else {
                s.title.clone()
            };

            let line_text = format!(
                "{}{} │ {} │ {}msgs │ {}",
                marker, date, title_display, s.message_count, model_display
            );

            ListItem::new(Line::from(Span::styled(line_text, style)))
        })
        .collect();

    let list = List::new(items).style(Style::default().bg(BG_OVERLAY));
    f.render_widget(list, chunks[1]);

    // Hint
    let hint = Paragraph::new(Line::from(vec![
        Span::styled("type ", Style::default().fg(PEACH).bold()),
        Span::styled("filter  ", Style::default().fg(TEXT_MUTED)),
        Span::styled("↑/↓ ", Style::default().fg(PEACH).bold()),
        Span::styled("navigate  ", Style::default().fg(TEXT_MUTED)),
        Span::styled("Enter ", Style::default().fg(MINT).bold()),
        Span::styled("load  ", Style::default().fg(TEXT_MUTED)),
        Span::styled("Esc ", Style::default().fg(ROSE).bold()),
        Span::styled("cancel", Style::default().fg(TEXT_MUTED)),
    ]));
    f.render_widget(hint, chunks[2]);
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// TOOL APPROVAL MODAL
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

fn render_tool_approval(f: &mut Frame, app: &App, area: Rect) {
    let modal = centered_rect(60, 50, area);
    f.render_widget(Clear, modal);

    let mut content_lines = vec![
        Line::from(""),
        Line::from(Span::styled(
            "  Dangerous tool(s) require approval:",
            Style::default().fg(CORAL).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
    ];

    for tc in &app.pending_approval {
        content_lines.push(Line::from(vec![
            Span::styled("  ⚙ ", Style::default().fg(PEACH)),
            Span::styled(
                &tc.name,
                Style::default().fg(FUCHSIA).add_modifier(Modifier::BOLD),
            ),
        ]));

        // Show truncated arguments
        let args_display = if tc.arguments.len() > 100 {
            format!("{}...", &tc.arguments[..100])
        } else {
            tc.arguments.clone()
        };
        content_lines.push(Line::from(Span::styled(
            format!("    {}", args_display),
            Style::default().fg(TEXT_MUTED),
        )));
        content_lines.push(Line::from(""));
    }

    content_lines.push(Line::from(""));
    content_lines.push(Line::from(vec![
        Span::styled("  Press ", Style::default().fg(TEXT_MUTED)),
        Span::styled("Y", Style::default().fg(MINT).add_modifier(Modifier::BOLD)),
        Span::styled(" to approve, ", Style::default().fg(TEXT_MUTED)),
        Span::styled("N", Style::default().fg(ROSE).add_modifier(Modifier::BOLD)),
        Span::styled(" to deny", Style::default().fg(TEXT_MUTED)),
    ]));

    let p = Paragraph::new(content_lines)
        .wrap(Wrap { trim: false })
        .block(
            Block::default()
                .title(Span::styled(
                    " Tool Approval ",
                    Style::default().fg(CORAL).bold(),
                ))
                .borders(Borders::ALL)
                .border_style(Style::default().fg(CORAL))
                .style(Style::default().bg(BG_OVERLAY)),
        );
    f.render_widget(p, modal);
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// HELPERS
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}

/// Simple text wrap - split long text into lines
fn textwrap_simple(text: &str, width: usize) -> Vec<String> {
    if width == 0 {
        return vec![text.to_string()];
    }
    let mut result = Vec::new();
    for line in text.lines() {
        if line.len() <= width {
            result.push(line.to_string());
        } else {
            let mut remaining = line;
            while remaining.len() > width {
                let break_at = remaining[..width]
                    .rfind(' ')
                    .unwrap_or(width);
                let break_at = if break_at == 0 { width } else { break_at };
                result.push(remaining[..break_at].to_string());
                remaining = remaining[break_at..].trim_start();
            }
            if !remaining.is_empty() {
                result.push(remaining.to_string());
            }
        }
    }
    if result.is_empty() {
        result.push(String::new());
    }
    result
}
