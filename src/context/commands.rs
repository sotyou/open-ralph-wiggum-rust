//! CLI handlers for pending loop context management.

use anyhow::{Result, bail};
use chrono::{SecondsFormat, Utc};
use std::path::Path;

use crate::state::store::RalphStore;

const CONTEXT_HEADER: &str = "# Ralph Loop Context\n";

/// Appends a timestamped context note for the next Ralph iteration.
pub fn add_context(project_root: impl AsRef<Path>, text: &str) -> Result<String> {
    let store = RalphStore::new(project_root);
    let text = text.trim();
    if text.is_empty() {
        bail!("Error: --add-context requires a text argument");
    }

    let timestamp = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
    let new_entry = format!("\n## Context added at {timestamp}\n{text}\n");
    let updated = match store.load_context()? {
        Some(existing) => format!("{existing}{new_entry}"),
        None => format!("{CONTEXT_HEADER}{new_entry}"),
    };
    store.save_context(&updated)?;

    let mut lines = vec![
        "✅ Context added for next iteration".to_string(),
        format!("   File: {}", store.paths().context.display()),
    ];
    if let Some(state) = store.load_state()? {
        if state.active {
            lines.push(format!(
                "   Will be picked up in iteration {}",
                state.iteration + 1
            ));
        } else {
            lines.push("   Will be used when loop starts".to_string());
        }
    } else {
        lines.push("   Will be used when loop starts".to_string());
    }

    Ok(lines.join("\n"))
}

/// Clears any pending context file created for later iterations.
pub fn clear_context(project_root: impl AsRef<Path>) -> Result<String> {
    let store = RalphStore::new(project_root);
    if store.clear_context()? {
        Ok("✅ Context cleared".to_string())
    } else {
        Ok("ℹ️  No pending context to clear".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::{add_context, clear_context};
    use crate::state::model::RalphState;
    use crate::state::store::RalphStore;
    use tempfile::tempdir;

    #[test]
    fn add_context_creates_header_and_timestamped_entry() {
        let temp = tempdir().expect("temp dir");

        let output = add_context(temp.path(), "Focus on status first").expect("add context");
        let contents = std::fs::read_to_string(temp.path().join(".ralph/ralph-context.md"))
            .expect("read context");

        assert!(output.contains("Context added for next iteration"));
        assert!(contents.starts_with("# Ralph Loop Context\n\n## Context added at "));
        assert!(contents.contains("Focus on status first\n"));
    }

    #[test]
    fn add_context_reports_next_iteration_for_active_loop() {
        let temp = tempdir().expect("temp dir");
        let store = RalphStore::new(temp.path());
        store
            .save_state(&RalphState {
                active: true,
                iteration: 3,
                ..RalphState::default()
            })
            .expect("save state");

        let output = add_context(temp.path(), "Focus on status first").expect("add context");

        assert!(output.contains("Will be picked up in iteration 4"));
    }

    #[test]
    fn clear_context_reports_missing_file_without_error() {
        let temp = tempdir().expect("temp dir");

        let output = clear_context(temp.path()).expect("clear context");

        assert_eq!(output, "ℹ️  No pending context to clear");
    }
}
