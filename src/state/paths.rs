//! Standard locations for Ralph runtime files.

use anyhow::Result;
use std::fs;
use std::path::PathBuf;

/// Collection of well-known paths under `.ralph/`.
#[derive(Debug, Clone)]
pub struct RalphPaths {
    /// Root `.ralph/` directory.
    pub root: PathBuf,
    /// Loop state file.
    pub state: PathBuf,
    /// Iteration history file.
    pub history: PathBuf,
    /// Pending context file.
    pub context: PathBuf,
    /// Task checklist file.
    pub tasks: PathBuf,
    /// Serialized question queue file.
    pub questions: PathBuf,
    /// Temporary OpenCode config generated inside `.ralph/`.
    pub opencode_config: PathBuf,
}

impl RalphPaths {
    /// Builds paths relative to a project root.
    pub fn from_project_root(project_root: PathBuf) -> Self {
        let root = project_root.join(".ralph");
        Self {
            state: root.join("ralph-loop.state.json"),
            history: root.join("ralph-history.json"),
            context: root.join("ralph-context.md"),
            tasks: root.join("ralph-tasks.md"),
            questions: root.join("ralph-questions.json"),
            opencode_config: root.join("ralph-opencode.config.json"),
            root,
        }
    }

    /// Builds paths relative to the current working directory.
    pub fn from_current_dir() -> Result<Self> {
        Ok(Self::from_project_root(std::env::current_dir()?))
    }

    /// Creates the `.ralph` directory when it does not already exist.
    pub fn ensure_root_dir(&self) -> Result<()> {
        fs::create_dir_all(&self.root)?;
        Ok(())
    }
}
