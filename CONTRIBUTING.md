# Contributing

Thanks for contributing to `open-ralph-wiggum-rust`.

## Project Context

This repository is a Rust rewrite of `open-ralph-wiggum`. Keep changes aligned
with the TypeScript reference in `../open-ralph-wiggum/` while only modifying
files in this repository.

## Development Workflow

1. Read `README.md` and the architecture notes that remain in the repository.
2. Prefer capturing behavior with tests before changing runtime logic.
3. Keep modules split by responsibility; avoid moving logic back into one file.
4. Update docs when architecture or user-visible behavior changes.
5. Run verification before opening a pull request.

## Local Setup

```bash
cargo fmt
cargo test
cargo run -- --help
```

## Coding Expectations

- Preserve `.ralph` file names and user-facing command shapes where possible
- Prefer small, focused changes over large mixed refactors
- Add doc comments for public Rust APIs you introduce or significantly change
- Add inline comments only when a behavior is not obvious from the code itself
- Do not modify the TypeScript reference project while checking parity

## Pull Requests

Before opening a pull request:

- rebase or merge cleanly onto the target branch
- run `cargo fmt` and `cargo test`
- describe the user-visible behavior change and the verification you ran
- note any parity gaps that remain relative to `../open-ralph-wiggum/`

## Reporting Issues

Please use the GitHub issue templates when available and include:

- the command you ran
- the expected behavior
- the actual behavior
- relevant `.ralph` state or logs when safe to share
- OS and Rust version
