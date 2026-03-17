//! Filesystem persistence helpers for `.ralph` state.

use anyhow::{Context, Result};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::fs;
use std::path::Path;

use crate::state::model::{PendingQuestion, RalphHistory, RalphState};
use crate::state::paths::RalphPaths;

/// Reads and writes the standard `.ralph` state files for one project root.
#[derive(Debug, Clone)]
pub struct RalphStore {
    paths: RalphPaths,
}

impl RalphStore {
    /// Creates a store rooted at the provided project directory.
    pub fn new(project_root: impl AsRef<Path>) -> Self {
        Self {
            paths: RalphPaths::from_project_root(project_root.as_ref().to_path_buf()),
        }
    }

    /// Creates a store rooted at the current working directory.
    pub fn from_current_dir() -> Result<Self> {
        Ok(Self {
            paths: RalphPaths::from_current_dir()?,
        })
    }

    /// Returns the resolved `.ralph` paths for this store.
    pub fn paths(&self) -> &RalphPaths {
        &self.paths
    }

    /// Ensures the `.ralph` directory exists before writes happen.
    pub fn ensure_root_dir(&self) -> Result<()> {
        self.paths.ensure_root_dir()
    }

    /// Saves the active loop state using the TypeScript-compatible JSON shape.
    pub fn save_state(&self, state: &RalphState) -> Result<()> {
        self.write_json(&self.paths.state, state)
    }

    /// Loads the active loop state when present.
    pub fn load_state(&self) -> Result<Option<RalphState>> {
        self.read_optional_json(&self.paths.state)
    }

    /// Removes the saved loop state if it exists.
    pub fn clear_state(&self) -> Result<()> {
        self.remove_if_exists(&self.paths.state).map(|_| ())
    }

    /// Saves iteration history for later `--status` reporting.
    pub fn save_history(&self, history: &RalphHistory) -> Result<()> {
        self.write_json(&self.paths.history, history)
    }

    /// Loads history, returning an empty structure on missing or malformed data.
    pub fn load_history(&self) -> Result<RalphHistory> {
        Ok(self.read_json_lossy(&self.paths.history))
    }

    /// Removes saved history if it exists.
    pub fn clear_history(&self) -> Result<()> {
        self.remove_if_exists(&self.paths.history).map(|_| ())
    }

    /// Loads the raw pending context markdown when present.
    pub fn load_context(&self) -> Result<Option<String>> {
        self.read_if_exists(&self.paths.context)
    }

    /// Saves the pending context markdown to `.ralph/ralph-context.md`.
    pub fn save_context(&self, contents: &str) -> Result<()> {
        self.write_text(&self.paths.context, contents)
    }

    /// Removes the pending context file and reports whether it existed.
    pub fn clear_context(&self) -> Result<bool> {
        self.remove_if_exists(&self.paths.context)
    }

    /// Saves the full pending question queue.
    pub fn save_pending_questions(&self, questions: &[PendingQuestion]) -> Result<()> {
        self.write_json(&self.paths.questions, questions)
    }

    /// Loads pending questions, returning an empty queue on missing or malformed data.
    pub fn load_pending_questions(&self) -> Result<Vec<PendingQuestion>> {
        Ok(self.read_json_lossy(&self.paths.questions))
    }

    /// Appends a new question to the pending queue.
    pub fn push_pending_question(&self, question: PendingQuestion) -> Result<()> {
        let mut questions = self.load_pending_questions()?;
        questions.push(question);
        self.save_pending_questions(&questions)
    }

    /// Pops the oldest queued question and persists the remaining queue.
    pub fn pop_pending_question(&self) -> Result<Option<PendingQuestion>> {
        let mut questions = self.load_pending_questions()?;
        if questions.is_empty() {
            return Ok(None);
        }

        // The TypeScript reference consumes only the first queued question each time.
        let question = questions.remove(0);
        if questions.is_empty() {
            self.clear_pending_questions()?;
        } else {
            self.save_pending_questions(&questions)?;
        }
        Ok(Some(question))
    }

    /// Removes the question queue file if it exists.
    pub fn clear_pending_questions(&self) -> Result<()> {
        self.remove_if_exists(&self.paths.questions).map(|_| ())
    }

    fn write_json<T>(&self, path: &Path, value: &T) -> Result<()>
    where
        T: Serialize + ?Sized,
    {
        self.ensure_root_dir()?;
        let contents = serde_json::to_string_pretty(value).context("serialize json state")?;
        fs::write(path, format!("{contents}\n"))
            .with_context(|| format!("write {}", path.display()))?;
        Ok(())
    }

    fn write_text(&self, path: &Path, contents: &str) -> Result<()> {
        self.ensure_root_dir()?;
        fs::write(path, contents).with_context(|| format!("write {}", path.display()))?;
        Ok(())
    }

    fn read_optional_json<T>(&self, path: &Path) -> Result<Option<T>>
    where
        T: DeserializeOwned,
    {
        let Some(contents) = self.read_if_exists(path)? else {
            return Ok(None);
        };

        match serde_json::from_str(&contents) {
            Ok(value) => Ok(Some(value)),
            Err(_) => Ok(None),
        }
    }

    fn read_json_lossy<T>(&self, path: &Path) -> T
    where
        T: DeserializeOwned + Default,
    {
        let Ok(Some(contents)) = self.read_if_exists(path) else {
            return T::default();
        };

        serde_json::from_str(&contents).unwrap_or_default()
    }

    fn read_if_exists(&self, path: &Path) -> Result<Option<String>> {
        if !path.exists() {
            return Ok(None);
        }

        let contents =
            fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
        Ok(Some(contents))
    }

    fn remove_if_exists(&self, path: &Path) -> Result<bool> {
        if path.exists() {
            fs::remove_file(path).with_context(|| format!("remove {}", path.display()))?;
            return Ok(true);
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::RalphStore;
    use crate::state::model::{PendingQuestion, RalphState};
    use tempfile::tempdir;

    #[test]
    fn saves_and_loads_state_in_ralph_directory() {
        let temp = tempdir().expect("temp dir");
        let store = RalphStore::new(temp.path());
        let state = RalphState {
            active: true,
            prompt: "Port state handling".to_string(),
            ..RalphState::default()
        };

        store.save_state(&state).expect("save state");

        assert!(temp.path().join(".ralph/ralph-loop.state.json").exists());
        assert_eq!(store.load_state().expect("load state"), Some(state));
    }

    #[test]
    fn returns_empty_history_and_questions_for_missing_or_invalid_files() {
        let temp = tempdir().expect("temp dir");
        let store = RalphStore::new(temp.path());

        assert!(
            store
                .load_history()
                .expect("load history")
                .iterations
                .is_empty()
        );
        assert!(
            store
                .load_pending_questions()
                .expect("load questions")
                .is_empty()
        );

        store.ensure_root_dir().expect("ensure dir");
        std::fs::write(store.paths().history.clone(), "{not json").expect("seed invalid history");
        std::fs::write(store.paths().questions.clone(), "{not json")
            .expect("seed invalid questions");

        assert!(
            store
                .load_history()
                .expect("load history")
                .iterations
                .is_empty()
        );
        assert!(
            store
                .load_pending_questions()
                .expect("load questions")
                .is_empty()
        );
    }

    #[test]
    fn pops_only_the_oldest_pending_question() {
        let temp = tempdir().expect("temp dir");
        let store = RalphStore::new(temp.path());

        store
            .push_pending_question(PendingQuestion {
                question: "first".to_string(),
                timestamp: "2026-03-17T07:45:18.155Z".to_string(),
            })
            .expect("push first");
        store
            .push_pending_question(PendingQuestion {
                question: "second".to_string(),
                timestamp: "2026-03-17T07:46:18.155Z".to_string(),
            })
            .expect("push second");

        let popped = store.pop_pending_question().expect("pop question");
        assert_eq!(popped.expect("question should exist").question, "first");

        let remaining = store
            .load_pending_questions()
            .expect("load remaining questions");
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].question, "second");
    }

    #[test]
    fn saves_loads_and_clears_context_markdown() {
        let temp = tempdir().expect("temp dir");
        let store = RalphStore::new(temp.path());

        store
            .save_context("# Ralph Loop Context\n\n## Context added at 2026-03-17T07:45:18.155Z\nFocus here\n")
            .expect("save context");

        assert!(
            store
                .load_context()
                .expect("load context")
                .expect("context should exist")
                .contains("Focus here")
        );
        assert!(store.clear_context().expect("clear context"));
        assert!(store.load_context().expect("load context").is_none());
        assert!(!store.clear_context().expect("clear missing context"));
    }
}
