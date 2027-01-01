//! Vellum interactive widget gallery & live 4-theme switcher showcase.
//!
//! Run with:
//! `cargo run -p vellum --example gallery`

use vellum::prelude::*;
use vellum::showcase::GalleryApp;

fn main() -> Result<(), AppError> {
    run_desktop(GalleryApp::default_config(), GalleryApp::new())
}
