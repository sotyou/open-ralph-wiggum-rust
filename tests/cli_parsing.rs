use clap::{CommandFactory, Parser};
use open_ralph_wiggum_rust::cli::args::Cli;
use std::path::PathBuf;

#[test]
fn parses_tasks_mode_and_iteration_flags() {
    let cli = Cli::parse_from([
        "ralph-rs",
        "rewrite the project",
        "--tasks",
        "--max-iterations",
        "40",
        "--min-iterations",
        "2",
        "--agent",
        "codex",
        "--abort-promise",
        "ABORT",
    ]);

    assert_eq!(cli.prompt.as_deref(), Some("rewrite the project"));
    assert!(cli.tasks);
    assert_eq!(cli.max_iterations, Some(40));
    assert_eq!(cli.min_iterations, 2);
    assert_eq!(cli.agent, "codex");
    assert_eq!(cli.abort_promise.as_deref(), Some("ABORT"));
}

#[test]
fn parses_status_and_context_commands() {
    let cli = Cli::parse_from(["ralph-rs", "--status", "--add-context", "focus on tests"]);

    assert!(cli.status);
    assert_eq!(cli.add_context.as_deref(), Some("focus on tests"));
}

#[test]
fn keeps_ralph_binary_name() {
    let command = Cli::command();
    assert_eq!(command.get_name(), "ralph-rs");
}

#[test]
fn parses_stream_and_question_toggles() {
    let cli = Cli::parse_from([
        "ralph-rs",
        "rewrite the runtime",
        "--no-stream",
        "--verbose-tools",
        "--no-questions",
    ]);

    assert!(cli.no_stream);
    assert!(cli.verbose_tools);
    assert!(cli.no_questions);
    assert!(!cli.handle_questions());
}

#[test]
fn parses_prompt_file_and_keeps_question_handling_enabled_by_default() {
    let cli = Cli::parse_from(["ralph-rs", "-f", "prompts/task.md", "--no-commit"]);

    assert_eq!(cli.prompt_file, Some(PathBuf::from("prompts/task.md")));
    assert!(cli.handle_questions());
    assert!(cli.no_commit);
}
