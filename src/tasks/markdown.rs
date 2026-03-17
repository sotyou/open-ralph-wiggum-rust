//! Markdown task parsing helpers.

/// Parsed checkbox state for a task line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskStatus {
    /// The task is not started yet.
    Todo,
    /// The task is the current in-progress item.
    InProgress,
    /// The task is complete.
    Complete,
}

impl TaskStatus {
    fn from_marker(marker: char) -> Option<Self> {
        match marker {
            ' ' => Some(Self::Todo),
            '/' => Some(Self::InProgress),
            'x' | 'X' => Some(Self::Complete),
            _ => None,
        }
    }

    /// Returns the status icon used by the TypeScript CLI.
    pub fn icon(self) -> &'static str {
        match self {
            Self::Todo => "⏸️",
            Self::InProgress => "🔄",
            Self::Complete => "✅",
        }
    }
}

/// One parsed task line with any direct subtasks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskItem {
    /// Task text without the markdown checkbox prefix.
    pub text: String,
    /// Parsed checkbox status.
    pub status: TaskStatus,
    /// Direct nested checkbox items.
    pub subtasks: Vec<TaskItem>,
}

/// Returns true when all markdown checkbox tasks are complete.
pub fn tasks_markdown_all_complete(tasks_markdown: &str) -> bool {
    let mut saw_task = false;

    for line in tasks_markdown.lines() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("- [") {
            // Match the TypeScript helper by treating any markdown checkbox line as a task.
            saw_task = true;
            let done = rest.starts_with('x') || rest.starts_with('X');
            if !done {
                return false;
            }
        }
    }

    saw_task
}

/// Parses top-level markdown tasks and one level of indented subtasks.
pub fn parse_tasks(tasks_markdown: &str) -> Vec<TaskItem> {
    let mut tasks = Vec::new();
    let mut current_task: Option<TaskItem> = None;

    for line in tasks_markdown.lines() {
        if let Some(task) = parse_checkbox_line(line, false) {
            if let Some(previous) = current_task.replace(task) {
                tasks.push(previous);
            }
            continue;
        }

        if let Some(subtask) = parse_checkbox_line(line, true)
            && let Some(task) = current_task.as_mut()
        {
            task.subtasks.push(subtask);
        }
    }

    if let Some(task) = current_task {
        tasks.push(task);
    }

    tasks
}

fn parse_checkbox_line(line: &str, nested: bool) -> Option<TaskItem> {
    let trimmed = if nested {
        if !line.chars().next().is_some_and(char::is_whitespace) {
            return None;
        }
        line.trim_start()
    } else {
        if line.chars().next().is_some_and(char::is_whitespace) {
            return None;
        }
        line
    };

    let rest = trimmed.strip_prefix("- [")?;
    let marker = rest.chars().next()?;
    let status = TaskStatus::from_marker(marker)?;
    let text = rest.strip_prefix(marker)?.strip_prefix("] ")?.trim();

    Some(TaskItem {
        text: text.to_string(),
        status,
        subtasks: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::{TaskStatus, parse_tasks, tasks_markdown_all_complete};

    #[test]
    fn requires_at_least_one_task() {
        assert!(!tasks_markdown_all_complete(
            "# Ralph Tasks\n\nNo tasks yet."
        ));
    }

    #[test]
    fn returns_false_when_any_task_is_pending_or_in_progress() {
        let markdown = [
            "# Ralph Tasks",
            "- [x] Completed task",
            "- [ ] Pending task",
            "  - [/] Subtask in progress",
        ]
        .join("\n");

        assert!(!tasks_markdown_all_complete(&markdown));
    }

    #[test]
    fn returns_true_only_when_all_tasks_are_complete() {
        let markdown = [
            "# Ralph Tasks",
            "- [x] Task 1",
            "- [X] Task 2",
            "  - [x] Subtask 2.1",
        ]
        .join("\n");

        assert!(tasks_markdown_all_complete(&markdown));
    }

    #[test]
    fn parses_top_level_tasks_and_subtasks() {
        let markdown = [
            "# Ralph Tasks",
            "- [/] Implement status",
            "  - [x] Save history",
            "- [ ] Add docs",
        ]
        .join("\n");

        let tasks = parse_tasks(&markdown);

        assert_eq!(tasks.len(), 2);
        assert_eq!(tasks[0].text, "Implement status");
        assert_eq!(tasks[0].status, TaskStatus::InProgress);
        assert_eq!(tasks[0].subtasks.len(), 1);
        assert_eq!(tasks[0].subtasks[0].status, TaskStatus::Complete);
        assert_eq!(tasks[1].status, TaskStatus::Todo);
    }
}
