use open_ralph_wiggum_rust::tasks::markdown::tasks_markdown_all_complete;

#[test]
fn requires_at_least_one_task() {
    assert!(!tasks_markdown_all_complete(
        "# Ralph Tasks\n\nNo tasks yet."
    ));
}

#[test]
fn returns_false_for_pending_or_in_progress_tasks() {
    let markdown = "# Ralph Tasks\n- [x] Done\n- [ ] Pending\n  - [/] In progress";
    assert!(!tasks_markdown_all_complete(markdown));
}

#[test]
fn returns_true_only_when_all_tasks_are_done() {
    let markdown = "# Ralph Tasks\n- [x] Task 1\n- [X] Task 2\n  - [x] Task 2.1";
    assert!(tasks_markdown_all_complete(markdown));
}
