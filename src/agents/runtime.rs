//! Runtime adapters that translate Ralph loop requests into agent CLI invocations.

use anyhow::{Context, Result, anyhow, bail};
use regex::Regex;
use serde_json::json;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::Mutex;
use tokio::time::{Duration, sleep};

use crate::agents::config::{AgentConfig, find_agent_config, supported_agent_ids};
use crate::loop_engine::engine::{AgentRunResult, LoopIterationRequest};
use crate::state::paths::RalphPaths;

type ToolCounts = Arc<Mutex<BTreeMap<String, u32>>>;

/// Concrete process launch parameters for one agent invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentInvocation {
    /// Agent metadata selected for the run.
    pub config: AgentConfig,
    /// Executable path or command name to spawn.
    pub command: String,
    /// CLI arguments passed to the agent executable.
    pub args: Vec<String>,
    /// Environment variable overrides needed for the invocation.
    pub env: BTreeMap<String, String>,
}

/// Runtime behavior knobs for one agent execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunAgentOptions {
    /// Whether agent output should be streamed as it arrives.
    pub stream_output: bool,
    /// Whether tool lines should be compacted into summaries.
    pub compact_tools: bool,
    /// How often to emit the idle heartbeat while streaming.
    pub heartbeat_interval: Duration,
    /// Minimum spacing between compact tool summaries.
    pub tool_summary_interval: Duration,
}

impl Default for RunAgentOptions {
    fn default() -> Self {
        Self {
            stream_output: false,
            compact_tools: true,
            heartbeat_interval: Duration::from_secs(10),
            tool_summary_interval: Duration::from_secs(3),
        }
    }
}

/// Builds the concrete command line for a supported agent.
pub fn build_invocation(
    project_root: impl AsRef<Path>,
    request: &LoopIterationRequest,
) -> Result<AgentInvocation> {
    let Some(config) = find_agent_config(&request.agent) else {
        bail!(
            "unsupported agent '{}'; expected one of: {}",
            request.agent,
            supported_agent_ids().join(", ")
        );
    };

    let command = std::env::var(config.binary_env).unwrap_or_else(|_| config.command.to_string());
    let args = build_args(config.id, &request.prompt, &request.model);
    let env = build_env(project_root.as_ref(), config)?;

    Ok(AgentInvocation {
        config: config.clone(),
        command,
        args,
        env,
    })
}

/// Executes one supported agent process and captures buffered output.
pub async fn run_agent(
    project_root: impl AsRef<Path>,
    request: &LoopIterationRequest,
) -> Result<AgentRunResult> {
    run_agent_with_options(project_root, request, RunAgentOptions::default()).await
}

/// Executes one supported agent process with streaming and heartbeat controls.
pub async fn run_agent_with_options(
    project_root: impl AsRef<Path>,
    request: &LoopIterationRequest,
    options: RunAgentOptions,
) -> Result<AgentRunResult> {
    let invocation = build_invocation(project_root, request)?;

    if options.stream_output {
        return run_streaming_agent(invocation, options).await;
    }

    run_buffered_agent(invocation).await
}

/// Detects a question tool invocation from captured agent output.
pub fn detect_question_output(agent_id: &str, output: &str) -> Option<String> {
    let config = find_agent_config(agent_id)?;
    let question_regex = Regex::new(
        r"(?:question|asking|please confirm|do you want|should i|can i)\s*[:\-]?\s*(.+)",
    )
    .expect("valid question regex");
    let follow_up_regex = Regex::new(r"^(?:do you want|should i|can i)\s+(.+)")
        .expect("valid follow-up question regex");

    for line in output.lines() {
        let Some(tool) = parse_tool_output(config, line) else {
            continue;
        };
        if !tool.eq_ignore_ascii_case("question") {
            continue;
        }

        if let Some(question) = question_regex
            .captures(line)
            .and_then(|captures| captures.get(1).map(|text| text.as_str().trim().to_string()))
            && !question.is_empty()
        {
            let question = follow_up_regex
                .captures(&question)
                .and_then(|captures| captures.get(1).map(|text| text.as_str().trim()))
                .unwrap_or(question.as_str());
            return Some(question.chars().take(200).collect());
        }

        return Some("question detected".to_string());
    }

    None
}

async fn run_buffered_agent(invocation: AgentInvocation) -> Result<AgentRunResult> {
    let child = spawn_child(&invocation)?;
    let output = child.wait_with_output().await?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let combined = format!("{stdout}\n{stderr}");

    if !stderr.is_empty() {
        eprint!("{stderr}");
    }
    if !stdout.is_empty() {
        print!("{stdout}");
    }

    Ok(AgentRunResult {
        stdout,
        stderr,
        exit_code: output.status.code().unwrap_or(-1),
        tools_used: collect_tool_counts(&combined, &invocation.config),
    })
}

async fn run_streaming_agent(
    invocation: AgentInvocation,
    options: RunAgentOptions,
) -> Result<AgentRunResult> {
    let mut child = spawn_child(&invocation)?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| anyhow!("failed to capture agent stdout"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| anyhow!("failed to capture agent stderr"))?;

    let started_at = Instant::now();
    let last_printed_ms = Arc::new(AtomicU64::new(0));
    let last_activity_ms = Arc::new(AtomicU64::new(0));
    let last_tool_summary_ms = Arc::new(AtomicU64::new(0));
    let tool_counts = Arc::new(Mutex::new(BTreeMap::<String, u32>::new()));

    let heartbeat = tokio::spawn(run_heartbeat(
        started_at,
        options.heartbeat_interval,
        Arc::clone(&last_printed_ms),
        Arc::clone(&last_activity_ms),
    ));

    let tool_summary = options.compact_tools.then(|| {
        tokio::spawn(run_tool_summaries(
            started_at,
            options.tool_summary_interval,
            Arc::clone(&tool_counts),
            Arc::clone(&last_printed_ms),
            Arc::clone(&last_tool_summary_ms),
        ))
    });

    let stdout_task = tokio::spawn(read_stream_lines(
        stdout,
        StreamLineContext {
            is_error: false,
            config: invocation.config.clone(),
            compact_tools: options.compact_tools,
            started_at,
            tool_counts: Arc::clone(&tool_counts),
            last_printed_ms: Arc::clone(&last_printed_ms),
            last_activity_ms: Arc::clone(&last_activity_ms),
        },
    ));
    let stderr_task = tokio::spawn(read_stream_lines(
        stderr,
        StreamLineContext {
            is_error: true,
            config: invocation.config.clone(),
            compact_tools: options.compact_tools,
            started_at,
            tool_counts: Arc::clone(&tool_counts),
            last_printed_ms: Arc::clone(&last_printed_ms),
            last_activity_ms: Arc::clone(&last_activity_ms),
        },
    ));

    let stdout_result = stdout_task.await??;
    let stderr_result = stderr_task.await??;
    let exit_code = child.wait().await?.code().unwrap_or(-1);

    heartbeat.abort();
    if let Some(tool_summary) = tool_summary {
        tool_summary.abort();
    }

    if options.compact_tools {
        print_tool_summary(
            &tool_counts,
            started_at,
            &last_printed_ms,
            &last_tool_summary_ms,
            true,
        )
        .await;
    }

    let tools_used = tool_counts.lock().await.clone();

    Ok(AgentRunResult {
        stdout: stdout_result,
        stderr: stderr_result,
        exit_code,
        tools_used,
    })
}

fn spawn_child(invocation: &AgentInvocation) -> Result<Child> {
    let mut command = Command::new(&invocation.command);
    command
        .args(&invocation.args)
        .envs(invocation.env.iter())
        // Aborted loop tasks should not leave the current agent process running.
        .kill_on_drop(true)
        .stdin(Stdio::inherit())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    command.spawn().map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            anyhow!(
                "{} CLI ('{}') not found; set {} to override the executable path",
                invocation.config.display_name,
                invocation.command,
                invocation.config.binary_env
            )
        } else {
            error.into()
        }
    })
}

#[derive(Clone)]
struct StreamLineContext {
    is_error: bool,
    config: AgentConfig,
    compact_tools: bool,
    started_at: Instant,
    tool_counts: ToolCounts,
    last_printed_ms: Arc<AtomicU64>,
    last_activity_ms: Arc<AtomicU64>,
}

async fn read_stream_lines<T>(stream: T, context: StreamLineContext) -> Result<String>
where
    T: tokio::io::AsyncRead + Unpin,
{
    let mut reader = BufReader::new(stream);
    let mut buffer = String::new();
    let mut output = String::new();

    loop {
        buffer.clear();
        let read = reader.read_line(&mut buffer).await?;
        if read == 0 {
            break;
        }

        output.push_str(&buffer);
        context.last_activity_ms.store(
            context.started_at.elapsed().as_millis() as u64,
            Ordering::Relaxed,
        );

        let line = buffer.trim_end_matches(['\r', '\n']);
        handle_stream_line(line, &context).await;
    }

    Ok(output)
}

async fn handle_stream_line(raw_line: &str, context: &StreamLineContext) {
    let tool = parse_tool_output(&context.config, raw_line);
    let has_tool = tool.is_some();
    if let Some(tool_name) = tool {
        let mut counts = context.tool_counts.lock().await;
        *counts.entry(tool_name).or_insert(0) += 1;
    }

    let display_lines = if context.config.id == "claude-code" {
        extract_claude_stream_display_lines(raw_line)
    } else {
        vec![raw_line.to_string()]
    };

    if context.compact_tools && has_tool && display_lines.is_empty() {
        return;
    }

    for display_line in display_lines {
        if context.is_error {
            eprintln!("{display_line}");
        } else {
            println!("{display_line}");
        }
        context.last_printed_ms.store(
            context.started_at.elapsed().as_millis() as u64,
            Ordering::Relaxed,
        );
    }
}

async fn run_heartbeat(
    started_at: Instant,
    interval: Duration,
    last_printed_ms: Arc<AtomicU64>,
    last_activity_ms: Arc<AtomicU64>,
) {
    loop {
        sleep(interval).await;
        let now_ms = started_at.elapsed().as_millis() as u64;
        let last_printed = last_printed_ms.load(Ordering::Relaxed);
        if now_ms.saturating_sub(last_printed) < interval.as_millis() as u64 {
            continue;
        }

        let last_activity = last_activity_ms.load(Ordering::Relaxed);
        println!(
            "⏳ working... elapsed {} · last activity {} ago",
            format_duration(now_ms),
            format_duration(now_ms.saturating_sub(last_activity))
        );
        last_printed_ms.store(now_ms, Ordering::Relaxed);
    }
}

async fn run_tool_summaries(
    started_at: Instant,
    interval: Duration,
    tool_counts: Arc<Mutex<BTreeMap<String, u32>>>,
    last_printed_ms: Arc<AtomicU64>,
    last_tool_summary_ms: Arc<AtomicU64>,
) {
    loop {
        sleep(interval).await;
        print_tool_summary(
            &tool_counts,
            started_at,
            &last_printed_ms,
            &last_tool_summary_ms,
            false,
        )
        .await;
    }
}

async fn print_tool_summary(
    tool_counts: &Arc<Mutex<BTreeMap<String, u32>>>,
    started_at: Instant,
    last_printed_ms: &Arc<AtomicU64>,
    last_tool_summary_ms: &Arc<AtomicU64>,
    force: bool,
) {
    let now_ms = started_at.elapsed().as_millis() as u64;
    let last_summary = last_tool_summary_ms.load(Ordering::Relaxed);
    if !force && now_ms == last_summary {
        return;
    }

    let summary = {
        let counts = tool_counts.lock().await;
        format_tool_summary(&counts)
    };

    if summary.is_empty() {
        return;
    }

    println!("| Tools    {summary}");
    last_printed_ms.store(now_ms, Ordering::Relaxed);
    last_tool_summary_ms.store(now_ms, Ordering::Relaxed);
}

fn build_args(agent_id: &str, prompt: &str, model: &str) -> Vec<String> {
    match agent_id {
        "opencode" => {
            let mut args = vec!["run".to_string()];
            if !model.is_empty() {
                args.push("-m".to_string());
                args.push(model.to_string());
            }
            args.push(prompt.to_string());
            args
        }
        "claude-code" => {
            let mut args = vec!["-p".to_string(), prompt.to_string()];
            args.extend([
                "--output-format".to_string(),
                "stream-json".to_string(),
                "--include-partial-messages".to_string(),
                "--verbose".to_string(),
            ]);
            if !model.is_empty() {
                args.push("--model".to_string());
                args.push(model.to_string());
            }
            args
        }
        "codex" => {
            let mut args = vec!["exec".to_string()];
            if !model.is_empty() {
                args.push("--model".to_string());
                args.push(model.to_string());
            }
            args.push(prompt.to_string());
            args
        }
        "copilot" => {
            let mut args = vec!["-p".to_string(), prompt.to_string()];
            if !model.is_empty() {
                args.push("--model".to_string());
                args.push(model.to_string());
            }
            args
        }
        _ => vec![prompt.to_string()],
    }
}

fn build_env(project_root: &Path, config: &AgentConfig) -> Result<BTreeMap<String, String>> {
    let mut env = BTreeMap::new();
    if config.id == "opencode" {
        let config_path = ensure_opencode_config(project_root)?;
        env.insert(
            "OPENCODE_CONFIG".to_string(),
            config_path.display().to_string(),
        );
    }
    Ok(env)
}

fn ensure_opencode_config(project_root: &Path) -> Result<PathBuf> {
    let paths = RalphPaths::from_project_root(project_root.to_path_buf());
    paths.ensure_root_dir()?;

    let config = json!({
        "$schema": "https://opencode.ai/config.json",
        "permission": {
            "read": "allow",
            "edit": "allow",
            "glob": "allow",
            "grep": "allow",
            "list": "allow",
            "bash": "allow",
            "task": "allow",
            "webfetch": "allow",
            "websearch": "allow",
            "codesearch": "allow",
            "todowrite": "allow",
            "todoread": "allow",
            "question": "allow",
            "lsp": "allow"
        }
    });
    let contents = serde_json::to_string_pretty(&config).context("serialize OpenCode config")?;
    fs::write(&paths.opencode_config, format!("{contents}\n"))
        .with_context(|| format!("write {}", paths.opencode_config.display()))?;
    Ok(paths.opencode_config)
}

fn collect_tool_counts(output: &str, config: &AgentConfig) -> BTreeMap<String, u32> {
    let mut counts = BTreeMap::new();
    for line in output.lines() {
        if let Some(tool) = parse_tool_output(config, line) {
            *counts.entry(tool).or_insert(0) += 1;
        }
    }
    counts
}

fn parse_tool_output(config: &AgentConfig, line: &str) -> Option<String> {
    let clean_line = strip_ansi(line);
    match config.id {
        "opencode" => Regex::new(r"^\|\s{2}([A-Za-z0-9_-]+)")
            .expect("valid regex")
            .captures(&clean_line)
            .and_then(|captures| captures.get(1).map(|name| name.as_str().to_string())),
        "claude-code" => parse_claude_tool_output(&clean_line),
        "codex" | "copilot" => Regex::new(r"(?:Tool:|Using|Calling|Running)\s+([A-Za-z0-9_-]+)")
            .expect("valid regex")
            .captures(&clean_line)
            .and_then(|captures| captures.get(1).map(|name| name.as_str().to_string())),
        _ => None,
    }
}

fn parse_claude_tool_output(clean_line: &str) -> Option<String> {
    if let Some(name) = Regex::new(r"(?:Using|Called|Tool:)\s+([A-Za-z0-9_.-]+)")
        .expect("valid regex")
        .captures(clean_line)
        .and_then(|captures| captures.get(1).map(|name| name.as_str().to_string()))
    {
        return Some(name);
    }

    if let Ok(value) = serde_json::from_str::<serde_json::Value>(clean_line) {
        let payload_type = value.get("type").and_then(|value| value.as_str());
        if payload_type == Some("tool_use") {
            return value
                .get("name")
                .and_then(|value| value.as_str())
                .map(ToString::to_string);
        }

        if let Some(name) = value
            .get("message")
            .and_then(|value| value.get("content"))
            .and_then(find_claude_tool_name)
        {
            return Some(name);
        }
    }

    None
}

fn find_claude_tool_name(value: &serde_json::Value) -> Option<String> {
    let blocks = value.as_array()?;
    for block in blocks {
        if block.get("type").and_then(|value| value.as_str()) == Some("tool_use")
            && let Some(name) = block.get("name").and_then(|value| value.as_str())
        {
            return Some(name.to_string());
        }
    }
    None
}

fn extract_claude_stream_display_lines(raw_line: &str) -> Vec<String> {
    let clean_line = strip_ansi(raw_line);
    let trimmed = clean_line.trim();
    if !trimmed.starts_with('{') {
        return vec![raw_line.to_string()];
    }

    let Ok(payload) = serde_json::from_str::<serde_json::Value>(trimmed) else {
        return vec![raw_line.to_string()];
    };

    let Some(payload_record) = payload.as_object() else {
        return Vec::new();
    };

    let mut lines = Vec::new();

    match payload_record.get("type").and_then(|value| value.as_str()) {
        Some("assistant") => {
            if let Some(message) = payload_record
                .get("message")
                .and_then(|value| value.as_object())
            {
                add_content_text(message.get("content"), &mut lines);
            }
            if let Some(delta) = payload_record
                .get("delta")
                .and_then(|value| value.as_object())
            {
                for key in ["text", "thinking", "content"] {
                    add_text(delta.get(key), &mut lines);
                }
            }
        }
        Some("result") => add_text(payload_record.get("result"), &mut lines),
        Some("error") => {
            if let Some(error) = payload_record
                .get("error")
                .and_then(|value| value.as_object())
            {
                add_text(error.get("message"), &mut lines);
            } else {
                add_text(payload_record.get("error"), &mut lines);
            }
        }
        _ => {}
    }

    lines
}

fn add_text(value: Option<&serde_json::Value>, lines: &mut Vec<String>) {
    let Some(value) = value.and_then(|value| value.as_str()) else {
        return;
    };
    for line in value.split('\n') {
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            lines.push(trimmed.to_string());
        }
    }
}

fn add_content_text(content: Option<&serde_json::Value>, lines: &mut Vec<String>) {
    let Some(content) = content else {
        return;
    };

    if content.is_string() {
        add_text(Some(content), lines);
        return;
    }

    let Some(blocks) = content.as_array() else {
        return;
    };
    for block in blocks {
        let Some(block) = block.as_object() else {
            continue;
        };
        if block.get("type").and_then(|value| value.as_str()) == Some("tool_use") {
            continue;
        }
        for key in ["text", "thinking", "content"] {
            add_text(block.get(key), lines);
        }
    }
}

fn format_duration(ms: u64) -> String {
    let total_seconds = ms / 1_000;
    let hours = total_seconds / 3_600;
    let minutes = (total_seconds % 3_600) / 60;
    let seconds = total_seconds % 60;
    if hours > 0 {
        return format!("{hours}:{minutes:02}:{seconds:02}");
    }
    format!("{minutes}:{seconds:02}")
}

fn format_tool_summary(tool_counts: &BTreeMap<String, u32>) -> String {
    if tool_counts.is_empty() {
        return String::new();
    }

    let mut entries = tool_counts.iter().collect::<Vec<_>>();
    entries.sort_by(|left, right| right.1.cmp(left.1).then_with(|| left.0.cmp(right.0)));
    entries
        .into_iter()
        .take(6)
        .map(|(name, count)| format!("{name} {count}"))
        .collect::<Vec<_>>()
        .join(" • ")
}

fn strip_ansi(text: &str) -> String {
    Regex::new(r"\x1B\[[0-9;?]*[ -/]*[@-~]")
        .expect("valid ansi regex")
        .replace_all(text, "")
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::{
        RunAgentOptions, build_invocation, collect_tool_counts, detect_question_output,
        extract_claude_stream_display_lines, run_agent, run_agent_with_options,
    };
    use crate::agents::config::find_agent_config;
    use crate::loop_engine::engine::LoopIterationRequest;
    use std::collections::BTreeMap;
    use std::sync::{LazyLock, Mutex};
    use tempfile::tempdir;
    use tokio::time::Duration;

    static ENV_LOCK: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

    fn request(agent: &str, model: &str) -> LoopIterationRequest {
        LoopIterationRequest {
            prompt: "Port the adapter".to_string(),
            iteration: 1,
            agent: agent.to_string(),
            model: model.to_string(),
        }
    }

    #[test]
    fn builds_reference_style_args_for_supported_agents() {
        let temp = tempdir().expect("temp dir");

        let opencode = build_invocation(temp.path(), &request("opencode", "gpt-5")).unwrap();
        assert_eq!(
            opencode.args,
            vec!["run", "-m", "gpt-5", "Port the adapter"]
        );

        let claude = build_invocation(temp.path(), &request("claude-code", "sonnet")).unwrap();
        assert_eq!(
            claude.args,
            vec![
                "-p",
                "Port the adapter",
                "--output-format",
                "stream-json",
                "--include-partial-messages",
                "--verbose",
                "--model",
                "sonnet"
            ]
        );

        let codex = build_invocation(temp.path(), &request("codex", "gpt-5-codex")).unwrap();
        assert_eq!(
            codex.args,
            vec!["exec", "--model", "gpt-5-codex", "Port the adapter"]
        );

        let copilot = build_invocation(temp.path(), &request("copilot", "gpt-4o")).unwrap();
        assert_eq!(
            copilot.args,
            vec!["-p", "Port the adapter", "--model", "gpt-4o"]
        );
    }

    #[test]
    fn writes_opencode_config_and_sets_override_env() {
        let temp = tempdir().expect("temp dir");
        let invocation = build_invocation(temp.path(), &request("opencode", "")).unwrap();
        let config_path = invocation
            .env
            .get("OPENCODE_CONFIG")
            .expect("config path should be set");

        assert!(
            temp.path()
                .join(".ralph/ralph-opencode.config.json")
                .exists()
        );
        assert!(config_path.ends_with(".ralph/ralph-opencode.config.json"));
        let contents = std::fs::read_to_string(config_path).expect("config readable");
        assert!(contents.contains("\"question\": \"allow\""));
    }

    #[test]
    fn rejects_unknown_agents() {
        let temp = tempdir().expect("temp dir");
        let error = build_invocation(temp.path(), &request("unknown", ""))
            .expect_err("unknown agent should fail");
        assert!(error.to_string().contains("unsupported agent 'unknown'"));
    }

    #[test]
    fn collects_tool_counts_from_reference_patterns() {
        let opencode = find_agent_config("opencode").unwrap();
        let claude = find_agent_config("claude-code").unwrap();
        let codex = find_agent_config("codex").unwrap();

        assert_eq!(
            collect_tool_counts("|  bash\n|  bash\n", opencode),
            BTreeMap::from([("bash".to_string(), 2)])
        );
        assert_eq!(
            collect_tool_counts("Using edit\n", claude),
            BTreeMap::from([("edit".to_string(), 1)])
        );
        assert_eq!(
            collect_tool_counts("{\"type\":\"tool_use\",\"name\":\"glob\"}\n", claude),
            BTreeMap::from([("glob".to_string(), 1)])
        );
        assert_eq!(
            collect_tool_counts("Running bash\n", codex),
            BTreeMap::from([("bash".to_string(), 1)])
        );
    }

    #[test]
    fn extracts_question_prompt_from_tool_output() {
        let output = "Using question: should i update the docs too?\n";
        assert_eq!(
            detect_question_output("claude-code", output),
            Some("update the docs too?".to_string())
        );
    }

    #[test]
    fn extracts_claude_stream_json_display_lines() {
        let lines = extract_claude_stream_display_lines(
            "{\"type\":\"assistant\",\"delta\":{\"text\":\"Working now\"}}",
        );
        assert_eq!(lines, vec!["Working now"]);

        let tool_use = extract_claude_stream_display_lines(
            "{\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"tool_use\",\"name\":\"bash\"}]}}",
        );
        assert!(tool_use.is_empty());
    }

    #[cfg(unix)]
    #[tokio::test]
    #[allow(clippy::await_holding_lock)]
    async fn runs_agent_with_env_override_and_captures_output() {
        use std::os::unix::fs::PermissionsExt;

        let _guard = ENV_LOCK.lock().expect("env lock");
        let temp = tempdir().expect("temp dir");
        let script_path = temp.path().join("fake-claude.sh");
        std::fs::write(
            &script_path,
            "#!/bin/sh\nprintf 'Using bash\\n<promise>COMPLETE</promise>\\n'\nprintf 'warning\\n' >&2\n",
        )
        .expect("write script");
        let mut permissions = std::fs::metadata(&script_path)
            .expect("metadata")
            .permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(&script_path, permissions).expect("chmod script");

        unsafe {
            std::env::set_var("RALPH_CLAUDE_BINARY", &script_path);
        }

        let result = run_agent(temp.path(), &request("claude-code", ""))
            .await
            .expect("agent should run");

        unsafe {
            std::env::remove_var("RALPH_CLAUDE_BINARY");
        }

        assert!(result.stdout.contains("<promise>COMPLETE</promise>"));
        assert!(result.stderr.contains("warning"));
        assert_eq!(result.exit_code, 0);
        assert_eq!(result.tools_used.get("bash"), Some(&1));
    }

    #[cfg(unix)]
    #[tokio::test]
    #[allow(clippy::await_holding_lock)]
    async fn streams_output_and_collects_tool_counts() {
        use std::os::unix::fs::PermissionsExt;

        let _guard = ENV_LOCK.lock().expect("env lock");
        let temp = tempdir().expect("temp dir");
        let script_path = temp.path().join("fake-codex.sh");
        std::fs::write(
            &script_path,
            "#!/bin/sh\nprintf 'Running bash\\n'\nsleep 1\nprintf '<promise>COMPLETE</promise>\\n'\n",
        )
        .expect("write script");
        let mut permissions = std::fs::metadata(&script_path)
            .expect("metadata")
            .permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(&script_path, permissions).expect("chmod script");

        unsafe {
            std::env::set_var("RALPH_CODEX_BINARY", &script_path);
        }

        let result = run_agent_with_options(
            temp.path(),
            &request("codex", ""),
            RunAgentOptions {
                stream_output: true,
                heartbeat_interval: Duration::from_millis(100),
                tool_summary_interval: Duration::from_millis(50),
                ..RunAgentOptions::default()
            },
        )
        .await
        .expect("agent should run");

        unsafe {
            std::env::remove_var("RALPH_CODEX_BINARY");
        }

        assert!(result.stdout.contains("<promise>COMPLETE</promise>"));
        assert_eq!(result.tools_used.get("bash"), Some(&1));
    }
}
