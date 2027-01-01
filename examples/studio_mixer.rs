//! Vellum compact DAW audio mixer showcase with a live custom WGSL stereo
//! spectrum analyzer & oscilloscope pass interleaved in painter's Z-order.
//!
//! Run with:
//! `cargo run -p vellum --example studio_mixer`

use vellum::prelude::*;
use vellum::showcase::StudioMixerApp;

fn main() -> Result<(), AppError> {
    run_desktop(StudioMixerApp::default_config(), StudioMixerApp::new())
}
