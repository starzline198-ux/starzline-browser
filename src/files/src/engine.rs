//! What the shared drawing code expects to find here: the typeface.
pub mod pages {
    pub fn file(name: &str) -> Option<&'static [u8]> {
        match name { "/figtree-400.ttf" => Some(include_bytes!("../../web/static/fonts/figtree-400.ttf")), "/figtree-600.ttf" => Some(include_bytes!("../../web/static/fonts/figtree-600.ttf")), _ => None }
    }
}
