//! Git-backed snapshotting and per-iteration auto-commit helpers.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

/// Captured file identities for one point in time.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FileSnapshot {
    /// Relative path to the current content hash.
    pub files: BTreeMap<String, String>,
}

/// Captures tracked and dirty files so later comparisons can detect progress.
pub fn capture_file_snapshot(project_root: impl AsRef<Path>) -> FileSnapshot {
    let project_root = project_root.as_ref();
    let Some(status) = run_git_text(project_root, ["status", "--porcelain"]) else {
        return FileSnapshot::default();
    };
    let Some(tracked_files) = run_git_text(project_root, ["ls-files"]) else {
        return FileSnapshot::default();
    };

    let mut all_files = BTreeSet::new();
    for line in status.lines() {
        if let Some(path) = parse_status_path(line) {
            all_files.insert(path);
        }
    }
    for path in tracked_files
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
    {
        all_files.insert(path.to_string());
    }

    let mut files = BTreeMap::new();
    for path in all_files {
        if let Some(hash) = hash_file(project_root, &path) {
            files.insert(path, hash);
        }
    }

    FileSnapshot { files }
}

/// Compares two snapshots and returns new, changed, or deleted files.
pub fn get_modified_files_since_snapshot(
    before: &FileSnapshot,
    after: &FileSnapshot,
) -> Vec<String> {
    let mut changed_files = Vec::new();

    for (path, hash) in &after.files {
        if before.files.get(path) != Some(hash) {
            changed_files.push(path.clone());
        }
    }

    for path in before.files.keys() {
        if !after.files.contains_key(path) {
            changed_files.push(path.clone());
        }
    }

    changed_files
}

/// Stages and commits the current worktree when changes are present.
pub fn auto_commit_changes(project_root: impl AsRef<Path>, iteration: u32) -> bool {
    let project_root = project_root.as_ref();
    let Some(status) = run_git_text(project_root, ["status", "--porcelain"]) else {
        return false;
    };
    if status.trim().is_empty() {
        return false;
    }

    if !run_git_success(project_root, ["add", "-A"]) {
        return false;
    }

    run_git_success(
        project_root,
        [
            "commit",
            "-m",
            &format!("Ralph iteration {iteration}: work in progress"),
        ],
    )
}

fn parse_status_path(line: &str) -> Option<String> {
    let trimmed = line.trim_end();
    if trimmed.len() < 4 {
        return None;
    }

    let raw_path = trimmed[3..].trim();
    if raw_path.is_empty() {
        return None;
    }

    let path = raw_path.split(" -> ").last().unwrap_or(raw_path).trim();
    if path.is_empty() {
        None
    } else {
        Some(path.to_string())
    }
}

fn hash_file(project_root: &Path, path: &str) -> Option<String> {
    let output = Command::new("git")
        .arg("hash-object")
        .arg(path)
        .current_dir(project_root)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }

    let hash = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if hash.is_empty() { None } else { Some(hash) }
}

fn run_git_text<const N: usize>(project_root: &Path, args: [&str; N]) -> Option<String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(project_root)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }

    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn run_git_success<const N: usize>(project_root: &Path, args: [&str; N]) -> bool {
    Command::new("git")
        .args(args)
        .current_dir(project_root)
        .output()
        .is_ok_and(|output| output.status.success())
}

#[cfg(test)]
mod tests {
    use super::{
        auto_commit_changes, capture_file_snapshot, get_modified_files_since_snapshot,
        parse_status_path,
    };
    use std::fs;
    use std::path::Path;
    use std::process::Command;
    use tempfile::tempdir;

    #[test]
    fn parses_status_lines_for_plain_and_renamed_paths() {
        assert_eq!(
            parse_status_path(" M src/lib.rs"),
            Some("src/lib.rs".to_string())
        );
        assert_eq!(
            parse_status_path("R  src/old.rs -> src/new.rs"),
            Some("src/new.rs".to_string())
        );
        assert_eq!(parse_status_path(""), None);
    }

    #[test]
    fn detects_modified_files_between_snapshots() {
        let temp = tempdir().expect("temp dir");
        init_repo(temp.path());
        fs::write(temp.path().join("note.txt"), "before\n").expect("write file");
        git(temp.path(), &["add", "."]);
        git_commit(temp.path(), "initial");

        let before = capture_file_snapshot(temp.path());
        fs::write(temp.path().join("note.txt"), "after\n").expect("rewrite file");
        fs::write(temp.path().join("new.txt"), "created\n").expect("write new file");

        let after = capture_file_snapshot(temp.path());
        let changed = get_modified_files_since_snapshot(&before, &after);

        assert_eq!(changed, vec!["new.txt".to_string(), "note.txt".to_string()]);
    }

    #[test]
    fn auto_commit_creates_iteration_commit_when_changes_exist() {
        let temp = tempdir().expect("temp dir");
        init_repo(temp.path());
        fs::write(temp.path().join("note.txt"), "before\n").expect("write file");
        git(temp.path(), &["add", "."]);
        git_commit(temp.path(), "initial");

        fs::write(temp.path().join("note.txt"), "after\n").expect("rewrite file");

        assert!(auto_commit_changes(temp.path(), 3));

        let message = git_output(temp.path(), &["log", "-1", "--pretty=%s"]);
        assert_eq!(message.trim(), "Ralph iteration 3: work in progress");
    }

    fn init_repo(path: &Path) {
        git(path, &["init"]);
        git(path, &["config", "user.name", "Test"]);
        git(path, &["config", "user.email", "test@example.invalid"]);
    }

    fn git_commit(path: &Path, message: &str) {
        let status = Command::new("git")
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "commit",
                "-m",
                message,
            ])
            .current_dir(path)
            .status()
            .expect("run git commit");
        assert!(status.success(), "git commit should succeed");
    }

    fn git(path: &Path, args: &[&str]) {
        let status = Command::new("git")
            .args(args)
            .current_dir(path)
            .status()
            .expect("run git command");
        assert!(status.success(), "git command should succeed");
    }

    fn git_output(path: &Path, args: &[&str]) -> String {
        let output = Command::new("git")
            .args(args)
            .current_dir(path)
            .output()
            .expect("run git command");
        assert!(output.status.success(), "git command should succeed");
        String::from_utf8(output.stdout).expect("utf8 output")
    }
}
