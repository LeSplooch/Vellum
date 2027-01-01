//! `vellum-render`: Pure-Rust `wgpu` spatial-depth UI renderer for Vellum.
//!
//! Provides:
//! - Dense Structure-of-Arrays [`DrawList`] with 16-byte [`DrawOp`] entries
//! - True per-corner analytical SDF shader (`sdf.wgsl`) with 5 modes (box, inset well,
//!   ambient pool, candle ember, Starlit Silk Wave cloud bubble)
//! - Textured quad shader (`tex.wgsl`) for glyphs, SDF icons, avatars, photos, and pixel art
//! - 10-mode procedural GPU effects shader (`fx.wgsl`)
//! - Extensible [`CustomDrawPass`] / [`CustomPipelineRegistry`] for Z-ordered custom WGSL passes
//! - Flat-scratch [`SpatialBatcher`] with zero nested allocations and [`BatchStats`] telemetry
//! - Shelf-packed [`TextureAtlas`] with O(1) external dirty generation tracking
//! - Extensible [`IconRegistry`] with 61 universal [`CoreIcon`]s and custom SDF/alpha closures
//! - Live swapchain & cached headless offscreen [`Renderer`]

pub mod atlas;
pub mod batcher;
pub mod custom_pass;
pub mod draw_list;
pub mod icons;
pub mod renderer;

pub use atlas::{
    AtlasEntry, DEFAULT_ATLAS_SIZE, ExternalImage, ExternalPixels, ExternalUv, GlyphKey,
    MAX_ATLAS_DIM, MIN_ATLAS_DIM, TextureAtlas,
};
pub use batcher::{BatchStats, SpatialBatcher};
pub use custom_pass::{
    CustomDrawContext, CustomDrawItem, CustomDrawPass, CustomPipelineId, CustomPipelineRegistry,
    CustomPrepareContext,
};
pub use draw_list::{
    CustomDrawCmd, DrawList, DrawOp, DrawOpKind, FxInstance, SdfInstance, TexInstance, Uniforms,
};
pub use icons::{
    CoreIcon, IconId, IconRegistry, dist_circle_fill, dist_circle_ring, dist_polyline,
    dist_round_rect_fill, dist_round_rect_stroke, dist_seg, dist_triangle_fill,
    rasterize_core_icon, rasterize_sdf, smoothstep,
};
pub use renderer::Renderer;
