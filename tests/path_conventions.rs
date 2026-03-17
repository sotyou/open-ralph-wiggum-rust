use std::path::PathBuf;

use open_ralph_wiggum_rust::state::paths::RalphPaths;
use tempfile::tempdir;

#[test]
fn uses_expected_ralph_file_names() {
    let paths = RalphPaths::from_project_root(PathBuf::from("/tmp/project"));

    assert_eq!(paths.root, PathBuf::from("/tmp/project/.ralph"));
    assert_eq!(
        paths.state,
        PathBuf::from("/tmp/project/.ralph/ralph-loop.state.json")
    );
    assert_eq!(
        paths.history,
        PathBuf::from("/tmp/project/.ralph/ralph-history.json")
    );
    assert_eq!(
        paths.context,
        PathBuf::from("/tmp/project/.ralph/ralph-context.md")
    );
    assert_eq!(
        paths.tasks,
        PathBuf::from("/tmp/project/.ralph/ralph-tasks.md")
    );
    assert_eq!(
        paths.questions,
        PathBuf::from("/tmp/project/.ralph/ralph-questions.json")
    );
    assert_eq!(
        paths.opencode_config,
        PathBuf::from("/tmp/project/.ralph/ralph-opencode.config.json")
    );
}

#[test]
fn ensure_root_dir_creates_dot_ralph_directory() {
    let temp = tempdir().expect("temp dir");
    let paths = RalphPaths::from_project_root(temp.path().to_path_buf());

    paths.ensure_root_dir().expect("should create .ralph dir");

    assert!(temp.path().join(".ralph").is_dir());
}
