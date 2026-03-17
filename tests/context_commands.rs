use assert_cmd::Command;
use predicates::prelude::*;
use std::fs;
use tempfile::tempdir;

#[test]
fn add_context_writes_pending_context_file() {
    let temp = tempdir().expect("temp dir");

    Command::cargo_bin("ralph-rs")
        .expect("binary exists")
        .current_dir(temp.path())
        .args(["--add-context", "Focus on the status command first"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Context added"));

    let context_path = temp.path().join(".ralph/ralph-context.md");
    let contents = fs::read_to_string(context_path).expect("context file should exist");
    assert!(contents.starts_with("# Ralph Loop Context\n\n## Context added at "));
    assert!(contents.contains("Focus on the status command first\n"));
}

#[test]
fn add_context_reports_next_iteration_when_state_is_active() {
    let temp = tempdir().expect("temp dir");
    let ralph_dir = temp.path().join(".ralph");
    fs::create_dir_all(&ralph_dir).expect("create .ralph");
    fs::write(
        ralph_dir.join("ralph-loop.state.json"),
        r#"{
  "active": true,
  "iteration": 3
}"#,
    )
    .expect("write state");

    Command::cargo_bin("ralph-rs")
        .expect("binary exists")
        .current_dir(temp.path())
        .args(["--add-context", "Focus on iteration four"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Will be picked up in iteration 4"));
}

#[test]
fn clear_context_removes_pending_context_file() {
    let temp = tempdir().expect("temp dir");
    let ralph_dir = temp.path().join(".ralph");
    fs::create_dir_all(&ralph_dir).expect("create .ralph");
    fs::write(ralph_dir.join("ralph-context.md"), "stale context\n").expect("seed context");

    Command::cargo_bin("ralph-rs")
        .expect("binary exists")
        .current_dir(temp.path())
        .arg("--clear-context")
        .assert()
        .success()
        .stdout(predicate::str::contains("Context cleared"));

    assert!(!ralph_dir.join("ralph-context.md").exists());
}
