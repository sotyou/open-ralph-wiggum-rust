//! Serializable state models for `.ralph/` files.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

fn default_min_iterations() -> u32 {
    1
}

fn default_completion_promise() -> String {
    "COMPLETE".to_string()
}

fn default_task_promise() -> String {
    "READY_FOR_NEXT_TASK".to_string()
}

/// Represents a resumable Ralph loop session.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RalphState {
    /// Whether a loop is currently active.
    #[serde(default)]
    pub active: bool,
    /// Current iteration count.
    #[serde(default = "default_min_iterations")]
    pub iteration: u32,
    /// Minimum iterations before completion is allowed.
    #[serde(default = "default_min_iterations", alias = "min_iterations")]
    pub min_iterations: u32,
    /// Maximum iterations before stopping. A value of `0` means unlimited.
    #[serde(default, alias = "max_iterations")]
    pub max_iterations: u32,
    /// Full loop completion promise.
    #[serde(default = "default_completion_promise", alias = "completion_promise")]
    pub completion_promise: String,
    /// Optional abort signal for early exit.
    #[serde(default, alias = "abort_promise")]
    pub abort_promise: Option<String>,
    /// Whether tasks mode is enabled.
    #[serde(default, alias = "tasks_mode")]
    pub tasks_mode: bool,
    /// Per-task completion promise.
    #[serde(default = "default_task_promise", alias = "task_promise")]
    pub task_promise: String,
    /// User task prompt.
    #[serde(default)]
    pub prompt: String,
    /// Optional prompt template path.
    #[serde(default, alias = "prompt_template")]
    pub prompt_template: Option<String>,
    /// RFC3339 timestamp for when the loop started.
    #[serde(default, alias = "started_at")]
    pub started_at: Option<String>,
    /// Selected model name.
    #[serde(default)]
    pub model: String,
    /// Selected agent identifier.
    #[serde(default)]
    pub agent: String,
    /// Optional agent/model rotation list.
    #[serde(default)]
    pub rotation: Option<Vec<String>>,
    /// Current position inside `rotation`.
    #[serde(default, alias = "rotation_index")]
    pub rotation_index: Option<usize>,
}

impl Default for RalphState {
    fn default() -> Self {
        Self {
            active: false,
            iteration: 1,
            min_iterations: default_min_iterations(),
            max_iterations: 0,
            completion_promise: default_completion_promise(),
            abort_promise: None,
            tasks_mode: false,
            task_promise: default_task_promise(),
            prompt: String::new(),
            prompt_template: None,
            started_at: None,
            model: String::new(),
            agent: String::new(),
            rotation: None,
            rotation_index: None,
        }
    }
}

/// Records a single loop attempt for later status reporting.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct IterationHistory {
    /// Iteration number.
    #[serde(default)]
    pub iteration: u32,
    /// RFC3339 timestamp for iteration start.
    #[serde(default, alias = "started_at")]
    pub started_at: String,
    /// RFC3339 timestamp for iteration end.
    #[serde(default, alias = "ended_at")]
    pub ended_at: String,
    /// Duration in milliseconds.
    #[serde(default, alias = "duration_ms")]
    pub duration_ms: u64,
    /// Chosen agent identifier.
    #[serde(default)]
    pub agent: String,
    /// Optional model name.
    #[serde(default)]
    pub model: String,
    /// Count of tool calls grouped by tool name.
    #[serde(default, alias = "tools_used")]
    pub tools_used: BTreeMap<String, u32>,
    /// Files modified during the iteration.
    #[serde(default, alias = "files_modified")]
    pub files_modified: Vec<String>,
    /// Process exit code.
    #[serde(default, alias = "exit_code")]
    pub exit_code: i32,
    /// Whether the completion promise was detected.
    #[serde(default, alias = "completion_detected")]
    pub completion_detected: bool,
    /// Important error lines captured from output.
    #[serde(default)]
    pub errors: Vec<String>,
}

/// Tracks repeated loop failures and lack of progress.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct StruggleIndicators {
    /// Repeated error lines and their occurrence counts.
    #[serde(default, alias = "repeated_errors")]
    pub repeated_errors: BTreeMap<String, u32>,
    /// Consecutive iterations with no detected file changes.
    #[serde(default, alias = "no_progress_iterations")]
    pub no_progress_iterations: u32,
    /// Iterations considered suspiciously short.
    #[serde(default, alias = "short_iterations")]
    pub short_iterations: u32,
}

/// History persisted for `ralph-rs --status` and later analysis.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct RalphHistory {
    /// Individual iteration records in execution order.
    #[serde(default)]
    pub iterations: Vec<IterationHistory>,
    /// Aggregate runtime in milliseconds.
    #[serde(default, alias = "total_duration_ms")]
    pub total_duration_ms: u64,
    /// High-level loop struggle signals.
    #[serde(default, alias = "struggle_indicators")]
    pub struggle_indicators: StruggleIndicators,
}

/// Queue item stored in `ralph-questions.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct PendingQuestion {
    /// Pending question text.
    #[serde(default)]
    pub question: String,
    /// RFC3339 timestamp for when the question was recorded.
    #[serde(default)]
    pub timestamp: String,
}

#[cfg(test)]
mod tests {
    use super::{IterationHistory, PendingQuestion, RalphHistory, RalphState, StruggleIndicators};
    use serde_json::json;
    use std::collections::BTreeMap;

    #[test]
    fn serializes_state_using_typescript_field_names() {
        let state = RalphState {
            active: true,
            iteration: 3,
            min_iterations: 2,
            max_iterations: 10,
            completion_promise: "COMPLETE".to_string(),
            abort_promise: Some("ABORT".to_string()),
            tasks_mode: true,
            task_promise: "READY_FOR_NEXT_TASK".to_string(),
            prompt: "Port status".to_string(),
            prompt_template: Some("/tmp/template.md".to_string()),
            started_at: Some("2026-03-17T07:45:18.155Z".to_string()),
            model: "gpt-5.4".to_string(),
            agent: "opencode".to_string(),
            rotation: Some(vec!["opencode:gpt-5.4".to_string()]),
            rotation_index: Some(0),
        };

        let value = serde_json::to_value(state).expect("state should serialize");
        assert_eq!(value["minIterations"], 2);
        assert_eq!(value["completionPromise"], "COMPLETE");
        assert_eq!(value["promptTemplate"], "/tmp/template.md");
        assert_eq!(value["rotationIndex"], 0);
        assert!(value.get("min_iterations").is_none());
    }

    #[test]
    fn deserializes_state_from_legacy_snake_case_fields() {
        let value = json!({
            "active": true,
            "iteration": 4,
            "min_iterations": 2,
            "max_iterations": 50,
            "completion_promise": "COMPLETE",
            "task_promise": "READY_FOR_NEXT_TASK",
            "tasks_mode": true,
            "prompt": "Rewrite the loop",
            "started_at": "2026-03-17T07:45:18.155Z"
        });

        let state: RalphState = serde_json::from_value(value).expect("state should deserialize");
        assert_eq!(state.min_iterations, 2);
        assert_eq!(state.max_iterations, 50);
        assert_eq!(state.completion_promise, "COMPLETE");
        assert!(state.tasks_mode);
        assert_eq!(
            state.started_at.as_deref(),
            Some("2026-03-17T07:45:18.155Z")
        );
    }

    #[test]
    fn round_trips_history_and_pending_questions() {
        let history = RalphHistory {
            iterations: vec![IterationHistory {
                iteration: 1,
                started_at: "2026-03-17T07:45:18.179Z".to_string(),
                ended_at: "2026-03-17T07:48:23.073Z".to_string(),
                duration_ms: 184_884,
                agent: "opencode".to_string(),
                model: "".to_string(),
                tools_used: BTreeMap::from([("bash".to_string(), 2)]),
                files_modified: vec!["src/state/model.rs".to_string()],
                exit_code: 0,
                completion_detected: false,
                errors: vec!["example error".to_string()],
            }],
            total_duration_ms: 184_884,
            struggle_indicators: StruggleIndicators {
                repeated_errors: BTreeMap::from([("example error".to_string(), 1)]),
                no_progress_iterations: 0,
                short_iterations: 0,
            },
        };
        let question = PendingQuestion {
            question: "Should I proceed?".to_string(),
            timestamp: "2026-03-17T07:50:00.000Z".to_string(),
        };

        let history_value = serde_json::to_value(&history).expect("history should serialize");
        let question_value = serde_json::to_value(&question).expect("question should serialize");

        assert_eq!(history_value["totalDurationMs"], 184_884);
        assert_eq!(history_value["iterations"][0]["toolsUsed"]["bash"], 2);
        assert_eq!(question_value["question"], "Should I proceed?");

        let decoded_history: RalphHistory =
            serde_json::from_value(history_value).expect("history should deserialize");
        let decoded_question: PendingQuestion =
            serde_json::from_value(question_value).expect("question should deserialize");

        assert_eq!(decoded_history, history);
        assert_eq!(decoded_question, question);
    }
}
