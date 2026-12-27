//! Starzline Browser's icons, and a few more from the same set (Lucide, ISC licence) that only a file explorer needs.
#[path = "../../../rust/src/ui/icondata.rs"]
mod browser;
use std::sync::LazyLock;
const MORE: &[(&str, &str)] = &[
    ("hard-drive", "M22 12 H2 M5.45 5.11 L2 12 v6 a2 2 0 0 0 2 2 h16 a2 2 0 0 0 2 -2 v-6 l-3.45 -6.89 A2 2 0 0 0 16.76 4 H7.24 a2 2 0 0 0 -1.79 1.11 Z M6 16 h0.01 M10 16 h0.01"),
    ("music", "M9 18 V5 l12 -2 v13 M3 18 a3 3 0 1 0 6 0 a3 3 0 1 0 -6 0 Z M15 16 a3 3 0 1 0 6 0 a3 3 0 1 0 -6 0 Z"),
    ("layout-grid", "M4 3 h5 a1 1 0 0 1 1 1 v5 a1 1 0 0 1 -1 1 h-5 a1 1 0 0 1 -1 -1 v-5 a1 1 0 0 1 1 -1 Z M15 3 h5 a1 1 0 0 1 1 1 v5 a1 1 0 0 1 -1 1 h-5 a1 1 0 0 1 -1 -1 v-5 a1 1 0 0 1 1 -1 Z M15 14 h5 a1 1 0 0 1 1 1 v5 a1 1 0 0 1 -1 1 h-5 a1 1 0 0 1 -1 -1 v-5 a1 1 0 0 1 1 -1 Z M4 14 h5 a1 1 0 0 1 1 1 v5 a1 1 0 0 1 -1 1 h-5 a1 1 0 0 1 -1 -1 v-5 a1 1 0 0 1 1 -1 Z"),
    ("scissors", "M3 6 a3 3 0 1 0 6 0 a3 3 0 1 0 -6 0 Z M8.12 8.12 L12 12 M20 4 L8.12 15.88 M3 18 a3 3 0 1 0 6 0 a3 3 0 1 0 -6 0 Z M14.8 14.8 L20 20"),
    ("undo", "M3 7 v6 h6 M21 17 a9 9 0 0 0 -9 -9 a9 9 0 0 0 -6 2.3 L3 13"),
    ("chevron-up", "M18 15 l-6 -6 l-6 6"), ("terminal", "M4 17 l6 -6 l-6 -6 M12 19 h8"),
];
pub static PATHS: LazyLock<Vec<(&'static str, &'static str)>> = LazyLock::new(|| browser::PATHS.iter().chain(MORE).copied().collect());
