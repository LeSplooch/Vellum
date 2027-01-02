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
//! - [`assert_rects_in_bounds`], [`assert_no_rect_overlaps`], [`find_rects_out_of_bounds`], and
//!   [`find_rect_overlaps`] for geometric responsive layout QA across desktop and mobile viewports.

pub mod bench;
pub mod diff;
pub mod harness;
pub mod input_helpers;
pub mod layout_assert;

pub use bench::{BenchConfig, BenchReport, BenchRunner, LEGACY_DRAW_CMD_BYTES};
pub use diff::{PixelDiffConfig, PixelDiffReport, assert_rgba_match, compare_rgba};
pub use harness::{HarnessFrame, HeadlessHarness, RenderedFrame, load_png, save_png};
pub use input_helpers::{
    InputScript, cancel_file_hover, change_theme, click, double_click, drag, drop_file, hover_file,
    move_to, press_key, resize_event, resize_event_scaled, right_click, scroll, type_text,
};
pub use layout_assert::{
    DEFAULT_LAYOUT_TOLERANCE, OutOfBoundsViolation, OverlapViolation, assert_no_rect_overlaps,
    assert_rects_in_bounds, find_rect_overlaps, find_rects_out_of_bounds, rects_overlap_beyond,
};
