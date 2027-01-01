//! `vellum-test`: Headless GPU testing harness, RGBA pixel-diff regression assertions,
//! synthetic input event scripting, and release benchmarking for Vellum.
//!
//! Provides:
//! - [`HeadlessHarness`], [`HarnessFrame`], [`RenderedFrame`], [`save_png`], and [`load_png`]
//!   for deterministic offscreen GPU rendering of both raw [`vellum_render::DrawList`] frames
//!   and full [`vellum_app::VellumApp`] lifecycles.
//! - [`PixelDiffConfig`], [`PixelDiffReport`], [`compare_rgba`], and [`assert_rgba_match`]
//!   with PSNR/MAE telemetry and automatic highlighted diff PNG output on failure.
//! - [`InputScript`] and standalone synthetic [`vellum_core::UiEvent`] helpers for pointer,
//!   drag, scroll, text, keyboard, file drag-and-drop, theme, and resize scripting.
//! - [`BenchConfig`], [`BenchReport`], and [`BenchRunner`] for p50/p95/p99 CPU & GPU frame
//!   timing, spatial batching metrics, and Structure-of-Arrays `DrawList` memory savings.

pub mod bench;
pub mod diff;
pub mod harness;
pub mod input_helpers;

pub use bench::{BenchConfig, BenchReport, BenchRunner, LEGACY_DRAW_CMD_BYTES};
pub use diff::{PixelDiffConfig, PixelDiffReport, assert_rgba_match, compare_rgba};
pub use harness::{HarnessFrame, HeadlessHarness, RenderedFrame, load_png, save_png};
pub use input_helpers::{
    InputScript, cancel_file_hover, change_theme, click, double_click, drag, drop_file, hover_file,
    move_to, press_key, resize_event, resize_event_scaled, right_click, scroll, type_text,
};
