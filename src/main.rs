//! Binary entrypoint for the Rust rewrite of Ralph Wiggum.
//!
//! The initial scaffold keeps `main` intentionally small so CLI parsing and
//! application startup stay testable from library code.

use anyhow::Result;

use open_ralph_wiggum_rust::cli::args::Cli;
use open_ralph_wiggum_rust::loop_engine::app::run;

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse_args();
    run(cli).await
}
