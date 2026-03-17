//! Helpers that load prompt inputs from the filesystem.

use anyhow::{Result, anyhow, bail};
use std::fs;
use std::path::{Path, PathBuf};

use crate::cli::args::Cli;
use crate::state::paths::RalphPaths;

/// Resolved prompt text plus the file it came from, when applicable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedPrompt {
    /// Prompt contents passed into the loop.
    pub contents: String,
    /// Source file used to populate `contents`.
    pub source: Option<PathBuf>,
}

/// Ensures the `.ralph` directory exists before command handlers use it.
pub fn ensure_project_files() -> Result<()> {
    RalphPaths::from_current_dir()?.ensure_root_dir()
}

/// Loads prompt text from CLI input, matching the TypeScript reference behavior.
pub fn load_prompt(cli: &Cli) -> Result<Option<LoadedPrompt>> {
    if let Some(path) = &cli.prompt_file {
        return Ok(Some(LoadedPrompt {
            contents: read_prompt_file(path)?,
            source: Some(path.clone()),
        }));
    }

    let Some(prompt) = cli.prompt.as_ref() else {
        return Ok(None);
    };

    let prompt_path = Path::new(prompt);
    if prompt_path.exists() {
        return Ok(Some(LoadedPrompt {
            contents: read_prompt_file(prompt_path)?,
            source: Some(prompt_path.to_path_buf()),
        }));
    }

    Ok(Some(LoadedPrompt {
        contents: prompt.clone(),
        source: None,
    }))
}

/// Reads a prompt file, ensuring it exists, is a file, and is not blank.
pub fn read_prompt_file(path: impl AsRef<Path>) -> Result<String> {
    let path = path.as_ref();
    if !path.exists() {
        bail!("Unable to stat prompt file: {}", path.display());
    }

    let metadata = fs::metadata(path)
        .map_err(|_| anyhow!("Unable to stat prompt file: {}", path.display()))?;
    if !metadata.is_file() {
        bail!("Prompt path is not a file: {}", path.display());
    }

    let contents = fs::read_to_string(path)
        .map_err(|_| anyhow!("Unable to read prompt file: {}", path.display()))?;
    if contents.trim().is_empty() {
        bail!("Prompt file is empty: {}", path.display());
    }

    Ok(contents)
}

#[cfg(test)]
mod tests {
    use super::{LoadedPrompt, load_prompt, read_prompt_file};
    use crate::cli::args::Cli;
    use tempfile::tempdir;

    #[test]
    fn reads_non_empty_prompt_file() {
        let temp = tempdir().expect("temp dir");
        let path = temp.path().join("prompt.md");
        std::fs::write(&path, "Port the loop\n").expect("write prompt");

        let contents = read_prompt_file(&path).expect("read prompt");
        assert_eq!(contents, "Port the loop\n");
    }

    #[test]
    fn rejects_empty_prompt_file() {
        let temp = tempdir().expect("temp dir");
        let path = temp.path().join("prompt.md");
        std::fs::write(&path, "  \n").expect("write prompt");

        let error = read_prompt_file(&path).expect_err("prompt should be rejected");
        assert!(error.to_string().contains("Prompt file is empty"));
    }

    #[test]
    fn resolves_positional_existing_file_as_prompt_source() {
        let temp = tempdir().expect("temp dir");
        let path = temp.path().join("prompt.md");
        std::fs::write(&path, "Read me\n").expect("write prompt");
        let cli = Cli {
            prompt: Some(path.display().to_string()),
            agent: "opencode".to_string(),
            model: None,
            prompt_file: None,
            prompt_template: None,
            tasks: false,
            max_iterations: None,
            min_iterations: 1,
            completion_promise: "COMPLETE".to_string(),
            abort_promise: None,
            task_promise: "READY_FOR_NEXT_TASK".to_string(),
            status: false,
            add_context: None,
            clear_context: false,
            list_tasks: false,
            add_task: None,
            remove_task: None,
            no_stream: false,
            verbose_tools: false,
            questions: true,
            no_questions: false,
            no_commit: false,
        };

        let loaded = load_prompt(&cli).expect("load prompt");
        assert_eq!(
            loaded,
            Some(LoadedPrompt {
                contents: "Read me\n".to_string(),
                source: Some(path),
            })
        );
    }
}
