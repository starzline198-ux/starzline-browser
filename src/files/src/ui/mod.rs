//! The window. The drawing, menus, text boxes and screen reader support are Starzline Browser's own files, used as they are.
macro_rules! shared { ($($n:ident $f:literal)*) => { $(#[allow(dead_code)] #[path = $f] pub mod $n;)* } }
shared! { clock "../../../rust/src/ui/clock.rs" dialogs "../../../rust/src/ui/dialogs.rs" gfx "../../../rust/src/ui/gfx.rs" input "../../../rust/src/ui/input.rs" menus "../../../rust/src/ui/menus.rs" popup "../../../rust/src/ui/popup.rs" surface "../../../rust/src/ui/surface.rs" theme "../../../rust/src/ui/theme.rs" uia "../../../rust/src/ui/uia.rs" }
pub mod icondata;
pub mod pane;
pub mod side;
pub mod tab;
pub mod window;
