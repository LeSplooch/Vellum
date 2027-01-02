#![forbid(unsafe_code)]
//! `vellum-devtools` — 100% safe-Rust, cross-platform bidirectional DevTools protocol,
//! authenticated loopback bridge, automated visual/WCAG/layout/tofu/perf auditor,
//! Set-of-Marks screenshot annotator, human-repro-to-Rust test generator, WGSL/WebGL2/Mali
//! shader budget validator, and live Vellum catalog.

pub mod annotate;
pub mod audit;
pub mod bridge;
pub mod catalog;
pub mod client;
pub mod codegen;
pub mod protocol;
pub mod session;
#[cfg(feature = "shader-check")]
pub mod shader_check;

pub use annotate::{
    AnnotationTarget, PixelCompareReport, annotate_rgba_with_marks, compare_rgba_and_encode,
    crop_rgba, encode_png_base64, encode_png_bytes, sample_pixel_rgba,
};
pub use audit::{AuditInput, AuditOptions, run_audit};
pub use bridge::{DevtoolsBridge, PendingDevRequest};
pub use catalog::{CatalogSection, VellumCatalog, build_catalog};
pub use client::{DevtoolsClient, DevtoolsClientError};
pub use codegen::{generate_rust_repro_test, sanitize_test_ident};
pub use protocol::{
    ActionDiff, ActionStep, AnnotationMark, AtlasSummary, AuditCategory, AuditFinding, AuditReport,
    AuditSeverity, BatchSummary, DevCommand, DevError, DevEvent, DevResult, DevtoolsConfig,
    DrawOpSummary, DrawSummary, FocusSummary, FrameInspection, HighlightOverlay, HumanPinEvent,
    MAX_WIRE_LINE_BYTES, PROTOCOL_VERSION, PickResult, PixelDiffSummary, RecordAction,
    RecordResult, RecordedEvent, ScreenshotResult, SessionManifest, SessionSummary,
    ShaderCheckReport, ShaderDiagnostic, ShaderEntryBudget, TelemetryReport, TextCacheSummary,
    ThemePatchResult, ThemeSummary, ViewportMatrixEntry, ViewportMatrixResult, ViewportSpec,
    WireRequest, WireResponse, apply_theme_patch, apply_theme_preset,
};
pub use session::{
    constant_time_eq, devtools_runtime_dir, discover_live_sessions, generate_session_id,
    generate_session_token, remove_session_manifest, write_session_manifest,
};
#[cfg(feature = "shader-check")]
pub use shader_check::{
    MAX_INTER_STAGE_COMPONENTS_RECOMMENDED, MAX_INTER_STAGE_COMPONENTS_WEBGL2,
    check_builtin_shaders, check_wgsl_source,
};
