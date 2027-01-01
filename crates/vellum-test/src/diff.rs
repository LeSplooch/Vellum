//! RGBA pixel comparison, PSNR/MAE quality metrics, visual diff heatmap synthesis,
//! and regression assertions with automatic diff PNG export.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::harness::save_png;

static DIFF_PNG_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Threshold configuration for [`assert_rgba_match`].
#[derive(Debug, Clone, PartialEq)]
pub struct PixelDiffConfig {
    /// Maximum allowed per-channel absolute difference (`0..=255`) before a pixel counts
    /// as mismatched. Defaults to `0` (exact match).
    pub max_channel_delta: u8,
    /// Maximum allowed fraction of mismatched pixels (`0.0..=1.0`). Defaults to `0.0`.
    pub max_mismatched_ratio: f64,
    /// Optional explicit file path where the highlighted diff PNG is written on failure.
    /// When `None`, a descriptive temporary path inside `std::env::temp_dir()` is used.
    pub diff_png_out: Option<PathBuf>,
}

impl Default for PixelDiffConfig {
    fn default() -> Self {
        Self::strict()
    }
}

impl PixelDiffConfig {
    /// Strict bit-exact pixel comparison (`max_channel_delta = 0`, `max_mismatched_ratio = 0.0`).
    pub const fn strict() -> Self {
        Self {
            max_channel_delta: 0,
            max_mismatched_ratio: 0.0,
            diff_png_out: None,
        }
    }

    /// Tolerant comparison permitting per-channel jitter up to `max_channel_delta` and up to
    /// `max_mismatched_ratio` (`0.0..=1.0`) pixels exceeding that tolerance.
    pub fn tolerant(max_channel_delta: u8, max_mismatched_ratio: f64) -> Self {
        Self {
            max_channel_delta,
            max_mismatched_ratio: max_mismatched_ratio.clamp(0.0, 1.0),
            diff_png_out: None,
        }
    }

    /// Sets the explicit output path for the failure diff PNG.
    pub fn with_diff_png_out(mut self, path: impl Into<PathBuf>) -> Self {
        self.diff_png_out = Some(path.into());
        self
    }
}

/// Detailed RGBA diff metrics and visual heatmap produced by [`compare_rgba`].
#[derive(Debug, Clone)]
pub struct PixelDiffReport {
    pub width: u32,
    pub height: u32,
    pub total_pixels: usize,
    pub mismatched_pixels: usize,
    pub mismatch_ratio: f64,
    pub max_channel_delta: u8,
    pub mean_abs_error: f64,
    pub psnr_db: f64,
    /// Visual diff image (`width * height * 4` RGBA8 bytes): matching pixels appear dimly in
    /// grayscale for layout context while mismatched pixels glow bright magenta -> crimson red
    /// scaled by error magnitude.
    pub diff_rgba: Vec<u8>,
}

impl PixelDiffReport {
    /// Returns `true` when this report satisfies `config`'s mismatch ratio threshold.
    ///
    /// Assumes this report was computed with `channel_tolerance = config.max_channel_delta`.
    #[inline]
    pub fn passes(&self, config: &PixelDiffConfig) -> bool {
        if config.max_mismatched_ratio <= 0.0 {
            self.mismatched_pixels == 0
        } else {
            self.mismatch_ratio <= config.max_mismatched_ratio
        }
    }

    /// Saves `self.diff_rgba` as a PNG image at `path`.
    pub fn save_diff_png(&self, path: impl AsRef<Path>) -> Result<(), String> {
        save_png(path, self.width, self.height, &self.diff_rgba)
    }
}

/// Compares two `width × height` straight RGBA8 buffers using `channel_tolerance` and builds a
/// [`PixelDiffReport`] including a visual heatmap (`diff_rgba`).
///
/// # Panics
/// Panics if either `expected` or `actual` does not contain exactly `width * height * 4` bytes.
pub fn compare_rgba(
    width: u32,
    height: u32,
    expected: &[u8],
    actual: &[u8],
    channel_tolerance: u8,
) -> PixelDiffReport {
    let total_pixels = (width as usize)
        .checked_mul(height as usize)
        .expect("image dimensions overflow");
    let expected_bytes = total_pixels
        .checked_mul(4)
        .expect("image byte size overflow");
    assert_eq!(
        expected.len(),
        expected_bytes,
        "expected RGBA buffer length ({}) does not match {}x{}x4 ({expected_bytes})",
        expected.len(),
        width,
        height
    );
    assert_eq!(
        actual.len(),
        expected_bytes,
        "actual RGBA buffer length ({}) does not match {}x{}x4 ({expected_bytes})",
        actual.len(),
        width,
        height
    );

    let mut mismatched_pixels = 0usize;
    let mut max_channel_delta = 0u8;
    let mut abs_error_sum = 0u64;
    let mut sq_error_sum = 0u64;
    let mut diff_rgba = vec![0u8; expected_bytes];

    for (i, (exp_px, act_px)) in expected
        .as_chunks::<4>()
        .0
        .iter()
        .zip(actual.as_chunks::<4>().0.iter())
        .enumerate()
    {
        let dr = exp_px[0].abs_diff(act_px[0]);
        let dg = exp_px[1].abs_diff(act_px[1]);
        let db = exp_px[2].abs_diff(act_px[2]);
        let da = exp_px[3].abs_diff(act_px[3]);

        let px_delta = dr.max(dg).max(db).max(da);
        if px_delta > max_channel_delta {
            max_channel_delta = px_delta;
        }

        abs_error_sum += u64::from(dr) + u64::from(dg) + u64::from(db) + u64::from(da);
        sq_error_sum += u64::from(dr) * u64::from(dr)
            + u64::from(dg) * u64::from(dg)
            + u64::from(db) * u64::from(db)
            + u64::from(da) * u64::from(da);

        let out = &mut diff_rgba[i * 4..i * 4 + 4];
        if px_delta > channel_tolerance {
            mismatched_pixels += 1;
            // Bright magenta (low delta) -> intense crimson red (high delta), boosted via sqrt
            // so even subtle 1-5 channel regressions stand out immediately.
            let severity = (f32::from(px_delta) / 255.0).clamp(0.0, 1.0).sqrt();
            out[0] = 255;
            out[1] = (48.0 * (1.0 - severity)).round().clamp(0.0, 255.0) as u8;
            out[2] = (224.0 * (1.0 - severity) + 32.0 * severity)
                .round()
                .clamp(0.0, 255.0) as u8;
            out[3] = 255;
        } else {
            // Dim grayscale context of the matching pixel (30% luminance).
            let luma = (0.299 * f32::from(act_px[0])
                + 0.587 * f32::from(act_px[1])
                + 0.114 * f32::from(act_px[2]))
                * 0.30;
            let g = luma.round().clamp(0.0, 255.0) as u8;
            out[0] = g;
            out[1] = g;
            out[2] = g;
            out[3] = 255;
        }
    }

    let total_channels = (total_pixels as f64) * 4.0;
    let mismatch_ratio = if total_pixels == 0 {
        0.0
    } else {
        mismatched_pixels as f64 / total_pixels as f64
    };
    let mean_abs_error = if total_pixels == 0 {
        0.0
    } else {
        abs_error_sum as f64 / total_channels
    };
    let psnr_db = if total_pixels == 0 || sq_error_sum == 0 {
        f64::INFINITY
    } else {
        let mse = sq_error_sum as f64 / total_channels;
        10.0 * ((255.0 * 255.0) / mse).log10()
    };

    PixelDiffReport {
        width,
        height,
        total_pixels,
        mismatched_pixels,
        mismatch_ratio,
        max_channel_delta,
        mean_abs_error,
        psnr_db,
        diff_rgba,
    }
}

/// Asserts that `actual` matches `expected` within `config`.
///
/// On failure, writes a highlighted diff PNG to `config.diff_png_out` (or a descriptive temporary
/// path when `None`) and panics with full diagnostic metrics (`mismatched_pixels`,
/// `max_channel_delta`, `psnr_db`, and the diff PNG path).
pub fn assert_rgba_match(
    width: u32,
    height: u32,
    expected: &[u8],
    actual: &[u8],
    config: &PixelDiffConfig,
) -> PixelDiffReport {
    let report = compare_rgba(width, height, expected, actual, config.max_channel_delta);
    if !report.passes(config) {
        let diff_path = config.diff_png_out.clone().unwrap_or_else(|| {
            let seq = DIFF_PNG_COUNTER.fetch_add(1, Ordering::Relaxed);
            std::env::temp_dir().join(format!(
                "vellum-pixel-diff-{width}x{height}-pid{}-{seq}.png",
                std::process::id()
            ))
        });
        let png_status = match report.save_diff_png(&diff_path) {
            Ok(()) => diff_path.display().to_string(),
            Err(err) => format!("{} (failed to save: {err})", diff_path.display()),
        };
        panic!(
            "RGBA pixel mismatch on {width}x{height} ({} pixels): \
             mismatched_pixels={} ({:.4}% > max {:.4}%), \
             max_channel_delta={} (tolerance={}), \
             mean_abs_error={:.4}, \
             psnr_db={:.2} dB, \
             diff_png={png_status}",
            report.total_pixels,
            report.mismatched_pixels,
            report.mismatch_ratio * 100.0,
            config.max_mismatched_ratio * 100.0,
            report.max_channel_delta,
            config.max_channel_delta,
            report.mean_abs_error,
            report.psnr_db,
        );
    }
    report
}
