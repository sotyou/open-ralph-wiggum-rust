//! Custom template rendering support.

use anyhow::{Result, anyhow, bail};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use crate::state::model::RalphState;
use crate::state::paths::RalphPaths;

/// Renders `{{key}}` placeholders with provided string values.
pub fn render_template(template: &str, values: &BTreeMap<&str, String>) -> String {
    let mut rendered = template.to_owned();
    for (key, value) in values {
        let token = format!("{{{{{key}}}}}");
        rendered = rendered.replace(&token, value);
    }
    rendered
}

/// Loads a custom prompt template file and renders it with loop-state values.
pub fn load_custom_prompt_template(
    template_path: impl AsRef<Path>,
    state: &RalphState,
    project_root: impl AsRef<Path>,
) -> Result<String> {
    let template_path = template_path.as_ref();
    if !template_path.exists() {
        bail!("Prompt template not found: {}", template_path.display());
    }

    let template = fs::read_to_string(template_path)
        .map_err(|_| anyhow!("Error reading prompt template: {}", template_path.display()))?;

    let paths = RalphPaths::from_project_root(project_root.as_ref().to_path_buf());
    let context = read_optional_text(&paths.context)?;
    let tasks = if state.tasks_mode {
        read_optional_text(&paths.tasks)?
    } else {
        String::new()
    };

    Ok(render_custom_template(state, &context, &tasks, &template))
}

/// Renders a template string with the same variables supported by the TypeScript CLI.
pub fn render_custom_template(
    state: &RalphState,
    context: &str,
    tasks: &str,
    template: &str,
) -> String {
    let mut values = BTreeMap::new();
    values.insert("iteration", state.iteration.to_string());
    values.insert(
        "max_iterations",
        if state.max_iterations > 0 {
            state.max_iterations.to_string()
        } else {
            "unlimited".to_string()
        },
    );
    values.insert("min_iterations", state.min_iterations.to_string());
    values.insert("prompt", state.prompt.clone());
    values.insert("completion_promise", state.completion_promise.clone());
    values.insert(
        "abort_promise",
        state.abort_promise.clone().unwrap_or_default(),
    );
    values.insert("task_promise", state.task_promise.clone());
    values.insert("context", context.to_string());
    values.insert("tasks", tasks.to_string());
    render_template(template, &values)
}

fn read_optional_text(path: &Path) -> Result<String> {
    if !path.exists() {
        return Ok(String::new());
    }

    fs::read_to_string(path).map_err(|_| anyhow!("Unable to read {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::{load_custom_prompt_template, render_custom_template, render_template};
    use crate::state::model::RalphState;
    use tempfile::tempdir;

    #[test]
    fn replaces_plain_tokens() {
        let rendered = render_template(
            "Hello {{name}} from {{place}}",
            &std::collections::BTreeMap::from([
                ("name", "Ralph".to_string()),
                ("place", "Rust".to_string()),
            ]),
        );

        assert_eq!(rendered, "Hello Ralph from Rust");
    }

    #[test]
    fn renders_custom_template_values_like_typescript() {
        let state = RalphState {
            iteration: 3,
            max_iterations: 0,
            min_iterations: 2,
            prompt: "Port prompt handling".to_string(),
            completion_promise: "COMPLETE".to_string(),
            abort_promise: Some("ABORT".to_string()),
            task_promise: "READY_FOR_NEXT_TASK".to_string(),
            ..RalphState::default()
        };

        let rendered = render_custom_template(
            &state,
            "extra notes",
            "- [ ] task one",
            concat!(
                "{{iteration}}/{{max_iterations}}/{{min_iterations}}\n",
                "{{prompt}}\n{{completion_promise}}\n{{abort_promise}}\n",
                "{{task_promise}}\n{{context}}\n{{tasks}}"
            ),
        );

        assert_eq!(
            rendered,
            concat!(
                "3/unlimited/2\n",
                "Port prompt handling\nCOMPLETE\nABORT\n",
                "READY_FOR_NEXT_TASK\nextra notes\n- [ ] task one"
            )
        );
    }

    #[test]
    fn loads_context_and_tasks_files_for_template_rendering() {
        let temp = tempdir().expect("temp dir");
        let ralph_dir = temp.path().join(".ralph");
        std::fs::create_dir_all(&ralph_dir).expect("create .ralph");
        std::fs::write(ralph_dir.join("ralph-context.md"), "Context from disk\n")
            .expect("write context");
        std::fs::write(
            ralph_dir.join("ralph-tasks.md"),
            "# Ralph Tasks\n\n- [/] Current\n",
        )
        .expect("write tasks");

        let template_path = temp.path().join("custom-template.md");
        std::fs::write(&template_path, "{{prompt}}\n{{context}}{{tasks}}").expect("write template");

        let state = RalphState {
            prompt: "Render from template".to_string(),
            tasks_mode: true,
            ..RalphState::default()
        };

        let rendered = load_custom_prompt_template(&template_path, &state, temp.path())
            .expect("load custom template");

        assert_eq!(
            rendered,
            "Render from template\nContext from disk\n# Ralph Tasks\n\n- [/] Current\n"
        );
    }
}
