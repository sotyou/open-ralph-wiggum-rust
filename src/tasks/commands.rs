//! CLI handlers for task checklist management.

use anyhow::{Result, bail};
use std::fs;
use std::path::Path;

use crate::state::store::RalphStore;

const TASKS_HEADER: &str = "# Ralph Tasks\n\n";

/// Returns the current task markdown or a helper message when no file exists.
pub fn list_tasks(project_root: impl AsRef<Path>) -> Result<String> {
    let store = RalphStore::new(project_root);
    let tasks_path = &store.paths().tasks;

    if !tasks_path.exists() {
        return Ok("No tasks file found. Use --add-task to create your first task.".to_string());
    }

    Ok(fs::read_to_string(tasks_path)?)
}

/// Appends a new unchecked top-level task to `.ralph/ralph-tasks.md`.
pub fn add_task(project_root: impl AsRef<Path>, description: &str) -> Result<String> {
    let store = RalphStore::new(project_root);
    let tasks_path = store.paths().tasks.clone();
    let description = description.trim();
    if description.is_empty() {
        bail!("Error: --add-task requires a description");
    }

    store.ensure_root_dir()?;
    let existing = if tasks_path.exists() {
        fs::read_to_string(&tasks_path)?
    } else {
        TASKS_HEADER.to_string()
    };

    let updated = format!("{}\n- [ ] {}\n", existing.trim_end(), description);
    fs::write(tasks_path, updated)?;

    Ok(format!("Task added: \"{description}\""))
}

/// Removes a top-level task by one-based index along with its indented content.
pub fn remove_task(project_root: impl AsRef<Path>, index: usize) -> Result<String> {
    let store = RalphStore::new(project_root);
    let tasks_path = store.paths().tasks.clone();
    if index == 0 {
        bail!("Error: --remove-task requires a valid number");
    }
    if !tasks_path.exists() {
        bail!("Error: No tasks file found");
    }

    let tasks_content = fs::read_to_string(&tasks_path)?;
    let task_count = count_top_level_tasks(&tasks_content);
    if index > task_count {
        bail!("Error: Task index {index} is out of range (1-{task_count})");
    }

    let updated = remove_task_lines(&tasks_content, index);
    fs::write(tasks_path, updated)?;

    Ok(format!("Task removed: {index}"))
}

fn count_top_level_tasks(contents: &str) -> usize {
    contents
        .lines()
        .filter(|line| is_top_level_task(line))
        .count()
}

fn is_top_level_task(line: &str) -> bool {
    line.starts_with("- [")
}

fn remove_task_lines(contents: &str, index: usize) -> String {
    let mut kept = Vec::new();
    let mut current_index = 0;
    let mut skipping = false;

    for line in contents.lines() {
        if is_top_level_task(line) {
            current_index += 1;
            skipping = current_index == index;
            if skipping {
                continue;
            }
        }

        // Match the TypeScript behavior by dropping indented subcontent attached
        // to the removed task until the next top-level task appears.
        if skipping
            && !line.trim().is_empty()
            && line.chars().next().is_some_and(char::is_whitespace)
        {
            continue;
        }

        kept.push(line);
    }

    let mut updated = kept.join("\n");
    if contents.ends_with('\n') {
        updated.push('\n');
    }
    updated
}

#[cfg(test)]
mod tests {
    use super::{add_task, list_tasks, remove_task};
    use tempfile::tempdir;

    #[test]
    fn list_tasks_reports_missing_file() {
        let temp = tempdir().expect("temp dir");

        let output = list_tasks(temp.path()).expect("list tasks");
        assert!(output.contains("No tasks file found"));
    }

    #[test]
    fn remove_task_also_drops_indented_subtasks_and_notes() {
        let temp = tempdir().expect("temp dir");

        add_task(temp.path(), "Task one").expect("add first task");
        add_task(temp.path(), "Task two").expect("add second task");

        let tasks_path = temp.path().join(".ralph/ralph-tasks.md");
        std::fs::write(
            &tasks_path,
            "# Ralph Tasks\n\n- [ ] Task one\n  - [ ] Subtask\n  Notes\n- [ ] Task two\n",
        )
        .expect("seed nested tasks");

        remove_task(temp.path(), 1).expect("remove task");

        let contents = std::fs::read_to_string(tasks_path).expect("read tasks");
        assert!(!contents.contains("Task one"));
        assert!(!contents.contains("Subtask"));
        assert!(!contents.contains("Notes"));
        assert!(contents.contains("Task two"));
    }
}
