//! Promise detection utilities aligned with the TypeScript reference behavior.

use regex::Regex;
use std::sync::OnceLock;

fn ansi_pattern() -> &'static Regex {
    static ANSI_PATTERN: OnceLock<Regex> = OnceLock::new();
    ANSI_PATTERN.get_or_init(|| Regex::new(r"\x1b\[[0-9;]*m").expect("valid ansi regex"))
}

/// Strips common ANSI color codes from a string.
pub fn strip_ansi(input: &str) -> String {
    ansi_pattern().replace_all(input, "").to_string()
}

/// Returns the last non-empty line after ANSI stripping.
pub fn last_non_empty_line(output: &str) -> Option<String> {
    strip_ansi(output)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(ToOwned::to_owned)
        .next_back()
}

/// Checks whether the final non-empty line is the expected promise tag.
pub fn check_terminal_promise(output: &str, promise: &str) -> bool {
    let Some(last_line) = last_non_empty_line(output) else {
        return false;
    };

    let pattern = format!(r"(?i)^<promise>\s*{}\s*</promise>$", regex::escape(promise));
    Regex::new(&pattern)
        .expect("valid promise regex")
        .is_match(&last_line)
}

#[cfg(test)]
mod tests {
    use super::{check_terminal_promise, last_non_empty_line, strip_ansi};

    #[test]
    fn strips_ansi_sequences() {
        let output = "\u{1b}[32mDone\u{1b}[0m";
        assert_eq!(strip_ansi(output), "Done");
    }

    #[test]
    fn detects_completion_when_promise_is_final_non_empty_line() {
        let output = [
            "Implemented changes.",
            "All tests pass.",
            "<promise>LEGION_EPIC_DONE_2026_02_17</promise>",
            "",
        ]
        .join("\n");

        assert!(check_terminal_promise(
            &output,
            "LEGION_EPIC_DONE_2026_02_17"
        ));
    }

    #[test]
    fn does_not_detect_completion_when_promise_appears_earlier() {
        let output = [
            "Do not output <promise>LEGION_EPIC_DONE_2026_02_17</promise> yet.",
            "Still working on pending items.",
        ]
        .join("\n");

        assert!(!check_terminal_promise(
            &output,
            "LEGION_EPIC_DONE_2026_02_17"
        ));
    }

    #[test]
    fn does_not_detect_completion_for_different_final_promise() {
        let output = [
            "Task complete, moving to next task.",
            "<promise>READY_FOR_NEXT_TASK</promise>",
        ]
        .join("\n");

        assert!(!check_terminal_promise(
            &output,
            "LEGION_EPIC_DONE_2026_02_17"
        ));
    }

    #[test]
    fn accepts_flexible_whitespace_inside_promise_tags() {
        assert!(check_terminal_promise(
            "<promise>   COMPLETE   </promise>",
            "COMPLETE"
        ));
    }

    #[test]
    fn matches_promise_tags_case_insensitively() {
        assert!(check_terminal_promise(
            "<PROMISE>complete</PROMISE>",
            "COMPLETE"
        ));
    }

    #[test]
    fn returns_last_non_empty_line_after_trimming() {
        let output = "line 1\nline 2\n\n";
        assert_eq!(last_non_empty_line(output).as_deref(), Some("line 2"));
    }
}
