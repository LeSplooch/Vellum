//! `vellum-theme`: token-based, JSON-serializable, smoothly interpolatable design system
//! for the Vellum GPU UI framework, shipping eight built-in presets and defaulting to
//! [`Theme::jarvis_overdrive`] when no artistic direction is specified.

pub mod presets;
pub mod tokens;

pub use vellum_core::{Color, ColorScheme};

pub use tokens::{
    Density, Elevation, MotionIntensity, MotionTokens, RadiiTokens, SemanticPalette,
    SpacingTokens, SpringParams, SurfaceStyle, SurfaceTokens, Theme, TypographyTokens,
};
