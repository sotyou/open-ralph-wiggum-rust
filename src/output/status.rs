//! Status rendering for saved Ralph loop state.

use chrono::{DateTime, Utc};
use std::cmp::Reverse;
use std::fs;
use std::path::Path;

use anyhow::Result;

use crate::state::model::{IterationHistory, RalphHistory, RalphState, StruggleIndicators};
use crate::state::store::RalphStore;
use crate::tasks::markdown::{TaskStatus, parse_tasks};

const STATUS_HEADER: &str = "Ralph Wiggum Status";

/// Renders `ralph-rs --status` output from saved `.ralph` state and history files.
pub fn render_status(project_root: impl AsRef<Path>, show_tasks_flag: bool) -> Result<String> {
    let store = RalphStore::new(project_root);
    let state = store.load_state()?;
    let history = store.load_history()?;
    let context = store
        .load_context()?
        .map(|contents| contents.trim().to_string())
        .filter(|contents| !contents.is_empty());
    let show_tasks = show_tasks_flag || state.as_ref().is_some_and(|saved| saved.tasks_mode);

    let mut lines = vec![STATUS_HEADER.to_string(), String::new()];

    match state.as_ref().filter(|saved| saved.active) {
        Some(active_state) => push_active_state(&mut lines, active_state),
        None => lines.push("⏹️  No active loop".to_string()),
    }

    if let Some(context) = context {
        lines.push(String::new());
        lines.push("📝 PENDING CONTEXT (will be injected next iteration):".to_string());
        for line in context.lines() {
            lines.push(format!("   {line}"));
        }
    }

    if show_tasks {
        push_tasks_section(&mut lines, &store)?;
    }

    if !history.iterations.is_empty() {
        push_history_section(&mut lines, &history);
    }

    Ok(lines.join("\n"))
}

fn push_active_state(lines: &mut Vec<String>, state: &RalphState) {
    lines.push("🔄 ACTIVE LOOP".to_string());
    lines.push(format!(
        "   Iteration:    {}",
        iteration_label(state.iteration, state.max_iterations)
    ));
    if let Some(started_at) = state.started_at.as_deref() {
        lines.push(format!("   Started:      {started_at}"));
        if let Some(elapsed) = elapsed_duration_label(started_at) {
            lines.push(format!("   Elapsed:      {elapsed}"));
        }
    }
    lines.push(format!("   Promise:      {}", state.completion_promise));

    let rotation_active = state
        .rotation
        .as_ref()
        .is_some_and(|entries| !entries.is_empty());
    if !rotation_active {
        lines.push(format!(
            "   Agent:        {}",
            agent_label(state.agent.as_str())
        ));
        if !state.model.is_empty() {
            lines.push(format!("   Model:        {}", state.model));
        }
    }

    if state.tasks_mode {
        lines.push("   Tasks Mode:   ENABLED".to_string());
        lines.push(format!("   Task Promise: {}", state.task_promise));
    }

    lines.push(format!(
        "   Prompt:       {}",
        truncate_for_status(state.prompt.as_str(), 60)
    ));

    if let Some(rotation) = state
        .rotation
        .as_ref()
        .filter(|entries| !entries.is_empty())
    {
        let active_index = rotation_index(state);
        lines.push(String::new());
        lines.push(format!(
            "   Rotation (position {}/{}):",
            active_index + 1,
            rotation.len()
        ));
        for (index, entry) in rotation.iter().enumerate() {
            let active = if index == active_index {
                "  **ACTIVE**"
            } else {
                ""
            };
            lines.push(format!("   {}. {entry}{active}", index + 1));
        }
    }
}

fn push_tasks_section(lines: &mut Vec<String>, store: &RalphStore) -> Result<()> {
    lines.push(String::new());

    let tasks_path = &store.paths().tasks;
    if !tasks_path.exists() {
        lines.push("📋 CURRENT TASKS: (no tasks file found)".to_string());
        return Ok(());
    }

    let Ok(contents) = fs::read_to_string(tasks_path) else {
        lines.push("📋 CURRENT TASKS: (error reading tasks)".to_string());
        return Ok(());
    };

    let tasks = parse_tasks(&contents);
    if tasks.is_empty() {
        lines.push("📋 CURRENT TASKS: (no tasks found)".to_string());
        return Ok(());
    }

    lines.push("📋 CURRENT TASKS:".to_string());
    for (index, task) in tasks.iter().enumerate() {
        lines.push(format!(
            "   {}. {} {}",
            index + 1,
            task.status.icon(),
            task.text
        ));
        for subtask in &task.subtasks {
            lines.push(format!("      {} {}", subtask.status.icon(), subtask.text));
        }
    }

    let complete = tasks
        .iter()
        .filter(|task| task.status == TaskStatus::Complete)
        .count();
    let in_progress = tasks
        .iter()
        .filter(|task| task.status == TaskStatus::InProgress)
        .count();
    lines.push(String::new());
    lines.push(format!(
        "   Progress: {complete}/{} complete, {in_progress} in progress",
        tasks.len()
    ));

    Ok(())
}

fn push_history_section(lines: &mut Vec<String>, history: &RalphHistory) {
    lines.push(String::new());
    lines.push(format!(
        "📊 HISTORY ({} iterations)",
        history.iterations.len()
    ));
    lines.push(format!(
        "   Total time:   {}",
        format_duration_long(history.total_duration_ms)
    ));
    lines.push(String::new());
    lines.push("   Recent iterations:".to_string());

    for iteration in history
        .iterations
        .iter()
        .rev()
        .take(5)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
    {
        lines.push(format_recent_iteration(iteration));
    }

    if struggle_detected(&history.struggle_indicators) {
        lines.push(String::new());
        lines.push("⚠️  STRUGGLE INDICATORS:".to_string());
        let struggle = &history.struggle_indicators;
        if struggle.no_progress_iterations >= 3 {
            lines.push(format!(
                "   - No file changes in {} iterations",
                struggle.no_progress_iterations
            ));
        }
        if struggle.short_iterations >= 3 {
            lines.push(format!(
                "   - {} very short iterations (< 30s)",
                struggle.short_iterations
            ));
        }
        for (error, count) in repeated_errors(struggle) {
            lines.push(format!("   - Repeated error ({count}x): {error}"));
        }
    }
}

fn format_recent_iteration(iteration: &IterationHistory) -> String {
    let mut tools = iteration.tools_used.iter().collect::<Vec<_>>();
    tools.sort_by_key(|(name, count)| (Reverse(**count), (*name).clone()));
    let tools = tools
        .into_iter()
        .take(3)
        .map(|(name, count)| format!("{name}({count})"))
        .collect::<Vec<_>>()
        .join(" ");
    let agent = default_label(iteration.agent.as_str(), "unknown");
    let model = default_label(iteration.model.as_str(), "unknown");

    format!(
        "   #{}  {}  {} / {}  {}",
        iteration.iteration,
        format_duration_long(iteration.duration_ms),
        agent,
        model,
        if tools.is_empty() {
            "no tools"
        } else {
            tools.as_str()
        }
    )
}

fn iteration_label(iteration: u32, max_iterations: u32) -> String {
    if max_iterations > 0 {
        format!("{iteration} / {max_iterations}")
    } else {
        format!("{iteration} (unlimited)")
    }
}

fn elapsed_duration_label(started_at: &str) -> Option<String> {
    let started = DateTime::parse_from_rfc3339(started_at).ok()?;
    let elapsed = Utc::now().signed_duration_since(started.with_timezone(&Utc));
    let elapsed_ms = elapsed.num_milliseconds().max(0) as u64;
    Some(format_duration_long(elapsed_ms))
}

fn format_duration_long(ms: u64) -> String {
    let total_seconds = ms / 1_000;
    let hours = total_seconds / 3_600;
    let minutes = (total_seconds % 3_600) / 60;
    let seconds = total_seconds % 60;

    if hours > 0 {
        format!("{hours}h {minutes}m {seconds}s")
    } else if minutes > 0 {
        format!("{minutes}m {seconds}s")
    } else {
        format!("{seconds}s")
    }
}

fn truncate_for_status(value: &str, max_chars: usize) -> String {
    let mut chars = value.chars();
    let truncated = chars.by_ref().take(max_chars).collect::<String>();
    if chars.next().is_some() {
        format!("{truncated}...")
    } else {
        truncated
    }
}

fn rotation_index(state: &RalphState) -> usize {
    let rotation = state.rotation.as_ref().expect("rotation should exist");
    let len = rotation.len();
    if len == 0 {
        return 0;
    }

    state.rotation_index.unwrap_or_default() % len
}

fn agent_label(agent: &str) -> &str {
    default_label(agent, "OpenCode")
}

fn default_label<'a>(value: &'a str, fallback: &'a str) -> &'a str {
    if value.is_empty() { fallback } else { value }
}

fn struggle_detected(struggle: &StruggleIndicators) -> bool {
    struggle.no_progress_iterations >= 3
        || struggle.short_iterations >= 3
        || struggle.repeated_errors.values().any(|count| *count >= 2)
}

fn repeated_errors(struggle: &StruggleIndicators) -> Vec<(&str, u32)> {
    let mut repeated = struggle
        .repeated_errors
        .iter()
        .filter(|(_, count)| **count >= 2)
        .map(|(error, count)| (error.as_str(), *count))
        .collect::<Vec<_>>();
    repeated.sort_by_key(|(error, count)| (Reverse(*count), *error));
    repeated
}

#[cfg(test)]
mod tests {
    use super::{format_duration_long, render_status};
    use crate::state::model::{IterationHistory, RalphHistory, RalphState, StruggleIndicators};
    use crate::state::store::RalphStore;
    use std::collections::BTreeMap;
    use tempfile::tempdir;

    #[test]
    fn renders_active_loop_history_and_pending_context() {
        let temp = tempdir().expect("temp dir");
        let store = RalphStore::new(temp.path());
        store
            .save_state(&RalphState {
                active: true,
                iteration: 3,
                max_iterations: 20,
                completion_promise: "COMPLETE".to_string(),
                tasks_mode: true,
                task_promise: "READY_FOR_NEXT_TASK".to_string(),
                prompt: "Port the status command".to_string(),
                agent: "opencode".to_string(),
                ..RalphState::default()
            })
            .expect("save state");
        store
            .save_history(&RalphHistory {
                iterations: vec![IterationHistory {
                    iteration: 2,
                    duration_ms: 65_000,
                    agent: "opencode".to_string(),
                    model: "gpt-5.4".to_string(),
                    tools_used: BTreeMap::from([("bash".to_string(), 3), ("read".to_string(), 1)]),
                    ..IterationHistory::default()
                }],
                total_duration_ms: 65_000,
                struggle_indicators: StruggleIndicators::default(),
            })
            .expect("save history");
        store
            .save_context("# Ralph Loop Context\n\nNeed better status output\n")
            .expect("save context");
        std::fs::write(
            store.paths().tasks.clone(),
            "# Ralph Tasks\n- [/] Implement --status\n- [ ] Add tests\n",
        )
        .expect("write tasks");

        let rendered = render_status(temp.path(), false).expect("render status");

        assert!(rendered.contains("ACTIVE LOOP"));
        assert!(rendered.contains("Iteration:    3 / 20"));
        assert!(rendered.contains("Port the status command"));
        assert!(rendered.contains("PENDING CONTEXT"));
        assert!(rendered.contains("Implement --status"));
        assert!(rendered.contains("HISTORY (1 iterations)"));
        assert!(rendered.contains("bash(3) read(1)"));
    }

    #[test]
    fn formats_long_durations_like_reference_cli() {
        assert_eq!(format_duration_long(59_000), "59s");
        assert_eq!(format_duration_long(61_000), "1m 1s");
        assert_eq!(format_duration_long(3_661_000), "1h 1m 1s");
    }
}
