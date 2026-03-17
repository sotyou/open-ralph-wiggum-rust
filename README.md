# open-ralph-wiggum-rust

Rust rewrite of [`open-ralph-wiggum`](https://github.com/Th0rgal/open-ralph-wiggum).

A Rust CLI for iterative agent loops with `.ralph` state, task tracking, and
status reporting.

This project ports the original TypeScript CLI to Rust while keeping the same
core idea: an iterative agent loop with `.ralph` state, task tracking, context
injection, and status reporting.

Status: alpha. The core loop and CLI are working, but parity with the upstream
project is still in progress.

The binary name in this repository is `ralph-rs`.

## What It Does

`open-ralph-wiggum-rust` is a CLI that runs an AI coding agent in a repeated
loop until the task is done or a limit is reached.

Current capabilities include:

- iterative loop execution
- `.ralph` runtime state management
- task mode with markdown task files
- `--status`, `--add-context`, and task management commands
- support for multiple agent backends
- test coverage for core loop behavior and CLI features

Supported backends currently include `opencode`, `claude-code`, `codex`, and
`copilot`.

## Installation

From the repository root:

```bash
cargo install --path .
```

This installs the `ralph-rs` binary locally.

## Quick Start

```bash
# Show help
ralph-rs --help

# Run a simple loop
ralph-rs "Create a hello.txt file and output <promise>COMPLETE</promise> when done." \
  --max-iterations 5

# Check active loop status
ralph-rs --status

# Add context for the next iteration
ralph-rs --add-context "Focus on the failing tests first"

# Run in tasks mode
ralph-rs "Implement the next task from the task list" --tasks --max-iterations 10
```

If you prefer running from source during development:

```bash
cargo run -- --help
cargo run -- --status
cargo test
```

## Main Commands

```bash
ralph-rs "<prompt>" [options]
ralph-rs --status
ralph-rs --list-tasks
ralph-rs --add-task "description"
ralph-rs --remove-task 2
ralph-rs --add-context "hint for next iteration"
ralph-rs --clear-context
```

Useful options:

- `--agent <name>` select the agent backend
- `--model <name>` choose a model when supported by the backend
- `--tasks` enable task mode
- `--max-iterations <n>` cap loop iterations
- `--min-iterations <n>` require at least a minimum number of iterations
- `--no-stream` buffer output until the iteration finishes
- `--no-questions` disable interactive question handling
- `--no-commit` disable auto-commit behavior

Use `ralph-rs --help` for the full command surface.

## State Files

Runtime state lives in `.ralph/`.

Important files include:

- `.ralph/ralph-loop.state.json`
- `.ralph/ralph-history.json`
- `.ralph/ralph-context.md`
- `.ralph/ralph-tasks.md`
- `.ralph/ralph-questions.json`

## Project Layout

- `src/cli/` command-line parsing and option handling
- `src/loop/` loop execution and runtime coordination
- `src/state/` `.ralph` file paths, models, and persistence
- `src/tasks/` task parsing and task management commands
- `src/context/` context injection commands
- `src/agents/` external agent integration
- `src/output/` promise parsing and status rendering
- `src/git/` snapshotting and git helpers
- `tests/` integration coverage for CLI and runtime behavior

## Project Origin

This repository is primarily a Rust reimplementation of
`open-ralph-wiggum`.

The short version of the joke is that Codex helped set up the workflow, and
Ralph then helped rewrite Ralph in Rust.

## License

MIT
