//! Shared error helpers for the CLI.

use anyhow::{Context, Result};

/// Adds file path context to fallible operations that touch the filesystem.
pub fn with_path_context<T>(result: Result<T>, path: &str) -> Result<T> {
    result.with_context(|| format!("operation failed for path: {path}"))
}
