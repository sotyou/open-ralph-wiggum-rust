use assert_cmd::Command;
use predicates::prelude::*;
use std::fs;
use tempfile::tempdir;

#[test]
fn add_task_creates_task_file_with_checkbox_entry() {
    let temp = tempdir().expect("temp dir");

    Command::cargo_bin("ralph-rs")
        .expect("binary exists")
        .current_dir(temp.path())
        .args(["--add-task", "Implement agent rotation"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Task added"));

    let tasks_path = temp.path().join(".ralph/ralph-tasks.md");
    let contents = fs::read_to_string(tasks_path).expect("tasks file should exist");
    assert!(contents.contains("# Ralph Tasks"));
    assert!(contents.contains("- [ ] Implement agent rotation"));
}

#[test]
fn remove_task_deletes_task_by_one_based_index() {
    let temp = tempdir().expect("temp dir");
    let ralph_dir = temp.path().join(".ralph");
    fs::create_dir_all(&ralph_dir).expect("create .ralph");
    fs::write(
        ralph_dir.join("ralph-tasks.md"),
        "# Ralph Tasks\n- [ ] Task one\n- [ ] Task two\n",
    )
    .expect("seed tasks");

    Command::cargo_bin("ralph-rs")
        .expect("binary exists")
        .current_dir(temp.path())
        .args(["--remove-task", "1"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Task removed"));

    let contents =
        fs::read_to_string(ralph_dir.join("ralph-tasks.md")).expect("tasks file should exist");
    assert!(!contents.contains("Task one"));
    assert!(contents.contains("Task two"));
}

#[test]
fn list_tasks_prints_existing_markdown_tasks() {
    let temp = tempdir().expect("temp dir");
    let ralph_dir = temp.path().join(".ralph");
    fs::create_dir_all(&ralph_dir).expect("create .ralph");
    fs::write(
        ralph_dir.join("ralph-tasks.md"),
        "# Ralph Tasks\n- [x] Done\n- [ ] Pending\n",
    )
    .expect("seed tasks");

    Command::cargo_bin("ralph-rs")
        .expect("binary exists")
        .current_dir(temp.path())
        .arg("--list-tasks")
        .assert()
        .success()
        .stdout(predicate::str::contains("# Ralph Tasks"))
        .stdout(predicate::str::contains("- [ ] Pending"));
}

#[test]
fn list_tasks_reports_missing_task_file() {
    let temp = tempdir().expect("temp dir");

    Command::cargo_bin("ralph-rs")
        .expect("binary exists")
        .current_dir(temp.path())
        .arg("--list-tasks")
        .assert()
        .success()
        .stdout(predicate::str::contains("No tasks file found"));
}

#[test]
fn remove_task_removes_nested_subtasks_and_notes() {
    let temp = tempdir().expect("temp dir");
    let ralph_dir = temp.path().join(".ralph");
    fs::create_dir_all(&ralph_dir).expect("create .ralph");
    fs::write(
        ralph_dir.join("ralph-tasks.md"),
        "# Ralph Tasks\n\n- [ ] Task one\n  - [ ] Subtask\n  Notes\n- [ ] Task two\n",
    )
    .expect("seed tasks");

    Command::cargo_bin("ralph-rs")
        .expect("binary exists")
        .current_dir(temp.path())
        .args(["--remove-task", "1"])
        .assert()
        .success();

    let contents =
        fs::read_to_string(ralph_dir.join("ralph-tasks.md")).expect("tasks file should exist");
    assert!(!contents.contains("Task one"));
    assert!(!contents.contains("Subtask"));
    assert!(!contents.contains("Notes"));
    assert!(contents.contains("Task two"));
}
