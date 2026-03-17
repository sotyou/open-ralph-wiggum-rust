//! Application entry orchestration.
//!
//! This layer routes top-level CLI commands to the right subsystem before the
//! full iterative loop exists.

use anyhow::Result;

use crate::cli::args::Cli;
use crate::context::commands::{add_context, clear_context};
use crate::loop_engine::engine::run_loop;
use crate::output::status::render_status;
use crate::state::store::RalphStore;
use crate::tasks::commands::{add_task, list_tasks, remove_task};

/// Executes the requested CLI action.
pub async fn run(cli: Cli) -> Result<()> {
    if let Some(text) = &cli.add_context {
        println!("{}", add_context(std::env::current_dir()?, text)?);
        return Ok(());
    }

    if cli.clear_context {
        println!("{}", clear_context(std::env::current_dir()?)?);
        return Ok(());
    }

    if cli.list_tasks {
        println!("{}", list_tasks(std::env::current_dir()?)?);
        return Ok(());
    }

    if let Some(description) = &cli.add_task {
        println!("{}", add_task(std::env::current_dir()?, description)?);
        return Ok(());
    }

    if let Some(index) = cli.remove_task {
        println!("{}", remove_task(std::env::current_dir()?, index)?);
        return Ok(());
    }

    if cli.status {
        println!("{}", render_status(std::env::current_dir()?, cli.tasks)?);
        return Ok(());
    }

    let project_root = std::env::current_dir()?;
    let loop_root = project_root.clone();
    let mut loop_task = tokio::spawn(async move { run_loop(loop_root, cli).await });

    tokio::select! {
        result = &mut loop_task => {
            let _ = result??;
        }
        signal = tokio::signal::ctrl_c() => {
            signal?;
            println!("\nGracefully stopping Ralph loop...");
            clear_interrupt_runtime_files(&project_root)?;
            loop_task.abort();
            let _ = loop_task.await;
            println!("Loop cancelled.");
        }
    }

    Ok(())
}

fn clear_interrupt_runtime_files(project_root: &std::path::Path) -> Result<()> {
    let store = RalphStore::new(project_root);
    store.clear_state()?;
    store.clear_pending_questions()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::clear_interrupt_runtime_files;
    use crate::state::model::{PendingQuestion, RalphHistory, RalphState};
    use crate::state::store::RalphStore;
    use tempfile::tempdir;

    #[test]
    fn interrupt_cleanup_clears_state_and_questions_but_keeps_history() {
        let temp = tempdir().expect("temp dir");
        let store = RalphStore::new(temp.path());
        store
            .save_state(&RalphState {
                active: true,
                prompt: "Keep running".to_string(),
                ..RalphState::default()
            })
            .expect("save state");
        store
            .save_history(&RalphHistory::default())
            .expect("save history");
        store
            .push_pending_question(PendingQuestion {
                question: "still there?".to_string(),
                timestamp: "2026-03-17T07:45:18.155Z".to_string(),
            })
            .expect("save question");

        clear_interrupt_runtime_files(temp.path()).expect("cleanup should succeed");

        assert!(!store.paths().state.exists());
        assert!(!store.paths().questions.exists());
        assert!(store.paths().history.exists());
    }
}
