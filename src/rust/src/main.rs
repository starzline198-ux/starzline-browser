//! Starzline Browser. A Windows program that draws its own window and shows pages with WebView2 (Chromium).
#![windows_subsystem = "windows"]
mod ai;
mod app;
mod core;
mod engine;
mod events;
mod exec;
mod http;
mod import;
mod memory;
#[cfg(test)]
mod tests;
mod ui;
mod update;

fn main() { std::process::exit(app::main()) }
