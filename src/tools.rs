use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// Tool schema types (OpenAI-compatible function calling)
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

#[derive(Debug, Clone, Serialize)]
pub struct ToolDef {
    #[serde(rename = "type")]
    pub tool_type: String,
    pub function: FunctionDef,
}

#[derive(Debug, Clone, Serialize)]
pub struct FunctionDef {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

/// Whether a tool needs user approval before running
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum ToolSafety {
    Safe,
    Dangerous,
}

/// A pending tool call from the model
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct PendingToolCall {
    pub id: String,
    pub name: String,
    pub arguments: String,
    pub safety: ToolSafety,
}

/// Result of executing a tool
#[derive(Debug, Clone)]
pub struct ToolResult {
    pub tool_call_id: String,
    pub content: String,
    pub is_error: bool,
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// Tool registry
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

#[allow(dead_code)]
pub fn tool_safety(name: &str) -> ToolSafety {
    match name {
        "write_file" | "apply_patch" | "run_shell" => ToolSafety::Dangerous,
        _ => ToolSafety::Safe,
    }
}

/// Get all tool definitions for sending to the model
pub fn all_tool_defs() -> Vec<ToolDef> {
    vec![
        make_tool("pwd", "Get the current working directory.", serde_json::json!({
            "type": "object",
            "properties": {},
            "required": []
        })),
        make_tool("list_dir", "List files and directories at a given path. Returns names with trailing / for directories.", serde_json::json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "Relative path to list. Use '.' for current directory." }
            },
            "required": ["path"]
        })),
        make_tool("read_file", "Read the contents of a file.", serde_json::json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "Relative path to the file to read." }
            },
            "required": ["path"]
        })),
        make_tool("file_info", "Get metadata about a file: size, modified time, permissions.", serde_json::json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "Relative path to the file." }
            },
            "required": ["path"]
        })),
        make_tool("search_text", "Search for a regex pattern in files under a directory. Returns matching file paths and line numbers.", serde_json::json!({
            "type": "object",
            "properties": {
                "pattern": { "type": "string", "description": "Regex pattern to search for." },
                "path": { "type": "string", "description": "Directory to search in. Defaults to '.'." },
                "include": { "type": "string", "description": "Optional glob pattern to filter files, e.g. '*.rs'" }
            },
            "required": ["pattern"]
        })),
        make_tool("write_file", "Write content to a file. Creates the file if it doesn't exist, overwrites if it does. DANGEROUS: requires approval.", serde_json::json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "Relative path to write to." },
                "content": { "type": "string", "description": "Full file content to write." }
            },
            "required": ["path", "content"]
        })),
        make_tool("apply_patch", "Apply a unified diff patch to a file. DANGEROUS: requires approval.", serde_json::json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "Relative path of the file to patch." },
                "patch": { "type": "string", "description": "The unified diff content to apply." }
            },
            "required": ["path", "patch"]
        })),
        make_tool("run_shell", "Execute a shell command in the project directory. DANGEROUS: requires approval.", serde_json::json!({
            "type": "object",
            "properties": {
                "command": { "type": "string", "description": "The shell command to run." }
            },
            "required": ["command"]
        })),
        make_tool("fetch_url", "Fetch the contents of a URL. Returns the response body as text. Useful for reading documentation, API references, web pages, or any URL the user provides.", serde_json::json!({
            "type": "object",
            "properties": {
                "url": { "type": "string", "description": "The URL to fetch." }
            },
            "required": ["url"]
        })),
        make_tool("read_image", "Read an image file and describe what you see. The image will be attached to the next message for vision analysis. Returns a confirmation that the image was loaded.", serde_json::json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "Relative path to the image file (png, jpg, gif, webp)." }
            },
            "required": ["path"]
        })),
    ]
}

fn make_tool(name: &str, description: &str, parameters: Value) -> ToolDef {
    ToolDef {
        tool_type: "function".to_string(),
        function: FunctionDef {
            name: name.to_string(),
            description: description.to_string(),
            parameters,
        },
    }
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// Tool execution
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

/// Execute a tool call. `project_root` is the cwd/project dir for path resolution.
pub fn execute_tool(name: &str, arguments: &str, project_root: &Path) -> ToolResult {
    let args: HashMap<String, Value> = serde_json::from_str(arguments).unwrap_or_default();

    let result = match name {
        "pwd" => exec_pwd(project_root),
        "list_dir" => exec_list_dir(&args, project_root),
        "read_file" => exec_read_file(&args, project_root),
        "file_info" => exec_file_info(&args, project_root),
        "search_text" => exec_search_text(&args, project_root),
        "write_file" => exec_write_file(&args, project_root),
        "apply_patch" => exec_apply_patch(&args, project_root),
        "run_shell" => exec_run_shell(&args, project_root),
        "fetch_url" => exec_fetch_url(&args),
        "read_image" => exec_read_image(&args, project_root),
        _ => Err(anyhow::anyhow!("Unknown tool: {}", name)),
    };

    match result {
        Ok(content) => ToolResult {
            tool_call_id: String::new(), // filled in by caller
            content,
            is_error: false,
        },
        Err(e) => ToolResult {
            tool_call_id: String::new(),
            content: format!("Error: {}", e),
            is_error: true,
        },
    }
}

/// Resolve a relative path safely within project root
fn safe_resolve(project_root: &Path, rel_path: &str) -> Result<PathBuf> {
    let resolved = project_root.join(rel_path);
    let canonical = resolved
        .canonicalize()
        .unwrap_or_else(|_| resolved.clone());
    let root_canonical = project_root
        .canonicalize()
        .unwrap_or_else(|_| project_root.to_path_buf());

    // For new files that don't exist yet, check the parent
    if !canonical.starts_with(&root_canonical) {
        // Check if parent is within root (for new file creation)
        if let Some(parent) = resolved.parent() {
            let parent_canonical = parent
                .canonicalize()
                .unwrap_or_else(|_| parent.to_path_buf());
            if !parent_canonical.starts_with(&root_canonical) {
                anyhow::bail!(
                    "Path '{}' escapes project root",
                    rel_path
                );
            }
        } else {
            anyhow::bail!("Path '{}' escapes project root", rel_path);
        }
    }

    Ok(resolved)
}

fn get_str<'a>(args: &'a HashMap<String, Value>, key: &str) -> &'a str {
    args.get(key).and_then(|v| v.as_str()).unwrap_or("")
}

// ── Individual tool implementations ──

fn exec_pwd(project_root: &Path) -> Result<String> {
    Ok(project_root.display().to_string())
}

fn exec_list_dir(args: &HashMap<String, Value>, project_root: &Path) -> Result<String> {
    let path = get_str(args, "path");
    let path = if path.is_empty() { "." } else { path };
    let full = safe_resolve(project_root, path)?;

    let mut entries: Vec<String> = Vec::new();
    for entry in std::fs::read_dir(&full)
        .with_context(|| format!("Cannot read directory: {}", full.display()))?
    {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_string();
        if entry.file_type()?.is_dir() {
            entries.push(format!("{}/", name));
        } else {
            entries.push(name);
        }
    }
    entries.sort();
    Ok(entries.join("\n"))
}

fn exec_read_file(args: &HashMap<String, Value>, project_root: &Path) -> Result<String> {
    let path = get_str(args, "path");
    let full = safe_resolve(project_root, path)?;
    let content = std::fs::read_to_string(&full)
        .with_context(|| format!("Cannot read file: {}", full.display()))?;

    // Truncate very large files
    if content.len() > 100_000 {
        Ok(format!(
            "{}\n\n... [truncated, {} total bytes]",
            &content[..100_000],
            content.len()
        ))
    } else {
        Ok(content)
    }
}

fn exec_file_info(args: &HashMap<String, Value>, project_root: &Path) -> Result<String> {
    let path = get_str(args, "path");
    let full = safe_resolve(project_root, path)?;
    let meta = std::fs::metadata(&full)
        .with_context(|| format!("Cannot stat file: {}", full.display()))?;

    let file_type = if meta.is_dir() {
        "directory"
    } else if meta.is_file() {
        "file"
    } else {
        "other"
    };

    let modified = meta
        .modified()
        .map(|t| {
            t.duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0)
        })
        .unwrap_or(0);

    Ok(format!(
        "path: {}\ntype: {}\nsize: {} bytes\nmodified: {} (unix timestamp)",
        path,
        file_type,
        meta.len(),
        modified
    ))
}

fn exec_search_text(args: &HashMap<String, Value>, project_root: &Path) -> Result<String> {
    let pattern = get_str(args, "pattern");
    let search_path = get_str(args, "path");
    let search_path = if search_path.is_empty() {
        "."
    } else {
        search_path
    };
    let include = get_str(args, "include");

    let full = safe_resolve(project_root, search_path)?;

    let re = regex::Regex::new(pattern)
        .with_context(|| format!("Invalid regex: {}", pattern))?;

    let mut results = Vec::new();
    search_recursive(&full, project_root, &re, include, &mut results, 0);

    if results.is_empty() {
        Ok("No matches found.".to_string())
    } else {
        // Limit output
        let truncated = results.len() > 100;
        let display: Vec<&str> = results.iter().take(100).map(|s| s.as_str()).collect();
        let mut out = display.join("\n");
        if truncated {
            out.push_str(&format!("\n... and {} more matches", results.len() - 100));
        }
        Ok(out)
    }
}

fn search_recursive(
    dir: &Path,
    project_root: &Path,
    re: &regex::Regex,
    include_glob: &str,
    results: &mut Vec<String>,
    depth: usize,
) {
    if depth > 10 || results.len() > 200 {
        return;
    }

    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };

    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();

        // Skip hidden and common build dirs
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            match name.as_str() {
                "node_modules" | "target" | "dist" | "build" | "__pycache__" | "vendor"
                | ".next" | "out" => continue,
                _ => search_recursive(&path, project_root, re, include_glob, results, depth + 1),
            }
        } else {
            // Check include glob if provided
            if !include_glob.is_empty() {
                let matches_glob = name.ends_with(include_glob.trim_start_matches('*'));
                if !matches_glob {
                    continue;
                }
            }

            // Read and search file
            if let Ok(content) = std::fs::read_to_string(&path) {
                let rel = path
                    .strip_prefix(project_root)
                    .unwrap_or(&path)
                    .display()
                    .to_string();
                for (line_num, line) in content.lines().enumerate() {
                    if re.is_match(line) {
                        results.push(format!(
                            "{}:{}:{}",
                            rel,
                            line_num + 1,
                            line.chars().take(200).collect::<String>()
                        ));
                        if results.len() > 200 {
                            return;
                        }
                    }
                }
            }
        }
    }
}

fn exec_write_file(args: &HashMap<String, Value>, project_root: &Path) -> Result<String> {
    let path = get_str(args, "path");
    let content = get_str(args, "content");
    let full = safe_resolve(project_root, path)?;

    // Create parent dirs
    if let Some(parent) = full.parent() {
        std::fs::create_dir_all(parent)?;
    }

    std::fs::write(&full, content)
        .with_context(|| format!("Failed to write: {}", full.display()))?;

    Ok(format!("Wrote {} ({} bytes)", path, content.len()))
}

fn exec_apply_patch(args: &HashMap<String, Value>, project_root: &Path) -> Result<String> {
    let path = get_str(args, "path");
    let patch = get_str(args, "patch");
    let full = safe_resolve(project_root, path)?;

    // Read current content
    let original = std::fs::read_to_string(&full)
        .with_context(|| format!("Cannot read file to patch: {}", full.display()))?;

    // Simple line-based patch application:
    // Parse unified diff hunks and apply them
    let patched = apply_unified_patch(&original, patch)
        .with_context(|| "Failed to apply patch")?;

    std::fs::write(&full, &patched)
        .with_context(|| format!("Failed to write patched file: {}", full.display()))?;

    Ok(format!("Patched {} successfully", path))
}

/// Simple unified patch applier - handles basic +/- line additions/removals
fn apply_unified_patch(original: &str, patch: &str) -> Result<String> {
    let mut result_lines: Vec<String> = original.lines().map(|l| l.to_string()).collect();
    let patch_lines: Vec<&str> = patch.lines().collect();
    let mut i = 0;
    let mut offset: i64 = 0;

    while i < patch_lines.len() {
        let line = patch_lines[i];
        // Look for @@ -start,count +start,count @@ hunk headers
        if line.starts_with("@@") {
            // Parse the hunk header
            if let Some((old_start, _old_count)) = parse_hunk_header(line) {
                let target_line = ((old_start as i64 - 1) + offset) as usize;
                let mut pos = target_line;
                i += 1;

                while i < patch_lines.len() {
                    let pline = patch_lines[i];
                    if pline.starts_with("@@") || pline.starts_with("diff ") {
                        break;
                    }
                    if let Some(stripped) = pline.strip_prefix('-') {
                        // Remove line
                        if pos < result_lines.len()
                            && result_lines[pos].trim() == stripped.trim()
                        {
                            result_lines.remove(pos);
                            offset -= 1;
                        } else {
                            // Fuzzy: try to find nearby
                            pos = pos.min(result_lines.len());
                        }
                        i += 1;
                    } else if let Some(stripped) = pline.strip_prefix('+') {
                        // Add line
                        if pos <= result_lines.len() {
                            result_lines.insert(pos, stripped.to_string());
                            pos += 1;
                            offset += 1;
                        }
                        i += 1;
                    } else if pline.starts_with(' ') || pline.is_empty() {
                        // Context line
                        pos += 1;
                        i += 1;
                    } else {
                        i += 1;
                    }
                }
            } else {
                i += 1;
            }
        } else {
            i += 1;
        }
    }

    Ok(result_lines.join("\n"))
}

fn parse_hunk_header(line: &str) -> Option<(usize, usize)> {
    // @@ -old_start,old_count +new_start,new_count @@
    let parts: Vec<&str> = line.split_whitespace().collect();
    if parts.len() < 3 {
        return None;
    }
    let old_part = parts[1].trim_start_matches('-');
    let nums: Vec<&str> = old_part.split(',').collect();
    let start: usize = nums.first()?.parse().ok()?;
    let count: usize = nums.get(1).and_then(|s| s.parse().ok()).unwrap_or(1);
    Some((start, count))
}

fn exec_run_shell(args: &HashMap<String, Value>, project_root: &Path) -> Result<String> {
    let command = get_str(args, "command");
    if command.is_empty() {
        anyhow::bail!("Empty command");
    }

    let output = Command::new("sh")
        .arg("-c")
        .arg(command)
        .current_dir(project_root)
        .output()
        .with_context(|| format!("Failed to execute: {}", command))?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    let mut result = String::new();
    if !stdout.is_empty() {
        result.push_str(&stdout);
    }
    if !stderr.is_empty() {
        if !result.is_empty() {
            result.push('\n');
        }
        result.push_str("STDERR:\n");
        result.push_str(&stderr);
    }

    // Truncate if huge
    if result.len() > 50_000 {
        result.truncate(50_000);
        result.push_str("\n... [output truncated]");
    }

    let exit_code = output.status.code().unwrap_or(-1);
    if exit_code != 0 {
        result.push_str(&format!("\n[exit code: {}]", exit_code));
    }

    Ok(result)
}

fn exec_fetch_url(args: &HashMap<String, Value>) -> Result<String> {
    let url = get_str(args, "url");
    if url.is_empty() {
        anyhow::bail!("Empty URL");
    }

    // Validate URL has a scheme
    if !url.starts_with("http://") && !url.starts_with("https://") {
        anyhow::bail!("URL must start with http:// or https://");
    }

    // Use blocking reqwest since tool execution is sync
    // (tool loop is async but individual tool exec is sync)
    let output = Command::new("curl")
        .args([
            "-sL",              // silent, follow redirects
            "--max-time", "15", // 15s timeout
            "--max-filesize", "500000", // 500KB max
            "-H", "User-Agent: Anvil/0.1",
            url,
        ])
        .output()
        .with_context(|| format!("Failed to fetch URL: {}", url))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("curl failed: {}", stderr);
    }

    let body = String::from_utf8_lossy(&output.stdout).to_string();

    // Strip HTML tags for cleaner text (simple regex strip)
    let cleaned = strip_html_tags(&body);

    // Truncate
    if cleaned.len() > 50_000 {
        Ok(format!(
            "{}\n\n... [truncated, {} total chars]",
            &cleaned[..50_000],
            cleaned.len()
        ))
    } else {
        Ok(cleaned)
    }
}

/// Simple HTML tag stripper — remove tags, decode basic entities, collapse whitespace
fn strip_html_tags(html: &str) -> String {
    // Remove script and style blocks
    let re_script = regex::Regex::new(r"(?is)<(script|style)[^>]*>.*?</\1>").unwrap();
    let no_scripts = re_script.replace_all(html, "");

    // Remove HTML tags
    let re_tags = regex::Regex::new(r"<[^>]+>").unwrap();
    let no_tags = re_tags.replace_all(&no_scripts, "");

    // Decode common entities
    let text = no_tags
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ");

    // Collapse multiple whitespace/newlines
    let re_ws = regex::Regex::new(r"\n{3,}").unwrap();
    let collapsed = re_ws.replace_all(&text, "\n\n");

    collapsed.trim().to_string()
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// Image support
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

/// Image extensions we support
const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg"];

/// Check if a file path looks like an image
pub fn is_image_file(path: &str) -> bool {
    let lower = path.to_lowercase();
    IMAGE_EXTENSIONS.iter().any(|ext| lower.ends_with(ext))
}

/// Get MIME type for image extension
fn image_mime_type(path: &str) -> &'static str {
    let lower = path.to_lowercase();
    if lower.ends_with(".png") { "image/png" }
    else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") { "image/jpeg" }
    else if lower.ends_with(".gif") { "image/gif" }
    else if lower.ends_with(".webp") { "image/webp" }
    else if lower.ends_with(".bmp") { "image/bmp" }
    else if lower.ends_with(".svg") { "image/svg+xml" }
    else { "image/png" }
}

/// Read image file and return as base64 data URL
pub fn read_image_as_data_url(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path)
        .with_context(|| format!("Cannot read image: {}", path.display()))?;

    // 10MB limit
    if bytes.len() > 10_000_000 {
        anyhow::bail!("Image too large: {} bytes (max 10MB)", bytes.len());
    }

    let mime = image_mime_type(&path.to_string_lossy());

    // Base64 encode
    let encoded = base64_encode(&bytes);

    Ok(format!("data:{};base64,{}", mime, encoded))
}

/// Simple base64 encoder (no external dep needed)
fn base64_encode(data: &[u8]) -> String {
    const CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut result = String::with_capacity((data.len() + 2) / 3 * 4);
    let chunks = data.chunks(3);

    for chunk in chunks {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;

        result.push(CHARS[((triple >> 18) & 0x3F) as usize] as char);
        result.push(CHARS[((triple >> 12) & 0x3F) as usize] as char);

        if chunk.len() > 1 {
            result.push(CHARS[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            result.push('=');
        }

        if chunk.len() > 2 {
            result.push(CHARS[(triple & 0x3F) as usize] as char);
        } else {
            result.push('=');
        }
    }

    result
}

/// Tool: read_image — reads image, returns confirmation (actual image gets injected into context)
fn exec_read_image(args: &HashMap<String, Value>, project_root: &Path) -> Result<String> {
    let path = get_str(args, "path");
    let full = safe_resolve(project_root, path)?;

    if !full.exists() {
        anyhow::bail!("Image file not found: {}", path);
    }

    if !is_image_file(path) {
        anyhow::bail!("Not a recognized image format: {}", path);
    }

    let meta = std::fs::metadata(&full)?;
    let size = meta.len();

    if size > 10_000_000 {
        anyhow::bail!("Image too large: {} bytes (max 10MB)", size);
    }

    // Verify we can read it
    let _ = read_image_as_data_url(&full)?;

    Ok(format!(
        "Image loaded: {} ({} bytes, {}). The image has been attached to the conversation for vision analysis.",
        path, size, image_mime_type(path)
    ))
}
