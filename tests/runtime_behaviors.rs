use open_ralph_wiggum_rust::cli::args::Cli;
use open_ralph_wiggum_rust::loop_engine::engine::{
    AgentRunResult, LoopOutcomeKind, run_loop_with_executor,
};
use open_ralph_wiggum_rust::state::model::{PendingQuestion, RalphHistory, RalphState};
use open_ralph_wiggum_rust::state::store::RalphStore;
use std::collections::BTreeMap;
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
        no_stream: true,
        verbose_tools: false,
        questions: false,
        no_questions: true,
        no_commit: true,
    }
}

#[tokio::test]
async fn resuming_active_state_uses_saved_iteration_and_history() {
    let temp = tempdir().expect("temp dir");
    let store = RalphStore::new(temp.path());
    store
        .save_state(&RalphState {
            active: true,
            iteration: 4,
            max_iterations: 9,
            completion_promise: "COMPLETE".to_string(),
            prompt: "Resume from disk".to_string(),
            agent: "opencode".to_string(),
            ..RalphState::default()
        })
        .expect("save state");
    store
        .save_history(&RalphHistory {
            total_duration_ms: 123,
            ..RalphHistory::default()
        })
        .expect("save history");

    let cli = cli("ignored because saved state is active");
    let mut seen_request = None;
    let outcome = run_loop_with_executor(temp.path(), cli, |request| {
        seen_request = Some(request);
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
    .expect("loop should complete");

    let request = seen_request.expect("request captured");
    assert_eq!(request.iteration, 4);
    assert!(request.prompt.contains("Resume from disk"));
    assert_eq!(outcome.kind, LoopOutcomeKind::Completed);
    assert_eq!(outcome.iterations, 4);
    assert_eq!(outcome.total_duration_ms, 123);
}

#[tokio::test]
async fn tasks_mode_bootstraps_task_file_before_first_iteration() {
    let temp = tempdir().expect("temp dir");
    let mut cli = cli("Work the task list");
    cli.tasks = true;
    cli.max_iterations = Some(1);

    let outcome = run_loop_with_executor(temp.path(), cli, |_request| async {
        Ok(AgentRunResult {
            stdout: "still working\n".to_string(),
            stderr: String::new(),
            exit_code: 0,
            tools_used: BTreeMap::new(),
        })
    })
    .await
    .expect("loop should stop at max iterations");

    let tasks = std::fs::read_to_string(temp.path().join(".ralph/ralph-tasks.md"))
        .expect("tasks file created");
    assert_eq!(outcome.kind, LoopOutcomeKind::MaxIterationsReached);
    assert!(tasks.contains("# Ralph Tasks"));
    assert!(tasks.contains("ralph-rs --add-task"));
}

#[tokio::test]
async fn completion_clears_runtime_files_after_success() {
    let temp = tempdir().expect("temp dir");
    let store = RalphStore::new(temp.path());
    store
        .save_context("# Ralph Loop Context\n\nKeep this around\n")
        .expect("save context");
    store
        .push_pending_question(PendingQuestion {
            question: "Need input".to_string(),
            timestamp: "2026-03-17T07:45:18.155Z".to_string(),
        })
        .expect("save question");

    let outcome = run_loop_with_executor(temp.path(), cli("Finish cleanly"), |_request| async {
        Ok(AgentRunResult {
            stdout: "done\n<promise>COMPLETE</promise>\n".to_string(),
            stderr: String::new(),
            exit_code: 0,
            tools_used: BTreeMap::new(),
        })
    })
    .await
    .expect("loop should complete");

    assert_eq!(outcome.kind, LoopOutcomeKind::Completed);
    assert!(!temp.path().join(".ralph/ralph-loop.state.json").exists());
    assert!(!temp.path().join(".ralph/ralph-history.json").exists());
    assert!(!temp.path().join(".ralph/ralph-context.md").exists());
    assert!(!temp.path().join(".ralph/ralph-questions.json").exists());
}
