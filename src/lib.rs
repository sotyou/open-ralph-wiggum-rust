//! Crate root for the Rust rewrite scaffold.
//!
//! The code is split into small modules that mirror major CLI responsibilities
//! from the TypeScript reference so features can be ported incrementally
//! without concentrating behavior in `main.rs`.

pub mod agents;
pub mod cli;
pub mod context;
pub mod error;
#[path = "git/mod.rs"]
pub mod git_support;
#[path = "loop/mod.rs"]
pub mod loop_engine;
pub mod output;
pub mod prompt;
pub mod state;
pub mod tasks;
