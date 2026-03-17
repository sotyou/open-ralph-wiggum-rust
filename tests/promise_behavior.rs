use open_ralph_wiggum_rust::output::promise::{check_terminal_promise, last_non_empty_line};

#[test]
fn detects_completion_when_promise_is_final_line() {
    let output = "Implemented changes.\nAll tests pass.\n<promise>COMPLETE</promise>\n";
    assert!(check_terminal_promise(output, "COMPLETE"));
}

#[test]
fn ignores_non_final_promise_mentions() {
    let output = "Do not output <promise>COMPLETE</promise> yet.\nStill working.";
    assert!(!check_terminal_promise(output, "COMPLETE"));
}

#[test]
fn returns_last_non_empty_line() {
    let output = "line 1\nline 2\n\n";
    assert_eq!(last_non_empty_line(output).as_deref(), Some("line 2"));
}
