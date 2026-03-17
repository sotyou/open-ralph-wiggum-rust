# open-ralph-wiggum-rust

`open-ralph-wiggum-rust` is a Rust rewrite of
[`open-ralph-wiggum`](https://github.com/Th0rgal/open-ralph-wiggum).

The goal is to preserve the original CLI behavior and `.ralph` workflow while
moving the implementation into a Rust codebase.

Status: alpha, with parity against the upstream TypeScript project still in
progress.

The project already includes the main loop, `.ralph` state handling,
task/context commands, status reporting, and runtime tests. The remaining work
is mostly parity polish against the upstream TypeScript implementation.

## What This Project Is

- a Rust port of `open-ralph-wiggum`
- a compatible CLI that works with the same `.ralph` state directory model
- an in-progress rewrite focused on parity with the upstream project

## Project Status

- core CLI surface and runtime loop are implemented
- `.ralph` state files, task mode, status, and context commands are covered by tests
- behavior is still being tightened to match the TypeScript reference more closely

## Binary Name

To avoid confusion with the upstream project, this repository uses the binary
name `ralph-rs`.

- crate/package name: `open-ralph-wiggum-rust`
- CLI binary name: `ralph-rs`

Examples:

```bash
cargo run -- --help
cargo run -- --status
cargo run -- --list-tasks
```

If you install the binary directly, use `ralph-rs` instead of `ralph`.

## Quick Start

Prerequisites:

- Rust toolchain with `cargo`

Install from the repository root:

```bash
cargo install --path .
```

Common commands:

```bash
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test
cargo install --path .
cargo run -- --help
```

Basic CLI examples:

```bash
cargo run -- "Port missing status behavior"
cargo run -- --status
cargo run -- --list-tasks
cargo run -- --add-context "Focus on CLI parity for --status"
```

## Project Layout

- `src/main.rs` - binary entrypoint
- `src/lib.rs` - crate root for shared modules and tests
- `src/cli/` - argument parsing and command models
- `src/loop/` - iterative loop engine and runtime coordination
- `src/state/` - `.ralph` state files and persistence helpers
- `src/prompt/` - prompt assembly and template rendering
- `src/tasks/` - task markdown parsing and task progression rules
- `src/git/` - git integration boundary
- `src/output/` - terminal formatting, ANSI cleanup, and promise detection helpers
- `src/agents/` - external agent command integration
- `tests/` - parity and runtime behavior coverage

## Project Origin

This repository is based on the upstream TypeScript project and rewrites it in
Rust. It should be understood primarily as a Rust reimplementation of
`open-ralph-wiggum`.

The short version of the joke is that Codex helped set up the workflow, and
Ralph then helped rewrite Ralph in Rust.

## Notes

- runtime state lives in `.ralph/`
- the CLI binary name is `ralph-rs` to distinguish it from the upstream `ralph`
