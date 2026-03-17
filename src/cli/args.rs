//! CLI types for the Rust rewrite.
//!
//! This file starts with the core runtime flags that the Ralph workflow needs.

use clap::{ArgAction, Parser};
use std::path::PathBuf;

/// Top-level command-line interface.
#[derive(Debug, Clone, Parser)]
#[command(name = "ralph-rs")]
#[command(about = "Rust rewrite of the Ralph Wiggum loop")]
pub struct Cli {
    /// Inline task prompt.
    pub prompt: Option<String>,

    /// AI agent to use for the loop.
    #[arg(long, default_value = "opencode")]
    pub agent: String,

    /// Optional model name.
    #[arg(long)]
    pub model: Option<String>,

    /// Read the task prompt from a file.
    #[arg(long = "prompt-file", short = 'f')]
    pub prompt_file: Option<PathBuf>,

    /// Use a custom prompt template.
    #[arg(long = "prompt-template")]
    pub prompt_template: Option<PathBuf>,

    /// Enable tasks mode.
    #[arg(long, short = 't', action = ArgAction::SetTrue)]
    pub tasks: bool,

    /// Maximum number of loop iterations.
    #[arg(long = "max-iterations")]
    pub max_iterations: Option<u32>,

    /// Minimum number of loop iterations.
    #[arg(long = "min-iterations", default_value_t = 1)]
    pub min_iterations: u32,

    /// Promise that marks full completion.
    #[arg(long = "completion-promise", default_value = "COMPLETE")]
    pub completion_promise: String,

    /// Promise that aborts the loop early.
    #[arg(long = "abort-promise")]
    pub abort_promise: Option<String>,

    /// Promise that marks task completion in tasks mode.
    #[arg(long = "task-promise", default_value = "READY_FOR_NEXT_TASK")]
    pub task_promise: String,

    /// Show active loop status.
    #[arg(long, action = ArgAction::SetTrue)]
    pub status: bool,

    /// Append context for the next iteration.
    #[arg(long = "add-context")]
    pub add_context: Option<String>,

    /// Clear pending context.
    #[arg(long = "clear-context", action = ArgAction::SetTrue)]
    pub clear_context: bool,

    /// List tasks from `.ralph/ralph-tasks.md`.
    #[arg(long = "list-tasks", action = ArgAction::SetTrue)]
    pub list_tasks: bool,

    /// Add a task to `.ralph/ralph-tasks.md`.
    #[arg(long = "add-task")]
    pub add_task: Option<String>,

    /// Remove a task by index from `.ralph/ralph-tasks.md`.
    #[arg(long = "remove-task")]
    pub remove_task: Option<usize>,

    /// Buffer output instead of streaming.
    #[arg(long = "no-stream", action = ArgAction::SetTrue)]
    pub no_stream: bool,

    /// Print every parsed tool line instead of compact summaries.
    #[arg(long = "verbose-tools", action = ArgAction::SetTrue)]
    pub verbose_tools: bool,

    /// Keep interactive question handling enabled.
    #[arg(long = "questions", action = ArgAction::SetTrue, default_value_t = true)]
    pub questions: bool,

    /// Disable interactive question handling.
    #[arg(long = "no-questions", action = ArgAction::SetTrue)]
    pub no_questions: bool,

    /// Disable auto-commit behavior.
    #[arg(long = "no-commit", action = ArgAction::SetTrue)]
    pub no_commit: bool,
}

impl Cli {
    /// Parses command-line arguments from the current process.
    pub fn parse_args() -> Self {
        Self::parse()
    }

    /// Returns whether the loop should prompt the operator for agent questions.
    pub fn handle_questions(&self) -> bool {
        self.questions && !self.no_questions
    }
}
