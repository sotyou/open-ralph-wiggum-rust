//! Core Ralph loop orchestration.

use anyhow::{Result, anyhow, bail};
use chrono::Utc;
use std::collections::BTreeMap;
use std::fs;
use std::future::Future;
use std::path::Path;
use std::sync::Arc;
use tokio::time::{Duration, sleep};

use crate::agents::runtime::{RunAgentOptions, detect_question_output, run_agent_with_options};
use crate::cli::args::Cli;
use crate::git_support::snapshot::{
    auto_commit_changes, capture_file_snapshot, get_modified_files_since_snapshot,
};
use crate::output::promise::check_terminal_promise;
use crate::prompt::filesystem::load_prompt;
use crate::prompt::template::load_custom_prompt_template;
use crate::state::model::{IterationHistory, PendingQuestion, RalphHistory, RalphState};
use crate::state::store::RalphStore;
use crate::tasks::markdown::{TaskItem, TaskStatus, parse_tasks, tasks_markdown_all_complete};

const TASKS_FILE_TEMPLATE: &str =
    "# Ralph Tasks\n\nAdd your tasks below using: `ralph-rs --add-task \"description\"`\n";

/// Executor input for one Ralph iteration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoopIterationRequest {
    /// Fully rendered prompt for the current iteration.
    pub prompt: String,
    /// Iteration number being executed.
    pub iteration: u32,
    /// Selected agent identifier.
    pub agent: String,
    /// Selected model, when configured.
    pub model: String,
}

/// Captured result for one agent invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentRunResult {
    /// Agent stdout captured for promise detection.
    pub stdout: String,
    /// Agent stderr, included in history error extraction.
    pub stderr: String,
    /// Agent process exit code.
    pub exit_code: i32,
    /// Detected tool usage counts parsed from agent output.
    pub tools_used: BTreeMap<String, u32>,
}

/// Final reason the current loop invocation stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoopOutcomeKind {
    /// The completion promise was accepted.
    Completed,
    /// The abort promise was detected.
    Aborted,
    /// The loop stopped because it exceeded `max_iterations`.
    MaxIterationsReached,
}

/// Final loop outcome returned to the CLI layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoopOutcome {
    /// Why the loop finished.
    pub kind: LoopOutcomeKind,
    /// Last completed iteration count.
    pub iterations: u32,
    /// Aggregate duration persisted in history.
    pub total_duration_ms: u64,
}

/// Runs the Ralph loop using a caller-provided executor.
pub async fn run_loop_with_executor<F, Fut>(
    project_root: impl AsRef<Path>,
    cli: Cli,
    mut executor: F,
) -> Result<LoopOutcome>
where
    F: FnMut(LoopIterationRequest) -> Fut,
    Fut: Future<Output = Result<AgentRunResult>>,
{
    let project_root = project_root.as_ref();
    let store = RalphStore::new(project_root);
    store.ensure_root_dir()?;
    let loaded_prompt = load_prompt(&cli)?;
    let existing_state = store.load_state()?;
    let resuming = existing_state.as_ref().is_some_and(|state| state.active);

    let mut state = if let Some(existing_state) = existing_state.filter(|state| state.active) {
        existing_state
    } else {
        build_new_state(&cli, loaded_prompt.as_ref())?
    };

    validate_promises(&state)?;
    ensure_tasks_file_if_needed(&store, &state)?;

    if !resuming {
        store.save_state(&state)?;
    }

    let mut history = if resuming {
        store.load_history()?
    } else {
        RalphHistory::default()
    };
    if !resuming {
        store.save_history(&history)?;
    }

    loop {
        if state.max_iterations > 0 && state.iteration > state.max_iterations {
            store.clear_state()?;
            store.clear_pending_questions()?;
            return Ok(LoopOutcome {
                kind: LoopOutcomeKind::MaxIterationsReached,
                iterations: state.iteration.saturating_sub(1),
                total_duration_ms: history.total_duration_ms,
            });
        }

        inject_pending_answer_into_context(&store)?;
        let context_at_start = store.load_context()?;
        let snapshot_before = capture_file_snapshot(project_root);
        let iteration_start = Utc::now();
        let request = LoopIterationRequest {
            prompt: build_prompt(project_root, &store, &state)?,
            iteration: state.iteration,
            agent: state.agent.clone(),
            model: state.model.clone(),
        };

        let result = match executor(request).await {
            Ok(result) => result,
            Err(error) => {
                let iteration_duration = millis_since(iteration_start);
                record_iteration(
                    &mut history,
                    &state,
                    IterationRecord {
                        iteration_start,
                        iteration_duration,
                        result: AgentRunResult {
                            stdout: String::new(),
                            stderr: String::new(),
                            exit_code: -1,
                            tools_used: BTreeMap::new(),
                        },
                        files_modified: Vec::new(),
                        completion_detected: false,
                        errors: vec![error.to_string()],
                    },
                );
                store.save_history(&history)?;
                advance_state(&store, &mut state)?;
                sleep(Duration::from_secs(2)).await;
                continue;
            }
        };

        let iteration_duration = millis_since(iteration_start);
        let combined_output = format!("{}\n{}", result.stdout, result.stderr);
        let abort_detected = state
            .abort_promise
            .as_deref()
            .is_some_and(|promise| check_terminal_promise(&result.stdout, promise));
        let task_completion_detected =
            state.tasks_mode && check_terminal_promise(&result.stdout, &state.task_promise);
        let mut completion_detected =
            check_terminal_promise(&result.stdout, &state.completion_promise);

        if state.tasks_mode && completion_detected {
            completion_detected = store.paths().tasks.exists()
                && tasks_markdown_all_complete(&fs::read_to_string(&store.paths().tasks)?);
        }

        let snapshot_after = capture_file_snapshot(project_root);
        let files_modified = get_modified_files_since_snapshot(&snapshot_before, &snapshot_after);

        record_iteration(
            &mut history,
            &state,
            IterationRecord {
                iteration_start,
                iteration_duration,
                result,
                files_modified,
                completion_detected,
                errors: extract_errors(&combined_output),
            },
        );
        store.save_history(&history)?;

        if abort_detected {
            clear_runtime_files(&store, true)?;
            return Ok(LoopOutcome {
                kind: LoopOutcomeKind::Aborted,
                iterations: state.iteration,
                total_duration_ms: history.total_duration_ms,
            });
        }

        if cli.handle_questions() {
            handle_agent_question(&store, &state.agent, &combined_output).await?;
        }

        if completion_detected && state.iteration >= state.min_iterations {
            clear_runtime_files(&store, true)?;
            return Ok(LoopOutcome {
                kind: LoopOutcomeKind::Completed,
                iterations: state.iteration,
                total_duration_ms: history.total_duration_ms,
            });
        }

        // Only context present at iteration start is consumed here so mid-iteration
        // additions survive into the next pass.
        if context_at_start.is_some() {
            store.clear_context()?;
        }

        if !cli.no_commit {
            let _ = auto_commit_changes(project_root, state.iteration);
        }

        let _ = task_completion_detected;
        advance_state(&store, &mut state)?;
        sleep(Duration::from_secs(1)).await;
    }
}

/// Runs the CLI loop entrypoint with the built-in agent adapters.
pub async fn run_loop(project_root: impl AsRef<Path>, cli: Cli) -> Result<LoopOutcome> {
    let runtime_options = RunAgentOptions {
        stream_output: !cli.no_stream,
        compact_tools: !cli.verbose_tools,
        heartbeat_interval: configured_heartbeat_interval(),
        ..RunAgentOptions::default()
    };
    let runtime_options = Arc::new(runtime_options);

    run_loop_with_executor(project_root.as_ref(), cli, |request| {
        let root = project_root.as_ref().to_path_buf();
        let runtime_options = Arc::clone(&runtime_options);
        async move { run_agent_with_options(root, &request, *runtime_options).await }
    })
    .await
}

fn configured_heartbeat_interval() -> Duration {
    if let Ok(raw) = std::env::var("RALPH_HEARTBEAT_INTERVAL_MS")
        && let Ok(milliseconds) = raw.parse::<u64>()
    {
        return Duration::from_millis(milliseconds.max(1));
    }

    if cfg!(test) {
        Duration::from_secs(1)
    } else {
        Duration::from_secs(10)
    }
}

/// Builds the default or custom prompt for the current iteration.
pub fn build_prompt(
    project_root: impl AsRef<Path>,
    store: &RalphStore,
    state: &RalphState,
) -> Result<String> {
    if let Some(template_path) = &state.prompt_template {
        return load_custom_prompt_template(template_path, state, project_root);
    }

    let context = store.load_context()?.unwrap_or_default().trim().to_string();
    let context_section = if context.is_empty() {
        String::new()
    } else {
        format!("\n## Additional Context (added by user mid-loop)\n\n{context}\n\n---\n")
    };

    if state.tasks_mode {
        let tasks_section = build_tasks_mode_section(store, state)?;
        return Ok(format!(
            "# Ralph Wiggum Loop - Iteration {}\n\nYou are in an iterative development loop working through a task list.\n{}{}## Your Main Goal\n\n{}\n\n## Critical Rules\n\n- Work on ONE task at a time from .ralph/ralph-tasks.md\n- ONLY output <promise>{}</promise> when the current task is complete and marked in ralph-tasks.md\n- ONLY output <promise>{}</promise> when ALL tasks are truly done\n- Output promise tags DIRECTLY - do not quote them, explain them, or say you \"will\" output them\n- Do NOT lie or output false promises to exit the loop\n- If stuck, try a different approach\n- Check your work before claiming completion\n\n## Current Iteration: {}{}\n\nTasks Mode: ENABLED - Work on one task at a time from ralph-tasks.md\n\nNow, work on the current task. Good luck!",
            state.iteration,
            context_section,
            tasks_section,
            state.prompt,
            state.task_promise,
            state.completion_promise,
            iteration_progress_label(state),
            min_iterations_label(state),
        ));
    }

    Ok(format!(
        "# Ralph Wiggum Loop - Iteration {}\n\nYou are in an iterative development loop. Work on the task below until you can genuinely complete it.\n{}\n## Your Task\n\n{}\n\n## Instructions\n\n1. Read the current state of files to understand what's been done\n2. Track your progress and plan remaining work\n3. Make progress on the task\n4. Run tests/verification if applicable\n5. When the task is GENUINELY COMPLETE, output:\n   <promise>{}</promise>\n\n## Critical Rules\n\n- ONLY output <promise>{}</promise> when the task is truly done\n- Output the promise tag DIRECTLY - do not quote it, explain it, or say you \"will\" output it\n- Do NOT lie or output false promises to exit the loop\n- If stuck, try a different approach\n- Check your work before claiming completion\n- The loop will continue until you succeed\n\n## Current Iteration: {}{}\n\nNow, work on the task. Good luck!",
        state.iteration,
        context_section,
        state.prompt,
        state.completion_promise,
        state.completion_promise,
        iteration_progress_label(state),
        min_iterations_label(state),
    ))
}

fn build_new_state(
    cli: &Cli,
    loaded_prompt: Option<&crate::prompt::filesystem::LoadedPrompt>,
) -> Result<RalphState> {
    let prompt = loaded_prompt
        .map(|prompt| prompt.contents.clone())
        .or_else(|| cli.prompt.clone())
        .filter(|prompt| !prompt.is_empty())
        .ok_or_else(|| anyhow!("No prompt provided"))?;

    Ok(RalphState {
        active: true,
        iteration: 1,
        min_iterations: cli.min_iterations,
        max_iterations: cli.max_iterations.unwrap_or_default(),
        completion_promise: cli.completion_promise.clone(),
        abort_promise: cli.abort_promise.clone(),
        tasks_mode: cli.tasks,
        task_promise: cli.task_promise.clone(),
        prompt,
        prompt_template: cli
            .prompt_template
            .as_ref()
            .map(|path| path.display().to_string()),
        started_at: Some(Utc::now().to_rfc3339()),
        model: cli.model.clone().unwrap_or_default(),
        agent: cli.agent.clone(),
        rotation: None,
        rotation_index: None,
    })
}

fn validate_promises(state: &RalphState) -> Result<()> {
    if state.tasks_mode && state.completion_promise.trim() == state.task_promise.trim() {
        bail!(
            "completion and task promises must be different in tasks mode: '{}' vs '{}'",
            state.completion_promise,
            state.task_promise
        );
    }

    if state.max_iterations > 0 && state.min_iterations > state.max_iterations {
        bail!(
            "--min-iterations ({}) cannot be greater than --max-iterations ({})",
            state.min_iterations,
            state.max_iterations
        );
    }

    Ok(())
}

fn ensure_tasks_file_if_needed(store: &RalphStore, state: &RalphState) -> Result<()> {
    if state.tasks_mode && !store.paths().tasks.exists() {
        fs::write(&store.paths().tasks, TASKS_FILE_TEMPLATE)?;
    }
    Ok(())
}

fn build_tasks_mode_section(store: &RalphStore, state: &RalphState) -> Result<String> {
    if !store.paths().tasks.exists() {
        return Ok(
            "## TASKS MODE: Enabled (no tasks file found)\n\nCreate .ralph/ralph-tasks.md with your task list, or use `ralph-rs --add-task \"description\"` to add tasks.\n"
                .to_string(),
        );
    }

    let tasks_content = fs::read_to_string(&store.paths().tasks)?;
    let tasks = parse_tasks(&tasks_content);
    let task_instructions = if let Some(task) = find_current_task(&tasks) {
        format!(
            "\n🔄 CURRENT TASK: \"{}\"\n   Focus on completing this specific task.\n   When done: Mark as [x] in .ralph/ralph-tasks.md and output <promise>{}</promise>",
            task.text, state.task_promise
        )
    } else if let Some(task) = find_next_task(&tasks) {
        format!(
            "\n📍 NEXT TASK: \"{}\"\n   Mark as [/] in .ralph/ralph-tasks.md before starting.\n   When done: Mark as [x] and output <promise>{}</promise>",
            task.text, state.task_promise
        )
    } else if tasks_markdown_all_complete(&tasks_content) {
        format!(
            "\n✅ ALL TASKS COMPLETE!\n   Output <promise>{}</promise> to finish.",
            state.completion_promise
        )
    } else {
        "\n📋 No tasks found. Add tasks to .ralph/ralph-tasks.md or use `ralph-rs --add-task`"
            .to_string()
    };

    Ok(format!(
        "## TASKS MODE: Working through task list\n\nCurrent tasks from .ralph/ralph-tasks.md:\n```markdown\n{}\n```{}\n\n### Task Workflow\n1. Find any task marked [/] (in progress). If none, pick the first [ ] task.\n2. Mark the task as [/] in ralph-tasks.md before starting.\n3. Complete the task.\n4. Mark as [x] when verified complete.\n5. Output <promise>{}</promise> to move to the next task.\n6. Only output <promise>{}</promise> when ALL tasks are [x].\n\n---\n",
        tasks_content.trim(),
        task_instructions,
        state.task_promise,
        state.completion_promise,
    ))
}

fn find_current_task(tasks: &[TaskItem]) -> Option<&TaskItem> {
    tasks
        .iter()
        .find(|task| task.status == TaskStatus::InProgress)
}

fn find_next_task(tasks: &[TaskItem]) -> Option<&TaskItem> {
    tasks.iter().find(|task| task.status == TaskStatus::Todo)
}

fn iteration_progress_label(state: &RalphState) -> String {
    if state.max_iterations > 0 {
        format!("{} / {}", state.iteration, state.max_iterations)
    } else {
        format!("{} (unlimited)", state.iteration)
    }
}

fn min_iterations_label(state: &RalphState) -> String {
    format!(" (min: {})", state.min_iterations)
}

fn advance_state(store: &RalphStore, state: &mut RalphState) -> Result<()> {
    if let Some(rotation) = &state.rotation
        && !rotation.is_empty()
    {
        state.rotation_index =
            Some((state.rotation_index.unwrap_or_default() + 1) % rotation.len());
    }
    state.iteration += 1;
    store.save_state(state)
}

fn clear_runtime_files(store: &RalphStore, clear_history: bool) -> Result<()> {
    store.clear_state()?;
    if clear_history {
        store.clear_history()?;
    }
    store.clear_context()?;
    store.clear_pending_questions()?;
    Ok(())
}

fn inject_pending_answer_into_context(store: &RalphStore) -> Result<()> {
    let Some(answer) = store.pop_pending_question()? else {
        return Ok(());
    };

    let existing_context = store.load_context()?.unwrap_or_default();
    let answer_context = format!(
        "\n## Previous Answer\nYour previous answer was: {}\n",
        answer.question
    );
    let updated_context = if existing_context.trim().is_empty() {
        format!("# Ralph Loop Context\n{answer_context}")
    } else {
        format!("{existing_context}{answer_context}")
    };
    store.save_context(&updated_context)
}

async fn handle_agent_question(store: &RalphStore, agent: &str, output: &str) -> Result<()> {
    let Some(question) = detect_question_output(agent, output) else {
        return Ok(());
    };

    println!("\n🤔 Agent asked a question. Pausing to get your answer...");
    let answer = prompt_user(&question).await?;
    if answer.trim().is_empty() {
        println!("ℹ️  No answer provided, continuing without user input");
        return Ok(());
    }

    store.push_pending_question(PendingQuestion {
        question: answer,
        timestamp: Utc::now().to_rfc3339(),
    })?;
    println!("✅ Answer saved for the next iteration");
    Ok(())
}

async fn prompt_user(question: &str) -> Result<String> {
    let question = question.to_string();
    tokio::task::spawn_blocking(move || -> Result<String> {
        use std::io::{self, Write};

        print!("\n🤔 Question: {question}\nYour answer: ");
        io::stdout().flush()?;

        let mut answer = String::new();
        io::stdin().read_line(&mut answer)?;
        Ok(answer.trim_end_matches(['\r', '\n']).to_string())
    })
    .await?
}

fn millis_since(started_at: chrono::DateTime<Utc>) -> u64 {
    let elapsed = Utc::now() - started_at;
    elapsed.num_milliseconds().max(0) as u64
}

struct IterationRecord {
    iteration_start: chrono::DateTime<Utc>,
    iteration_duration: u64,
    result: AgentRunResult,
    files_modified: Vec<String>,
    completion_detected: bool,
    errors: Vec<String>,
}

fn record_iteration(history: &mut RalphHistory, state: &RalphState, record: IterationRecord) {
    let IterationRecord {
        iteration_start,
        iteration_duration,
        result,
        files_modified,
        completion_detected,
        errors,
    } = record;
    let made_progress = !files_modified.is_empty();
    history.iterations.push(IterationHistory {
        iteration: state.iteration,
        started_at: iteration_start.to_rfc3339(),
        ended_at: Utc::now().to_rfc3339(),
        duration_ms: iteration_duration,
        agent: state.agent.clone(),
        model: state.model.clone(),
        tools_used: result.tools_used,
        files_modified,
        exit_code: result.exit_code,
        completion_detected,
        errors: errors.clone(),
    });
    history.total_duration_ms += iteration_duration;

    if made_progress {
        history.struggle_indicators.no_progress_iterations = 0;
    } else {
        history.struggle_indicators.no_progress_iterations += 1;
    }

    if errors.is_empty() {
        history.struggle_indicators.repeated_errors.clear();
    } else {
        for error in errors {
            let key = error.chars().take(100).collect::<String>();
            *history
                .struggle_indicators
                .repeated_errors
                .entry(key)
                .or_insert(0) += 1;
        }
    }

    if iteration_duration < 30_000 {
        history.struggle_indicators.short_iterations += 1;
    } else {
        history.struggle_indicators.short_iterations = 0;
    }
}

fn extract_errors(output: &str) -> Vec<String> {
    let mut errors = Vec::new();

    for line in output.lines() {
        let lower = line.to_ascii_lowercase();
        if lower.contains("error:")
            || lower.contains("failed:")
            || lower.contains("exception:")
            || lower.contains("typeerror")
            || lower.contains("syntaxerror")
            || lower.contains("referenceerror")
            || (lower.contains("test") && lower.contains("fail"))
        {
            let cleaned = line.trim().chars().take(200).collect::<String>();
            if !cleaned.is_empty() && !errors.contains(&cleaned) {
                errors.push(cleaned);
            }
        }
    }

    errors.truncate(10);
    errors
}

#[cfg(test)]
mod tests {
    use super::{
        AgentRunResult, LoopOutcomeKind, build_prompt, extract_errors, run_loop_with_executor,
    };
    use crate::cli::args::Cli;
    use crate::state::model::PendingQuestion;
    use crate::state::store::RalphStore;
    use std::collections::BTreeMap;
    use std::process::Command;
    use tempfile::tempdir;

    fn cli(prompt: &str) -> Cli {
        Cli {
            prompt: Some(prompt.to_string()),
            agent: "opencode".to_string(),
            model: None,
            prompt_file: None,
            prompt_template: None,
            tasks: false,
            max_iterations: None,
            min_iterations: 1,
            completion_promise: "COMPLETE".to_string(),
            abort_promise: None,
            task_promise: "READY_FOR_NEXT_TASK".to_string(),
            status: false,
            add_context: None,
            clear_context: false,
            list_tasks: false,
            add_task: None,
            remove_task: None,
            no_stream: false,
            verbose_tools: false,
            questions: true,
            no_questions: false,
            no_commit: false,
        }
    }

    #[tokio::test]
    async fn completion_waits_for_minimum_iterations() {
        let temp = tempdir().expect("temp dir");
        let mut cli = cli("Finish the rewrite");
        cli.min_iterations = 2;
        cli.max_iterations = Some(3);

        let mut calls = 0;
        let outcome = run_loop_with_executor(temp.path(), cli, |_request| {
            calls += 1;
            async move {
                Ok(AgentRunResult {
                    stdout: "done\n<promise>COMPLETE</promise>\n".to_string(),
                    stderr: String::new(),
                    exit_code: 0,
                    tools_used: BTreeMap::new(),
                })
            }
        })
        .await
        .expect("loop should succeed");

        assert_eq!(calls, 2);
        assert_eq!(outcome.kind, LoopOutcomeKind::Completed);
        assert_eq!(outcome.iterations, 2);
        assert!(!temp.path().join(".ralph/ralph-loop.state.json").exists());
    }

    #[tokio::test]
    async fn tasks_mode_completion_requires_all_tasks_done() {
        let temp = tempdir().expect("temp dir");
        let store = RalphStore::new(temp.path());
        store.ensure_root_dir().expect("ensure .ralph");
        std::fs::write(
            temp.path().join(".ralph/ralph-tasks.md"),
            "# Ralph Tasks\n\n- [/] Current task\n- [ ] Later task\n",
        )
        .expect("write tasks");

        let mut cli = cli("Work the task list");
        cli.tasks = true;
        cli.max_iterations = Some(2);

        let mut calls = 0;
        let outcome = run_loop_with_executor(temp.path(), cli, |_request| {
            calls += 1;
            async move {
                Ok(AgentRunResult {
                    stdout: "done\n<promise>COMPLETE</promise>\n".to_string(),
                    stderr: String::new(),
                    exit_code: 0,
                    tools_used: BTreeMap::new(),
                })
            }
        })
        .await
        .expect("loop should return outcome");

        assert_eq!(calls, 2);
        assert_eq!(outcome.kind, LoopOutcomeKind::MaxIterationsReached);
    }

    #[tokio::test]
    async fn abort_promise_stops_with_abort_outcome() {
        let temp = tempdir().expect("temp dir");
        let mut cli = cli("Abort on unmet precondition");
        cli.abort_promise = Some("ABORT".to_string());

        let outcome = run_loop_with_executor(temp.path(), cli, |_request| async {
            Ok(AgentRunResult {
                stdout: "stop\n<promise>ABORT</promise>\n".to_string(),
                stderr: String::new(),
                exit_code: 0,
                tools_used: BTreeMap::new(),
            })
        })
        .await
        .expect("loop should return abort");

        assert_eq!(outcome.kind, LoopOutcomeKind::Aborted);
        assert_eq!(outcome.iterations, 1);
    }

    #[tokio::test]
    async fn pending_answers_are_injected_into_the_next_prompt() {
        let temp = tempdir().expect("temp dir");
        let store = RalphStore::new(temp.path());
        store
            .push_pending_question(PendingQuestion {
                question: "Yes, update the docs too".to_string(),
                timestamp: "2026-03-17T07:50:00.000Z".to_string(),
            })
            .expect("seed pending answer");

        let mut cli = cli("Continue the rewrite");
        cli.max_iterations = Some(1);
        cli.no_questions = true;

        let mut prompts = Vec::new();
        let outcome = run_loop_with_executor(temp.path(), cli, |request| {
            prompts.push(request.prompt);
            async move {
                Ok(AgentRunResult {
                    stdout: "still working\n".to_string(),
                    stderr: String::new(),
                    exit_code: 0,
                    tools_used: BTreeMap::new(),
                })
            }
        })
        .await
        .expect("loop should stop at max iterations");

        assert_eq!(outcome.kind, LoopOutcomeKind::MaxIterationsReached);
        assert_eq!(prompts.len(), 1);
        assert!(prompts[0].contains("Your previous answer was: Yes, update the docs too"));
    }

    #[test]
    fn prompt_builder_surfaces_current_task_in_tasks_mode() {
        let temp = tempdir().expect("temp dir");
        let store = RalphStore::new(temp.path());
        store.ensure_root_dir().expect("ensure .ralph");
        std::fs::write(
            temp.path().join(".ralph/ralph-tasks.md"),
            "# Ralph Tasks\n\n- [/] Implement loop engine\n- [ ] Add adapters\n",
        )
        .expect("write tasks");

        let mut state = crate::state::model::RalphState {
            prompt: "Rewrite Open Ralph Wiggum".to_string(),
            tasks_mode: true,
            ..crate::state::model::RalphState::default()
        };
        state.active = true;

        let prompt = build_prompt(temp.path(), &store, &state).expect("build prompt");
        assert!(prompt.contains("CURRENT TASK: \"Implement loop engine\""));
        assert!(prompt.contains("ONLY output <promise>READY_FOR_NEXT_TASK</promise>"));
    }

    #[test]
    fn extracts_reference_style_error_lines() {
        let errors = extract_errors(
            "some log\nError: missing file\nTypeError boom\nthis test did fail badly\n",
        );

        assert_eq!(errors.len(), 3);
        assert!(
            errors
                .iter()
                .any(|line| line.contains("Error: missing file"))
        );
    }

    #[tokio::test]
    async fn auto_commits_iteration_changes_when_enabled() {
        let temp = tempdir().expect("temp dir");
        init_repo(temp.path());
        std::fs::write(temp.path().join("work.txt"), "before\n").expect("write file");
        git(temp.path(), &["add", "."]);
        git_commit(temp.path(), "initial");

        let mut cli = cli("Keep working");
        cli.max_iterations = Some(1);

        let outcome = run_loop_with_executor(temp.path(), cli, |_request| {
            std::fs::write(temp.path().join("work.txt"), "after\n").expect("rewrite file");
            async move {
                Ok(AgentRunResult {
                    stdout: "still working\n".to_string(),
                    stderr: String::new(),
                    exit_code: 0,
                    tools_used: BTreeMap::new(),
                })
            }
        })
        .await
        .expect("loop should stop at max iterations");

        assert_eq!(outcome.kind, LoopOutcomeKind::MaxIterationsReached);
        assert_eq!(
            git_output(temp.path(), &["log", "-1", "--pretty=%s"]).trim(),
            "Ralph iteration 1: work in progress"
        );
    }

    fn init_repo(path: &std::path::Path) {
        git(path, &["init"]);
        git(path, &["config", "user.name", "Test"]);
        git(path, &["config", "user.email", "test@example.invalid"]);
    }

    fn git_commit(path: &std::path::Path, message: &str) {
        git(path, &["commit", "-m", message]);
    }

    fn git(path: &std::path::Path, args: &[&str]) {
        let status = Command::new("git")
            .args(args)
            .current_dir(path)
            .status()
            .expect("run git command");
        assert!(status.success(), "git command should succeed");
    }

    fn git_output(path: &std::path::Path, args: &[&str]) -> String {
        let output = Command::new("git")
            .args(args)
            .current_dir(path)
            .output()
            .expect("run git command");
        assert!(output.status.success(), "git command should succeed");
        String::from_utf8(output.stdout).expect("utf8 output")
    }
}
