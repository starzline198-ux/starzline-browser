//! Starzline Files. A file explorer that draws its own window with the same code as Starzline Browser.
//!
//! It never changes a file by itself: every copy, move, rename and delete goes through `ops`, which asks Windows to do it.
#![windows_subsystem = "windows"]
mod app;
mod clip;
mod core;
mod default;
mod drop;
mod engine;
mod events;
#[allow(dead_code)]
#[path = "../../rust/src/exec.rs"]
mod exec;
mod icons;
mod list;
mod ops;
mod places;
mod search;
mod shell;
#[cfg(test)]
mod tests;
mod ui;
mod watch;

fn main() { std::process::exit(app::main()) }
