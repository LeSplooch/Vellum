//! Bundled SIL OFL static `.ttf` fonts compiled straight into the WASM & headless test binaries
//! with zero OS font discovery:
//! - Primary HUD geometric sans (`FontSlot::Sans` & `Serif`): `Oxanium` (400, 500, 600, 700)
//! - Tabular telemetry monospace (`FontSlot::Mono`): `JetBrains Mono` (400, 600)
//!
//! Note: statically instantiated `Oxanium` weights are embedded rather than the variable font so
//! `cosmic-text` resolves crisp Regular/Medium/SemiBold/Bold weights deterministically.

use vellum::prelude::*;

static OXANIUM_400: &[u8] = include_bytes!("../assets/fonts/oxanium-400.ttf");
static OXANIUM_500: &[u8] = include_bytes!("../assets/fonts/oxanium-500.ttf");
static OXANIUM_600: &[u8] = include_bytes!("../assets/fonts/oxanium-600.ttf");
static OXANIUM_700: &[u8] = include_bytes!("../assets/fonts/oxanium-700.ttf");

static JETBRAINS_400: &[u8] = include_bytes!("../assets/fonts/jetbrains-400.ttf");
static JETBRAINS_600: &[u8] = include_bytes!("../assets/fonts/jetbrains-600.ttf");

/// Builds a deterministic, WASM- and headless-ready [`FontConfig`] pairing Space-JARVIS
/// `Oxanium` with tabular `JetBrains Mono`.
pub fn bundled_font_config() -> FontConfig {
    FontConfig::bundled_only()
        .with_face(FontFaceBytes::from_static(OXANIUM_400).with_slot(FontSlot::Sans))
        .with_face(FontFaceBytes::from_static(OXANIUM_500).with_slot(FontSlot::Sans))
        .with_face(FontFaceBytes::from_static(OXANIUM_600).with_slot(FontSlot::Sans))
        .with_face(FontFaceBytes::from_static(OXANIUM_700).with_slot(FontSlot::Sans))
        .with_face(FontFaceBytes::from_static(OXANIUM_700).with_slot(FontSlot::Serif))
        .with_face(FontFaceBytes::from_static(JETBRAINS_400).with_slot(FontSlot::Mono))
        .with_face(FontFaceBytes::from_static(JETBRAINS_600).with_slot(FontSlot::Mono))
}
