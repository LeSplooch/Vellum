//! Automated deterministic UX, layout, overlap, clipping, tofu, real pixel-sampled WCAG 2.1
//! contrast, touch target, accessibility, and GPU performance auditor.

use std::collections::HashMap;

use serde_json::json;
use vellum_core::{A11yNode, A11yRole, Color, Edges, Rect, Size, ViewportClass};
use vellum_text::CapturedTextSpan;

use crate::annotate::sample_pixel_rgba;
use crate::protocol::{
    AtlasSummary, AuditCategory, AuditFinding, AuditReport, AuditSeverity, BatchSummary,
    TextCacheSummary,
};

/// Flags controlling which checks run during [`run_audit`].
#[derive(Debug, Clone, Copy)]
pub struct AuditOptions {
    pub check_contrast: bool,
    pub check_layout: bool,
    pub check_tofu: bool,
    pub check_touch_targets: bool,
    pub check_a11y: bool,
    pub check_perf: bool,
}

impl Default for AuditOptions {
    fn default() -> Self {
        Self {
            check_contrast: true,
            check_layout: true,
            check_tofu: true,
            check_touch_targets: true,
            check_a11y: true,
            check_perf: true,
        }
    }
}

/// Snapshot of a single rendered frame passed into [`run_audit`].
pub struct AuditInput<'a> {
    pub viewport: Size,
    pub scale_factor: f32,
    pub insets: Edges,
    pub a11y_nodes: &'a [A11yNode],
    pub captured_text: &'a [CapturedTextSpan],
    pub rgba: Option<(&'a [u8], u32, u32)>,
    pub batch: &'a BatchSummary,
    pub atlas: &'a AtlasSummary,
    pub text_cache: &'a TextCacheSummary,
    pub jank_33ms: u32,
}

/// Runs the full deterministic visual, layout, contrast, accessibility, and performance audit.
pub fn run_audit(input: &AuditInput<'_>, opts: AuditOptions) -> AuditReport {
    let vp_rect = Rect::new(0.0, 0.0, input.viewport.width, input.viewport.height);
    let safe_rect = Rect::new(
        input.insets.left,
        input.insets.top,
        (input.viewport.width - input.insets.left - input.insets.right).max(1.0),
        (input.viewport.height - input.insets.top - input.insets.bottom).max(1.0),
    );
    let vp_class = ViewportClass::from_width(input.viewport.width);
    let mut findings: Vec<AuditFinding> = Vec::new();
    let tol = 0.75f32;

    if opts.check_layout {
        audit_layout_and_overlaps(input, vp_rect, safe_rect, tol, &mut findings);
    }

    if opts.check_tofu {
        for span in input.captured_text {
            if span.had_tofu {
                findings.push(AuditFinding {
                    severity: AuditSeverity::Error,
                    category: AuditCategory::TofuGlyph,
                    message: format!(
                        "Missing glyph (.notdef / tofu) in rendered text {:?} (family={}, size={:.1}dp, weight={})",
                        truncate_preview(&span.text, 48),
                        span.family,
                        span.font_size,
                        span.weight
                    ),
                    rect: Some(span.bounds),
                    suggestion: Some(
                        "Bundle a font face covering these Unicode codepoints in FontConfig or replace the symbol with a CoreIcon / ASCII fallback.".into()
                    ),
                    details: Some(json!({
                        "text": span.text,
                        "family": span.family,
                        "font_size": span.font_size,
                        "weight": span.weight,
                    })),
                });
            }
        }
    }

    if opts.check_contrast
        && let Some((rgba, phys_w, phys_h)) = input.rgba
    {
        audit_text_contrast(input, rgba, phys_w, phys_h, vp_rect, &mut findings);
    }

    if opts.check_touch_targets {
        let min_target = match vp_class {
            ViewportClass::Mobile => 40.0f32,
            ViewportClass::Tablet | ViewportClass::Desktop => 24.0f32,
        };
        for node in input.a11y_nodes {
            if is_interactive_role(node.role)
                && node.enabled
                && node.bounds.w > 0.0
                && node.bounds.h > 0.0
                && (node.bounds.w < min_target || node.bounds.h < min_target)
            {
                findings.push(AuditFinding {
                    severity: if matches!(vp_class, ViewportClass::Mobile) {
                        AuditSeverity::Warning
                    } else {
                        AuditSeverity::Info
                    },
                    category: AuditCategory::TouchTarget,
                    message: format!(
                        "Interactive {:?} {:?} is {:.1}×{:.1}dp (below {:.0}dp {:?} minimum)",
                        node.role,
                        node.label,
                        node.bounds.w,
                        node.bounds.h,
                        min_target,
                        vp_class
                    ),
                    rect: Some(node.bounds),
                    suggestion: Some(format!(
                        "Expand hit rect to at least {min_target:.0}×{min_target:.0}dp for comfortable pointer/touch targeting."
                    )),
                    details: Some(json!({
                        "role": format!("{:?}", node.role),
                        "label": node.label,
                        "width": node.bounds.w,
                        "height": node.bounds.h,
                        "min_recommended_dp": min_target,
                    })),
                });
            }
        }
    }

    if opts.check_a11y {
        audit_accessibility(input, &mut findings);
    }

    if opts.check_perf {
        audit_performance(input, &mut findings);
    }

    // Stable priority ordering: Error -> Warning -> Info.
    findings.sort_by_key(|f| f.severity);

    let errors = findings
        .iter()
        .filter(|f| f.severity == AuditSeverity::Error)
        .count();
    let warnings = findings
        .iter()
        .filter(|f| f.severity == AuditSeverity::Warning)
        .count();
    let infos = findings
        .iter()
        .filter(|f| f.severity == AuditSeverity::Info)
        .count();

    // Compute a clear 0..=100 UX health score.
    let penalty = (errors * 14 + warnings * 5 + infos).min(100);
    let score = (100 - penalty) as u8;

    AuditReport {
        score,
        errors,
        warnings,
        infos,
        viewport: input.viewport,
        viewport_class: vp_class,
        checked_text_spans: input.captured_text.len(),
        checked_a11y_nodes: input.a11y_nodes.len(),
        findings,
    }
}

fn audit_layout_and_overlaps(
    input: &AuditInput<'_>,
    vp_rect: Rect,
    safe_rect: Rect,
    tol: f32,
    findings: &mut Vec<AuditFinding>,
) {
    // 1. A11y nodes escaping viewport or safe rect.
    for node in input.a11y_nodes {
        let r = node.bounds;
        if !(r.x.is_finite() && r.y.is_finite() && r.w.is_finite() && r.h.is_finite()) {
            findings.push(AuditFinding {
                severity: AuditSeverity::Error,
                category: AuditCategory::LayoutOverflow,
                message: format!("A11y node {:?} {:?} has non-finite bounds", node.role, node.label),
                rect: None,
                suggestion: Some("Guard layout arithmetic against NaN/Inf dimensions.".into()),
                details: None,
            });
            continue;
        }
        if r.w <= 0.0 || r.h <= 0.0 {
            continue;
        }
        let target_bounds = if is_interactive_role(node.role) {
            safe_rect
        } else {
            vp_rect
        };
        if r.x < target_bounds.x - tol
            || r.y < target_bounds.y - tol
            || r.right() > target_bounds.right() + tol
            || r.bottom() > target_bounds.bottom() + tol
        {
            findings.push(AuditFinding {
                severity: AuditSeverity::Error,
                category: AuditCategory::LayoutOverflow,
                message: format!(
                    "A11y {:?} {:?} ({:.1},{:.1} {:.1}×{:.1}) overflows viewport/safe bounds ({:.1},{:.1} {:.1}×{:.1})",
                    node.role,
                    node.label,
                    r.x,
                    r.y,
                    r.w,
                    r.h,
                    target_bounds.x,
                    target_bounds.y,
                    target_bounds.w,
                    target_bounds.h
                ),
                rect: Some(r),
                suggestion: Some("Clamp or wrap this control within ctx.safe_rect().".into()),
                details: None,
            });
        }
    }

    // 2. Overlapping sibling interactive A11y nodes (excluding parent-child containment).
    let interactive: Vec<&A11yNode> = input
        .a11y_nodes
        .iter()
        .filter(|n| is_interactive_role(n.role) && n.bounds.w > 1.0 && n.bounds.h > 1.0)
        .collect();
    for (i, a) in interactive.iter().enumerate() {
        for b in &interactive[i + 1..] {
            if a.children.contains(&b.id) || b.children.contains(&a.id) {
                continue;
            }
            let inter = a.bounds.intersect(b.bounds);
            if inter.w > 1.5 && inter.h > 1.5 {
                findings.push(AuditFinding {
                    severity: AuditSeverity::Error,
                    category: AuditCategory::Overlap,
                    message: format!(
                        "Interactive controls {:?} ({:?}) and {:?} ({:?}) overlap by {:.1}×{:.1}dp",
                        a.label, a.role, b.label, b.role, inter.w, inter.h
                    ),
                    rect: Some(inter),
                    suggestion: Some(
                        "Increase spacing or reflow controls onto a responsive row/column.".into(),
                    ),
                    details: None,
                });
            }
        }
    }

    // 3. Visible text clipping, truncation, viewport overflow, and text-on-text collisions.
    let mut visible_spans: Vec<&CapturedTextSpan> = Vec::new();
    for span in input.captured_text {
        if span.text.trim().is_empty() || span.bounds.w <= 0.5 || span.bounds.h <= 0.5 {
            continue;
        }
        if span.bounds.x < vp_rect.x - tol
            || span.bounds.y < vp_rect.y - tol
            || span.bounds.right() > vp_rect.right() + tol
            || span.bounds.bottom() > vp_rect.bottom() + tol
        {
            // Only flag if the text isn't legitimately scrolled/clipped inside an inner clip_rect.
            let strictly_viewport_clip = (span.clip_rect.w - vp_rect.w).abs() < 2.0
                && (span.clip_rect.h - vp_rect.h).abs() < 2.0;
            if strictly_viewport_clip {
                findings.push(AuditFinding {
                    severity: AuditSeverity::Error,
                    category: AuditCategory::LayoutOverflow,
                    message: format!(
                        "Text {:?} ({:.1},{:.1} {:.1}×{:.1}) overflows viewport {:.0}×{:.0}",
                        truncate_preview(&span.text, 40),
                        span.bounds.x,
                        span.bounds.y,
                        span.bounds.w,
                        span.bounds.h,
                        vp_rect.w,
                        vp_rect.h
                    ),
                    rect: Some(span.bounds),
                    suggestion: Some(
                        "Pass max_width to TextEngine::draw_truncated/draw_wrapped or widen container.".into(),
                    ),
                    details: None,
                });
            }
        }
        if span.truncated {
            findings.push(AuditFinding {
                severity: AuditSeverity::Info,
                category: AuditCategory::TextClipping,
                message: format!(
                    "Text was ellipsis-truncated to {:?} inside {:.1}×{:.1}dp",
                    truncate_preview(&span.text, 40),
                    span.bounds.w,
                    span.bounds.h
                ),
                rect: Some(span.bounds),
                suggestion: Some("Verify whether full label should wrap or expose a tooltip.".into()),
                details: None,
            });
        } else if span.clipped {
            // Only warn when clipped horizontally (vertical clip is normal in VirtualList scrolling).
            let horiz_clipped = span.bounds.x < span.clip_rect.x - 1.5
                || span.bounds.right() > span.clip_rect.right() + 1.5;
            if horiz_clipped {
                findings.push(AuditFinding {
                    severity: AuditSeverity::Warning,
                    category: AuditCategory::TextClipping,
                    message: format!(
                        "Text {:?} is horizontally clipped by its container clip rect (text right={:.1} > clip right={:.1})",
                        truncate_preview(&span.text, 40),
                        span.bounds.right(),
                        span.clip_rect.right()
                    ),
                    rect: Some(span.bounds),
                    suggestion: Some(
                        "Use draw_truncated/fit_hud_single_line or allocate more horizontal width.".into(),
                    ),
                    details: None,
                });
            }
        }
        visible_spans.push(span);
    }

    // Pairwise text-on-text overlap detection (capped to first 250 spans for O(1) latency).
    let capped = &visible_spans[..visible_spans.len().min(250)];
    let mut overlap_reports = 0usize;
    for (i, a) in capped.iter().enumerate() {
        for b in &capped[i + 1..] {
            // Skip spans with totally disjoint clip rects (e.g. occluded panel).
            if !a.clip_rect.intersects(b.clip_rect) {
                continue;
            }
            let inter = a.bounds.intersect(b.bounds);
            let min_h = a.bounds.h.min(b.bounds.h);
            if inter.w > 2.5 && inter.h > (min_h * 0.35).max(3.0) {
                overlap_reports += 1;
                if overlap_reports <= 15 {
                    findings.push(AuditFinding {
                        severity: AuditSeverity::Error,
                        category: AuditCategory::Overlap,
                        message: format!(
                            "Text {:?} overlaps text {:?} by {:.1}×{:.1}dp",
                            truncate_preview(&a.text, 28),
                            truncate_preview(&b.text, 28),
                            inter.w,
                            inter.h
                        ),
                        rect: Some(inter),
                        suggestion: Some(
                            "Separate text anchors, shorten/truncate the first label, or switch to a vertical stack on narrow viewports.".into(),
                        ),
                        details: None,
                    });
                }
            }
        }
    }
}

fn audit_text_contrast(
    input: &AuditInput<'_>,
    rgba: &[u8],
    phys_w: u32,
    phys_h: u32,
    vp_rect: Rect,
    findings: &mut Vec<AuditFinding>,
) {
    let s = input.scale_factor.max(0.1);
    let mut reported = 0usize;

    for span in input.captured_text {
        if reported >= 20 {
            break;
        }
        if span.text.trim().is_empty()
            || span.color.a < 0.2
            || span.bounds.w < 4.0
            || span.bounds.h < 4.0
            || !span.bounds.intersects(vp_rect)
        {
            continue;
        }
        let Some(bg) = estimate_local_background(rgba, phys_w, phys_h, span.bounds, s, span.color)
        else {
            continue;
        };

        // Composite semi-transparent text over the sampled background before computing contrast.
        let fg = if span.color.a < 0.999 {
            bg.lerp(span.color.with_alpha(1.0), span.color.a)
        } else {
            span.color
        };

        let is_large = span.font_size >= 18.0 || (span.font_size >= 14.0 && span.weight >= 700);
        let min_aa = if is_large { 3.0 } else { 4.5 };
        let ratio = fg.contrast_ratio(bg);

        if ratio + 0.05 < min_aa {
            reported += 1;
            // Add small 0.12 headroom so the 8-bit quantized `#RRGGBB` hex suggestion still clears AA cleanly.
            let suggested = fg.ensure_contrast(bg, min_aa + 0.12);
            let severity = if ratio < 2.5 {
                AuditSeverity::Error
            } else {
                AuditSeverity::Warning
            };
            findings.push(AuditFinding {
                severity,
                category: AuditCategory::Contrast,
                message: format!(
                    "Low WCAG 2.1 contrast ({ratio:.2}:1 < {min_aa:.1}:1 AA) on text {:?} (fg {}, sampled bg {})",
                    truncate_preview(&span.text, 36),
                    fg.to_hex_rgb(),
                    bg.to_hex_rgb(),
                ),
                rect: Some(span.bounds),
                suggestion: Some(format!(
                    "Use Theme::readable_muted / Color::ensure_contrast -> suggested foreground {}",
                    suggested.to_hex_rgb()
                )),
                details: Some(json!({
                    "text": span.text,
                    "contrast_ratio": (ratio * 100.0).round() / 100.0,
                    "required_aa": min_aa,
                    "fg_hex": fg.to_hex_rgb(),
                    "bg_hex": bg.to_hex_rgb(),
                    "suggested_fg_hex": suggested.to_hex_rgb(),
                    "font_size": span.font_size,
                })),
            });
        }
    }
}

/// Estimates the true background color behind a text span by sampling a dense interior grid
/// strictly inside `bounds` and finding the dominant (modal) background color cluster.
///
/// Sampling strictly inside `bounds` (rather than outside) stays accurately inside tight pill
/// badges and buttons, while taking the dominant non-stroke cluster handles anti-aliased glyphs
/// and still catches invisible `fg == bg` text.
fn estimate_local_background(
    rgba: &[u8],
    phys_w: u32,
    phys_h: u32,
    bounds: Rect,
    scale: f32,
    fg: Color,
) -> Option<Color> {
    if phys_w < 4 || phys_h < 4 {
        return None;
    }
    let x0 = (bounds.x * scale).floor().clamp(0.0, (phys_w - 1) as f32) as u32;
    let y0 = (bounds.y * scale).floor().clamp(0.0, (phys_h - 1) as f32) as u32;
    let x1 = ((bounds.right() * scale).ceil().clamp(1.0, phys_w as f32) as u32).saturating_sub(1);
    let y1 = ((bounds.bottom() * scale).ceil().clamp(1.0, phys_h as f32) as u32).saturating_sub(1);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }

    let cols = 9u32;
    let rows = 5u32;
    let [fr, fg_g, fb, _] = fg.to_rgba8();
    let mut all_samples: Vec<[u8; 3]> = Vec::with_capacity((cols * rows) as usize);
    let mut non_fg_samples: Vec<[u8; 3]> = Vec::with_capacity((cols * rows) as usize);

    for r in 0..rows {
        let py = y0 + ((y1 - y0) * r) / (rows - 1);
        for c in 0..cols {
            let px_x = x0 + ((x1 - x0) * c) / (cols - 1);
            let px = sample_pixel_rgba(rgba, phys_w, phys_h, px_x, py);
            let rgb = [px[0], px[1], px[2]];
            all_samples.push(rgb);
            let dist = px[0].abs_diff(fr) as u16
                + px[1].abs_diff(fg_g) as u16
                + px[2].abs_diff(fb) as u16;
            if dist >= 36 {
                non_fg_samples.push(rgb);
            }
        }
    }

    // If enough interior pixels clearly differ from `fg`, use them (excludes glyph strokes).
    // Otherwise (e.g. near-invisible text where `fg ~= bg`), fall back to all interior pixels.
    let pool = if non_fg_samples.len() * 4 >= all_samples.len() {
        &non_fg_samples
    } else {
        &all_samples
    };
    if pool.is_empty() {
        return None;
    }

    #[derive(Default)]
    struct ColorBin {
        count: usize,
        r: u64,
        g: u64,
        b: u64,
    }

    // Bucket into 5-bit RGB bins (>> 3) to locate the dominant background cluster cleanly.
    let mut bins: HashMap<(u8, u8, u8), ColorBin> = HashMap::new();
    for &[r, g, b] in pool {
        let entry = bins.entry((r >> 3, g >> 3, b >> 3)).or_default();
        entry.count += 1;
        entry.r += u64::from(r);
        entry.g += u64::from(g);
        entry.b += u64::from(b);
    }

    let best = bins.values().max_by_key(|v| v.count)?;
    if best.count == 0 {
        return None;
    }
    Some(Color::from_rgb(
        (best.r / best.count as u64) as u8,
        (best.g / best.count as u64) as u8,
        (best.b / best.count as u64) as u8,
    ))
}

fn audit_accessibility(input: &AuditInput<'_>, findings: &mut Vec<AuditFinding>) {
    if input.a11y_nodes.is_empty() && input.captured_text.len() >= 3 {
        findings.push(AuditFinding {
            severity: AuditSeverity::Info,
            category: AuditCategory::Accessibility,
            message: format!(
                "Frame rendered {} text span(s) but 0 A11yNode entries in ctx.a11y",
                input.captured_text.len()
            ),
            rect: None,
            suggestion: Some(
                "Register interactive buttons/inputs/tabs via ctx.a11y.push(A11yNode::new(...)) for screen readers and semantic AI targeting.".into(),
            ),
            details: None,
        });
        return;
    }

    let mut label_counts: HashMap<(String, String), usize> = HashMap::new();
    for node in input.a11y_nodes {
        if is_interactive_role(node.role) {
            if node.label.trim().is_empty() {
                findings.push(AuditFinding {
                    severity: AuditSeverity::Warning,
                    category: AuditCategory::Accessibility,
                    message: format!("Interactive {:?} node (id={}) has an empty accessible label", node.role, node.id.raw()),
                    rect: Some(node.bounds),
                    suggestion: Some("Provide a descriptive label in A11yNode::new(...).".into()),
                    details: None,
                });
            } else {
                let key = (format!("{:?}", node.role), node.label.clone());
                *label_counts.entry(key).or_insert(0) += 1;
            }
        }
    }
    for ((role, label), count) in label_counts {
        if count > 1 {
            findings.push(AuditFinding {
                severity: AuditSeverity::Info,
                category: AuditCategory::Accessibility,
                message: format!(
                    "{count} interactive {role} nodes share identical label {label:?}"
                ),
                rect: None,
                suggestion: Some(
                    "Differentiate sibling control labels (or provide distinct FocusIds) so screen readers and automation can disambiguate them.".into(),
                ),
                details: None,
            });
        }
    }
}

fn audit_performance(input: &AuditInput<'_>, findings: &mut Vec<AuditFinding>) {
    if input.atlas.usage_pct >= 85.0 {
        findings.push(AuditFinding {
            severity: AuditSeverity::Warning,
            category: AuditCategory::Performance,
            message: format!(
                "TextureAtlas is {:.1}% full ({} / {} rows) — approaching automatic compaction",
                input.atlas.usage_pct, input.atlas.used_height, input.atlas.height
            ),
            rect: None,
            suggestion: Some(
                "Increase AppConfig::with_atlas_size(4096) or move large photos to insert_external_rgba.".into(),
            ),
            details: None,
        });
    }
    if input.batch.total_ops > 150 && input.batch.draw_runs > 80 && input.batch.batch_ratio < 2.0 {
        findings.push(AuditFinding {
            severity: AuditSeverity::Warning,
            category: AuditCategory::Performance,
            message: format!(
                "Low GPU spatial batching ratio ({:.2}x: {} ops across {} draw runs)",
                input.batch.batch_ratio, input.batch.total_ops, input.batch.draw_runs
            ),
            rect: None,
            suggestion: Some(
                "Group overlapping SDF backgrounds before text/FX passes so SpatialBatcher collapses instances.".into(),
            ),
            details: None,
        });
    }
    if input.jank_33ms > 0 {
        findings.push(AuditFinding {
            severity: AuditSeverity::Warning,
            category: AuditCategory::Performance,
            message: format!(
                "{} double-frame jank spike(s) (>33.3ms) recorded in current telemetry window",
                input.jank_33ms
            ),
            rect: None,
            suggestion: Some(
                "Inspect vellum_telemetry to separate CPU layout vs GPU draw time and check virtual list bounds.".into(),
            ),
            details: None,
        });
    }
    let total_lookups = input.text_cache.shape_hits + input.text_cache.shape_misses;
    if total_lookups >= 100 && input.text_cache.hit_rate < 0.65 {
        findings.push(AuditFinding {
            severity: AuditSeverity::Info,
            category: AuditCategory::Performance,
            message: format!(
                "Low text shaping cache hit rate ({:.1}% across {} lookups)",
                input.text_cache.hit_rate * 100.0,
                total_lookups
            ),
            rect: None,
            suggestion: Some(
                "Avoid per-frame dynamic String formatting or fluctuating fractional max_width values.".into(),
            ),
            details: None,
        });
    }
}

const fn is_interactive_role(role: A11yRole) -> bool {
    matches!(
        role,
        A11yRole::Button
            | A11yRole::Toggle
            | A11yRole::Checkbox
            | A11yRole::Radio
            | A11yRole::TextInput
            | A11yRole::Slider
            | A11yRole::Tab
            | A11yRole::MenuItem
            | A11yRole::Link
    )
}

fn truncate_preview(s: &str, max_chars: usize) -> String {
    let mut out: String = s.chars().take(max_chars).collect();
    if s.chars().count() > max_chars {
        out.push('…');
    }
    out
}
