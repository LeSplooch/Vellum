//! Pure-safe-Rust Set-of-Marks (SoM) screenshot annotation, PNG base64 encoding,
//! region cropping, downscaling, pixel sampling, and RGBA visual diff heatmap synthesis.

use std::io::Cursor;

use base64::Engine as _;
use image::imageops::FilterType;
use image::{ImageFormat, RgbaImage};
use vellum_core::{A11yNode, FocusId, Rect};
use vellum_text::CapturedTextSpan;

use crate::protocol::AnnotationMark;

/// Semantic target eligible for a numbered Set-of-Marks overlay badge.
#[derive(Debug, Clone)]
pub struct AnnotationTarget {
    pub kind: String,
    pub label: String,
    pub focus_id: Option<FocusId>,
    pub bounds: Rect,
}

impl AnnotationTarget {
    /// Collects annotation targets from `a11y_nodes` (preferred) and falls back to visible
    /// `captured_text` spans when the app did not populate `A11yTree` for the current frame.
    pub fn collect(a11y_nodes: &[A11yNode], captured_text: &[CapturedTextSpan]) -> Vec<Self> {
        let mut out = Vec::new();
        for node in a11y_nodes {
            if node.bounds.w >= 4.0 && node.bounds.h >= 4.0 {
                out.push(Self {
                    kind: format!("{:?}", node.role),
                    label: if node.label.is_empty() {
                        format!("{:?}", node.role)
                    } else {
                        node.label.clone()
                    },
                    focus_id: Some(node.id),
                    bounds: node.bounds,
                });
            }
        }
        if out.is_empty() {
            for span in captured_text {
                if span.bounds.w >= 2.0 && span.bounds.h >= 2.0 && !span.text.trim().is_empty() {
                    out.push(Self {
                        kind: String::from("Text"),
                        label: span.text.clone(),
                        focus_id: None,
                        bounds: span.bounds,
                    });
                }
            }
        }
        // Cap at 120 marks to keep overlays crisp and legible on dense screens.
        out.truncate(120);
        out
    }
}

/// Samples a straight RGBA8 pixel at `(x, y)` clamped within `(width, height)`.
pub fn sample_pixel_rgba(rgba: &[u8], width: u32, height: u32, x: u32, y: u32) -> [u8; 4] {
    if width == 0 || height == 0 || rgba.len() < 4 {
        return [0, 0, 0, 0];
    }
    let cx = x.min(width - 1) as usize;
    let cy = y.min(height - 1) as usize;
    let idx = (cy * width as usize + cx) * 4;
    if idx + 3 < rgba.len() {
        [rgba[idx], rgba[idx + 1], rgba[idx + 2], rgba[idx + 3]]
    } else {
        [0, 0, 0, 0]
    }
}

/// Computes the mean `[R, G, B]` channel values in `0.0..=255.0`.
pub fn mean_rgb(rgba: &[u8], width: u32, height: u32) -> [f32; 3] {
    let px_count = (width as usize).saturating_mul(height as usize);
    if px_count == 0 || rgba.len() < px_count * 4 {
        return [0.0, 0.0, 0.0];
    }
    let mut r = 0u64;
    let mut g = 0u64;
    let mut b = 0u64;
    for px in rgba[..px_count * 4].as_chunks::<4>().0 {
        r += u64::from(px[0]);
        g += u64::from(px[1]);
        b += u64::from(px[2]);
    }
    let d = px_count as f64;
    [(r as f64 / d) as f32, (g as f64 / d) as f32, (b as f64 / d) as f32]
}

/// Crops a straight RGBA8 buffer to physical pixel rectangle `(x, y, w, h)` clamped to bounds.
pub fn crop_rgba(
    rgba: &[u8],
    width: u32,
    height: u32,
    region: Rect,
    scale_factor: f32,
) -> Result<(u32, u32, Vec<u8>), String> {
    if width == 0 || height == 0 {
        return Err("Cannot crop an empty framebuffer".into());
    }
    let s = scale_factor.max(0.1);
    let x0 = (region.x * s).floor().max(0.0) as u32;
    let y0 = (region.y * s).floor().max(0.0) as u32;
    let x1 = ((region.right() * s).ceil().max(0.0) as u32).min(width);
    let y1 = ((region.bottom() * s).ceil().max(0.0) as u32).min(height);
    if x1 <= x0 || y1 <= y0 {
        return Err(format!(
            "Crop region {:?} produced empty physical bounds inside {width}x{height}",
            region
        ));
    }
    let cw = x1 - x0;
    let ch = y1 - y0;
    let mut out = Vec::with_capacity((cw as usize) * (ch as usize) * 4);
    for row in y0..y1 {
        let row_start = ((row as usize) * (width as usize) + (x0 as usize)) * 4;
        let row_end = row_start + (cw as usize) * 4;
        if row_end > rgba.len() {
            return Err("Source RGBA buffer shorter than expected".into());
        }
        out.extend_from_slice(&rgba[row_start..row_end]);
    }
    Ok((cw, ch, out))
}

/// Optionally downscales an RGBA8 image so its largest dimension is at most `max_dim`.
pub fn downscale_rgba_if_needed(
    rgba: &[u8],
    width: u32,
    height: u32,
    max_dim: Option<u32>,
) -> Result<(u32, u32, Vec<u8>), String> {
    let Some(limit) = max_dim.filter(|&m| m >= 32) else {
        return Ok((width, height, rgba.to_vec()));
    };
    if width <= limit && height <= limit {
        return Ok((width, height, rgba.to_vec()));
    }
    let img = RgbaImage::from_raw(width, height, rgba.to_vec())
        .ok_or_else(|| format!("Invalid RGBA buffer for {width}x{height}"))?;
    let ratio = (limit as f32 / width as f32).min(limit as f32 / height as f32);
    let nw = (width as f32 * ratio).round().max(1.0) as u32;
    let nh = (height as f32 * ratio).round().max(1.0) as u32;
    let resized = image::imageops::resize(&img, nw, nh, FilterType::Triangle);
    Ok((nw, nh, resized.into_raw()))
}

/// Encodes straight RGBA8 pixels into PNG bytes in memory.
pub fn encode_png_bytes(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let img = RgbaImage::from_raw(width, height, rgba.to_vec())
        .ok_or_else(|| format!("RGBA buffer length mismatch for {width}x{height}"))?;
    let mut buf = Cursor::new(Vec::new());
    img.write_to(&mut buf, ImageFormat::Png)
        .map_err(|e| format!("PNG encoding failed: {e}"))?;
    Ok(buf.into_inner())
}

/// Encodes straight RGBA8 pixels into a standard Base64 PNG string.
pub fn encode_png_base64(width: u32, height: u32, rgba: &[u8]) -> Result<String, String> {
    let bytes = encode_png_bytes(width, height, rgba)?;
    Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
}

/// Paints numbered Set-of-Marks (SoM) bounding boxes and `#N` tag badges directly onto
/// an RGBA8 copy of the screenshot, returning `(annotated_rgba, annotations)`.
pub fn annotate_rgba_with_marks(
    rgba: &[u8],
    width: u32,
    height: u32,
    scale_factor: f32,
    targets: &[AnnotationTarget],
) -> (Vec<u8>, Vec<AnnotationMark>) {
    let mut out = rgba.to_vec();
    let mut marks = Vec::with_capacity(targets.len());
    let s = scale_factor.max(0.1);

    // Distinct high-visibility tactical HUD tag colors cycling across marks.
    const PALETTE: [[u8; 4]; 6] = [
        [255, 178, 46, 255],  // Tiberius Gold
        [20, 200, 224, 255],  // Jarvis Cyan
        [240, 120, 36, 255],  // Solar Amber
        [155, 77, 255, 255],  // Cyber Violet
        [94, 235, 170, 255],  // Telemetry Mint
        [255, 92, 124, 255],  // Overdrive Crimson
    ];

    for (idx, target) in targets.iter().enumerate() {
        let mark_num = idx + 1;
        let x0 = (target.bounds.x * s).round().clamp(0.0, width.saturating_sub(1) as f32) as i32;
        let y0 = (target.bounds.y * s).round().clamp(0.0, height.saturating_sub(1) as f32) as i32;
        let w = (target.bounds.w * s).round().max(2.0) as i32;
        let h = (target.bounds.h * s).round().max(2.0) as i32;
        let color = PALETTE[idx % PALETTE.len()];

        draw_rect_outline(&mut out, width, height, x0, y0, w, h, 2, color);

        let tag = format!("#{mark_num}");
        let tag_w = (tag.len() as i32) * 6 + 6;
        let tag_h = 11;
        let tx = x0.clamp(0, (width as i32 - tag_w).max(0));
        let ty = if y0 >= tag_h { y0 - tag_h } else { y0 }.clamp(0, (height as i32 - tag_h).max(0));
        fill_rect(&mut out, width, height, tx, ty, tag_w, tag_h, [10, 12, 18, 235]);
        draw_rect_outline(&mut out, width, height, tx, ty, tag_w, tag_h, 1, color);
        draw_bitmap_text(&mut out, width, height, tx + 3, ty + 2, &tag, color);

        marks.push(AnnotationMark {
            mark: mark_num,
            kind: target.kind.clone(),
            label: target.label.clone(),
            focus_id: target.focus_id,
            bounds: target.bounds,
        });
    }

    (out, marks)
}

/// Result of comparing two same-sized straight RGBA8 buffers with a diff heatmap.
#[derive(Debug, Clone)]
pub struct PixelCompareReport {
    pub width: u32,
    pub height: u32,
    pub total_pixels: usize,
    pub mismatched_pixels: usize,
    pub mismatch_ratio: f64,
    pub max_channel_delta: u8,
    pub mean_abs_error: f64,
    pub psnr_db: f64,
    pub diff_png_base64: String,
}

/// Compares `expected` and `actual` RGBA8 images and returns metrics plus a Base64 PNG heatmap
/// (dim grayscale context with bright magenta -> crimson red highlighted deltas).
pub fn compare_rgba_and_encode(
    width: u32,
    height: u32,
    expected: &[u8],
    actual: &[u8],
    channel_tolerance: u8,
) -> Result<PixelCompareReport, String> {
    let total_pixels = (width as usize)
        .checked_mul(height as usize)
        .ok_or_else(|| "Image dimensions overflow".to_string())?;
    let expected_bytes = total_pixels
        .checked_mul(4)
        .ok_or_else(|| "Image byte size overflow".to_string())?;
    if expected.len() != expected_bytes || actual.len() != expected_bytes {
        return Err(format!(
            "Buffer size mismatch for {width}x{height}: expected {expected_bytes} bytes \
             (baseline={}, actual={})",
            expected.len(),
            actual.len()
        ));
    }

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
            let severity = (f32::from(px_delta) / 255.0).clamp(0.0, 1.0).sqrt();
            out[0] = 255;
            out[1] = (48.0 * (1.0 - severity)).round().clamp(0.0, 255.0) as u8;
            out[2] = (224.0 * (1.0 - severity) + 32.0 * severity)
                .round()
                .clamp(0.0, 255.0) as u8;
            out[3] = 255;
        } else {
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
        99.9
    } else {
        let mse = sq_error_sum as f64 / total_channels;
        10.0 * ((255.0 * 255.0) / mse).log10()
    };

    let diff_png_base64 = encode_png_base64(width, height, &diff_rgba)?;

    Ok(PixelCompareReport {
        width,
        height,
        total_pixels,
        mismatched_pixels,
        mismatch_ratio,
        max_channel_delta,
        mean_abs_error,
        psnr_db,
        diff_png_base64,
    })
}

// ---------------------------------------------------------------------------
// Minimal pure-safe-Rust 2D raster & 5×7 pixel font for SoM badges
// ---------------------------------------------------------------------------

fn blend_pixel(buf: &mut [u8], width: u32, height: u32, x: i32, y: i32, color: [u8; 4]) {
    if x < 0 || y < 0 || x >= width as i32 || y >= height as i32 {
        return;
    }
    let idx = ((y as usize) * (width as usize) + (x as usize)) * 4;
    if idx + 3 >= buf.len() {
        return;
    }
    let sa = f32::from(color[3]) / 255.0;
    let inv = 1.0 - sa;
    buf[idx] = (f32::from(color[0]) * sa + f32::from(buf[idx]) * inv).round() as u8;
    buf[idx + 1] = (f32::from(color[1]) * sa + f32::from(buf[idx + 1]) * inv).round() as u8;
    buf[idx + 2] = (f32::from(color[2]) * sa + f32::from(buf[idx + 2]) * inv).round() as u8;
    buf[idx + 3] = 255;
}

#[allow(clippy::too_many_arguments)]
fn fill_rect(
    buf: &mut [u8],
    width: u32,
    height: u32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    color: [u8; 4],
) {
    let x0 = x.max(0);
    let y0 = y.max(0);
    let x1 = (x + w).min(width as i32);
    let y1 = (y + h).min(height as i32);
    for py in y0..y1 {
        for px in x0..x1 {
            blend_pixel(buf, width, height, px, py, color);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_rect_outline(
    buf: &mut [u8],
    width: u32,
    height: u32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    thickness: i32,
    color: [u8; 4],
) {
    let t = thickness.max(1);
    fill_rect(buf, width, height, x, y, w, t, color);
    fill_rect(buf, width, height, x, y + h - t, w, t, color);
    fill_rect(buf, width, height, x, y, t, h, color);
    fill_rect(buf, width, height, x + w - t, y, t, h, color);
}

fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch {
        '#' => [0b01010, 0b01010, 0b11111, 0b01010, 0b11111, 0b01010, 0b01010],
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110],
        _ => [0b00000; 7],
    }
}

fn draw_bitmap_text(
    buf: &mut [u8],
    width: u32,
    height: u32,
    x: i32,
    y: i32,
    text: &str,
    color: [u8; 4],
) {
    let mut cx = x;
    for ch in text.chars() {
        let rows = glyph_5x7(ch);
        for (ry, &bits) in rows.iter().enumerate() {
            for rx in 0..5 {
                if (bits >> (4 - rx)) & 1 == 1 {
                    blend_pixel(buf, width, height, cx + rx, y + ry as i32, color);
                }
            }
        }
        cx += 6;
    }
}
