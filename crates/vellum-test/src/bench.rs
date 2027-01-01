//! Headless GPU + CPU frame benchmark runner computing p50/p95/p99 latency percentiles,
//! spatial batching reduction, and Structure-of-Arrays [`vellum_render::DrawList`] memory
//! savings versus a legacy 152-byte padded command enum.

use std::fmt::Write as _;

use vellum_text::FontConfig;
use vellum_theme::Theme;

use crate::harness::{HarnessFrame, HeadlessHarness};

/// Per-command byte size of a legacy padded `DrawCmd` enum baseline (`152` bytes).
pub const LEGACY_DRAW_CMD_BYTES: usize = 152;

/// Configuration for [`BenchRunner::run`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BenchConfig {
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub warmup_frames: usize,
    pub measured_frames: usize,
}

impl Default for BenchConfig {
    fn default() -> Self {
        Self {
            width: 1280,
            height: 800,
            scale: 1.0,
            warmup_frames: 5,
            measured_frames: 40,
        }
    }
}

impl BenchConfig {
    pub fn with_size(mut self, width: u32, height: u32) -> Self {
        self.width = width.max(1);
        self.height = height.max(1);
        self
    }

    pub fn with_scale(mut self, scale: f32) -> Self {
        if scale.is_finite() && scale > 0.0 {
            self.scale = scale;
        }
        self
    }

    pub fn with_warmup_frames(mut self, warmup_frames: usize) -> Self {
        self.warmup_frames = warmup_frames;
        self
    }

    pub fn with_measured_frames(mut self, measured_frames: usize) -> Self {
        self.measured_frames = measured_frames.max(1);
        self
    }
}

/// Aggregated timing, batching, and memory telemetry produced by [`BenchRunner`].
#[derive(Debug, Clone)]
pub struct BenchReport {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub warmup_frames: usize,
    pub measured_frames: usize,
    pub cpu_p50_ms: f64,
    pub cpu_p95_ms: f64,
    pub cpu_p99_ms: f64,
    pub gpu_p50_ms: f64,
    pub gpu_p95_ms: f64,
    pub gpu_p99_ms: f64,
    pub total_p50_ms: f64,
    pub total_p95_ms: f64,
    pub total_p99_ms: f64,
    pub draw_ops: usize,
    pub draw_runs: usize,
    pub sdf_instances: usize,
    pub tex_instances: usize,
    pub fx_instances: usize,
    pub custom_draws: usize,
    pub soa_draw_list_bytes: usize,
    pub legacy_enum_draw_list_bytes: usize,
    pub memory_savings_bytes: usize,
    pub memory_savings_pct: f64,
}

impl BenchReport {
    /// Formats a clean human-readable benchmark report table suitable for stdout or CI logs.
    pub fn format_summary(&self) -> String {
        let reduction_pct = if self.draw_ops == 0 {
            0.0
        } else {
            (1.0 - (self.draw_runs as f64 / self.draw_ops as f64)) * 100.0
        };
        let ops_per_run = if self.draw_runs == 0 {
            0.0
        } else {
            self.draw_ops as f64 / self.draw_runs as f64
        };

        let mut out = String::with_capacity(512);
        let _ = writeln!(
            out,
            "=========================================================================="
        );
        let _ = writeln!(
            out,
            " Vellum Benchmark: {} ({}x{}, warmup={}, measured={})",
            self.name, self.width, self.height, self.warmup_frames, self.measured_frames
        );
        let _ = writeln!(
            out,
            "--------------------------------------------------------------------------"
        );
        let _ = writeln!(
            out,
            " {:<22} {:>12} {:>12} {:>12}",
            "Stage", "p50 (ms)", "p95 (ms)", "p99 (ms)"
        );
        let _ = writeln!(
            out,
            " {:<22} {:>12.3} {:>12.3} {:>12.3}",
            "CPU (layout+record)", self.cpu_p50_ms, self.cpu_p95_ms, self.cpu_p99_ms
        );
        let _ = writeln!(
            out,
            " {:<22} {:>12.3} {:>12.3} {:>12.3}",
            "GPU (render+readback)", self.gpu_p50_ms, self.gpu_p95_ms, self.gpu_p99_ms
        );
        let _ = writeln!(
            out,
            " {:<22} {:>12.3} {:>12.3} {:>12.3}",
            "Total frame", self.total_p50_ms, self.total_p95_ms, self.total_p99_ms
        );
        let _ = writeln!(
            out,
            "--------------------------------------------------------------------------"
        );
        let _ = writeln!(
            out,
            " Batching : {} draw_ops -> {} draw_runs ({:.1}% reduction, {:.1}x ops/run)",
            self.draw_ops, self.draw_runs, reduction_pct, ops_per_run
        );
        let _ = writeln!(
            out,
            " Instances: sdf={}  tex={}  fx={}  custom={}",
            self.sdf_instances, self.tex_instances, self.fx_instances, self.custom_draws
        );
        let _ = writeln!(
            out,
            " DrawList : SoA={} B  vs  Legacy({}B enum)={} B  ->  saved {} B ({:.1}%)",
            self.soa_draw_list_bytes,
            LEGACY_DRAW_CMD_BYTES,
            self.legacy_enum_draw_list_bytes,
            self.memory_savings_bytes,
            self.memory_savings_pct
        );
        let _ = writeln!(
            out,
            "=========================================================================="
        );
        out
    }
}

/// Deterministic headless frame benchmark runner.
pub struct BenchRunner;

impl BenchRunner {
    /// Executes `config.warmup_frames` unmeasured warmup frames followed by
    /// `config.measured_frames` timed frames using [`FontConfig::default()`].
    pub fn run(
        name: impl Into<String>,
        config: BenchConfig,
        theme: Theme,
        build_frame: impl FnMut(&mut HarnessFrame<'_>, usize),
    ) -> BenchReport {
        Self::run_with_font_config(name, config, theme, FontConfig::default(), build_frame)
    }

    /// Executes the benchmark with an explicit [`FontConfig`].
    pub fn run_with_font_config(
        name: impl Into<String>,
        config: BenchConfig,
        theme: Theme,
        font_config: FontConfig,
        mut build_frame: impl FnMut(&mut HarnessFrame<'_>, usize),
    ) -> BenchReport {
        let name = name.into();
        let measured_frames = config.measured_frames.max(1);
        let mut harness = HeadlessHarness::with_config(
            config.width,
            config.height,
            config.scale,
            theme,
            font_config,
        );

        let dt = 1.0 / 60.0;
        for frame_idx in 0..config.warmup_frames {
            harness.advance_time(dt);
            let _ = harness.render_frame(|frame| build_frame(frame, frame_idx));
        }

        let mut cpu_samples = Vec::with_capacity(measured_frames);
        let mut gpu_samples = Vec::with_capacity(measured_frames);
        let mut total_samples = Vec::with_capacity(measured_frames);

        let mut last_width = config.width;
        let mut last_height = config.height;
        let mut last_draw_ops = 0usize;
        let mut last_draw_runs = 0usize;
        let mut last_sdf = 0usize;
        let mut last_tex = 0usize;
        let mut last_fx = 0usize;
        let mut last_custom = 0usize;
        let mut last_soa_bytes = 0usize;

        for i in 0..measured_frames {
            let frame_idx = config.warmup_frames + i;
            harness.advance_time(dt);
            let rendered = harness.render_frame(|frame| build_frame(frame, frame_idx));
            cpu_samples.push(rendered.cpu_ms);
            gpu_samples.push(rendered.gpu_ms);
            total_samples.push(rendered.total_ms());

            last_width = rendered.width;
            last_height = rendered.height;
            last_draw_ops = rendered.draw_ops;
            last_draw_runs = rendered.batch_stats.draw_runs;
            last_sdf = rendered.batch_stats.sdf_instances;
            last_tex = rendered.batch_stats.tex_instances;
            last_fx = rendered.batch_stats.fx_instances;
            last_custom = rendered.batch_stats.custom_draws;
            last_soa_bytes = rendered.draw_list_bytes;
        }

        let legacy_bytes = last_draw_ops.saturating_mul(LEGACY_DRAW_CMD_BYTES);
        let savings_bytes = legacy_bytes.saturating_sub(last_soa_bytes);
        let savings_pct = if legacy_bytes == 0 {
            0.0
        } else {
            (savings_bytes as f64 / legacy_bytes as f64) * 100.0
        };

        BenchReport {
            name,
            width: last_width,
            height: last_height,
            warmup_frames: config.warmup_frames,
            measured_frames,
            cpu_p50_ms: percentile(&cpu_samples, 0.50),
            cpu_p95_ms: percentile(&cpu_samples, 0.95),
            cpu_p99_ms: percentile(&cpu_samples, 0.99),
            gpu_p50_ms: percentile(&gpu_samples, 0.50),
            gpu_p95_ms: percentile(&gpu_samples, 0.95),
            gpu_p99_ms: percentile(&gpu_samples, 0.99),
            total_p50_ms: percentile(&total_samples, 0.50),
            total_p95_ms: percentile(&total_samples, 0.95),
            total_p99_ms: percentile(&total_samples, 0.99),
            draw_ops: last_draw_ops,
            draw_runs: last_draw_runs,
            sdf_instances: last_sdf,
            tex_instances: last_tex,
            fx_instances: last_fx,
            custom_draws: last_custom,
            soa_draw_list_bytes: last_soa_bytes,
            legacy_enum_draw_list_bytes: legacy_bytes,
            memory_savings_bytes: savings_bytes,
            memory_savings_pct: savings_pct,
        }
    }
}

fn percentile(samples: &[f64], p: f64) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    let idx = ((p.clamp(0.0, 1.0) * (sorted.len() - 1) as f64).round() as usize)
        .min(sorted.len() - 1);
    sorted[idx]
}
