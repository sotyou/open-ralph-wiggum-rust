use assert_cmd::Command;
use predicates::prelude::*;
use std::fs;
use tempfile::tempdir;

#[test]
fn status_reports_when_no_active_loop_exists() {
    let temp = tempdir().expect("temp dir");

    Command::cargo_bin("ralph-rs")
        .expect("binary exists")
        .current_dir(temp.path())
        .arg("--status")
        .assert()
        .success()
        .stdout(predicate::str::contains("No active loop"));
}

#[test]
fn status_reads_saved_state_and_tasks() {
    let temp = tempdir().expect("temp dir");
    let ralph_dir = temp.path().join(".ralph");
    fs::create_dir_all(&ralph_dir).expect("create .ralph");
    fs::write(
        ralph_dir.join("ralph-loop.state.json"),
        r#"{
  "active": true,
  "prompt": "Port the status command",
  "iteration": 3,
  "min_iterations": 1,
  "max_iterations": 20,
  "completion_promise": "COMPLETE",
  "task_promise": "READY_FOR_NEXT_TASK",
  "tasks_mode": true
}"#,
    )
    .expect("write state");
    fs::write(
        ralph_dir.join("ralph-tasks.md"),
        "# Ralph Tasks\n- [/] Implement --status\n- [ ] Add tests\n",
    )
    .expect("write tasks");

    Command::cargo_bin("ralph-rs")
        .expect("binary exists")
        .current_dir(temp.path())
        .arg("--status")
        .assert()
        .success()
        .stdout(predicate::str::contains("3 / 20"))
        .stdout(predicate::str::contains("Port the status command"))
        .stdout(predicate::str::contains("Implement --status"))
        .stdout(predicate::str::contains(
            "Progress: 0/2 complete, 1 in progress",
        ));
}
