//! `vellum-theme`: token-based, JSON-serializable, smoothly interpolatable design system
//! for the Vellum GPU UI framework, shipping four curated presets including 1:1 Velvet Dark.

pub mod presets;
pub mod tokens;

pub use vellum_core::{Color, ColorScheme};

pub use tokens::{
    Density, Elevation, MotionIntensity, MotionTokens, RadiiTokens, SemanticPalette,
    SpacingTokens, SpringParams, SurfaceStyle, SurfaceTokens, Theme, TypographyTokens,
};
