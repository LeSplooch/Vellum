//! Fixed-capacity 256-frame rolling telemetry ring buffer computing CPU, GPU,
//! surface acquire, and frame-interval percentiles, jank counts, and 15s flush snapshots.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::surface_recovery::SurfaceErrorKind;

/// Per-frame timing and draw complexity sample fed into [`PerfRing`].
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct FrameSample {
    /// CPU layout + command recording time in milliseconds.
    pub cpu_ms: f32,
    /// GPU render pass submission + present time in milliseconds.
    pub gpu_ms: f32,
    /// Swapchain `get_current_texture()` acquisition time in milliseconds.
    pub acquire_ms: f32,
    /// Number of draw commands submitted in this frame.
    pub cmds: u32,
    /// Number of batched GPU draw runs emitted by the renderer.
    pub runs: u32,
}

impl FrameSample {
    /// Constructs a new [`FrameSample`].
    pub const fn new(cpu_ms: f32, gpu_ms: f32, acquire_ms: f32, cmds: u32, runs: u32) -> Self {
        Self {
            cpu_ms,
            gpu_ms,
            acquire_ms,
            cmds,
            runs,
        }
    }
}

/// Text layout/shaping cache statistics mirrored into [`FrameTelemetrySnapshot`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TextCacheStats {
    pub hits: u64,
    pub misses: u64,
    pub evictions: u64,
}

impl TextCacheStats {
    /// Constructs a [`TextCacheStats`] summary.
    pub const fn new(hits: u64, misses: u64, evictions: u64) -> Self {
        Self {
            hits,
            misses,
            evictions,
        }
    }

    /// Returns cache hit ratio in `[0.0, 1.0]` (or `0.0` when there were no lookups).
    pub fn hit_rate(&self) -> f32 {
        let total = self.hits.saturating_add(self.misses);
        if total == 0 {
            0.0
        } else {
            self.hits as f32 / total as f32
        }
    }

    /// Converts detailed [`vellum_text::TextCacheStats`] into a telemetry summary
    /// combining shaping and glyph cache hit/miss totals alongside eviction counts.
    pub const fn from_engine_stats(stats: vellum_text::TextCacheStats) -> Self {
        Self {
            hits: stats.shape_hits.saturating_add(stats.glyph_hits),
            misses: stats.shape_misses.saturating_add(stats.glyph_misses),
            evictions: stats.evictions,
        }
    }
}

impl From<vellum_text::TextCacheStats> for TextCacheStats {
    fn from(stats: vellum_text::TextCacheStats) -> Self {
        Self::from_engine_stats(stats)
    }
}

/// Aggregated telemetry snapshot flushed from [`PerfRing`] on the 15s cadence or on suspend.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct FrameTelemetrySnapshot {
    pub window_secs: f32,
    pub frames: u32,
    pub jank_16ms: u32,
    pub jank_33ms: u32,
    pub cpu_p50_ms: f32,
    pub cpu_p95_ms: f32,
    pub cpu_p99_ms: f32,
    pub cpu_max_ms: f32,
    pub gpu_p50_ms: f32,
    pub gpu_p95_ms: f32,
    pub gpu_p99_ms: f32,
    pub gpu_max_ms: f32,
    pub acquire_p50_ms: f32,
    pub acquire_p95_ms: f32,
    pub acquire_p99_ms: f32,
    pub acquire_max_ms: f32,
    pub interval_p50_ms: f32,
    pub interval_p95_ms: f32,
    pub interval_p99_ms: f32,
    pub interval_max_ms: f32,
    pub resize_configures: u32,
    pub cmds_avg: f32,
    pub cmds_max: u32,
    pub runs_avg: f32,
    pub runs_max: u32,
    pub atlas_used_pct: f32,
    pub text_cache: TextCacheStats,
    pub surface_lost: u32,
    pub surface_outdated: u32,
    pub surface_timeouts: u32,
    pub surface_other_errors: u32,
    pub viewport_w: f32,
    pub viewport_h: f32,
    pub scale_factor: f32,
}

/// Fixed 256-frame ring buffer tracking CPU/GPU/acquire/interval timing percentiles,
/// jank frame counters (`> 16.7ms` and `> 33.3ms`), draw batch stats, and surface errors.
#[derive(Debug, Clone)]
pub struct PerfRing {
    cpu_ms: [f32; Self::CAPACITY],
    gpu_ms: [f32; Self::CAPACITY],
    acquire_ms: [f32; Self::CAPACITY],
    interval_ms: [f32; Self::CAPACITY],
    count: usize,
    interval_count: usize,
    total_frames: u32,
    jank_16ms: u32,
    jank_33ms: u32,
    cmds_sum: u64,
    cmds_max: u32,
    runs_sum: u64,
    runs_max: u32,
    surface_lost: u32,
    surface_outdated: u32,
    surface_timeouts: u32,
    surface_other_errors: u32,
    resize_configures: u32,
    cpu_max_ms: f32,
    gpu_max_ms: f32,
    acquire_max_ms: f32,
    interval_max_ms: f32,
    window_start: Instant,
    last_frame_at: Option<Instant>,
}

impl Default for PerfRing {
    fn default() -> Self {
        Self::new(Instant::now())
    }
}

impl PerfRing {
    /// Fixed number of most-recent frame samples stored for percentile calculation.
    pub const CAPACITY: usize = 256;
    /// Default periodic flush interval (`15s`).
    pub const FLUSH_INTERVAL: Duration = Duration::from_secs(15);
    /// Single-frame jank threshold at 60 Hz (`> 16.7ms`).
    pub const JANK_16MS_THRESHOLD: f32 = 16.7;
    /// Double-frame jank threshold (`> 33.3ms`).
    pub const JANK_33MS_THRESHOLD: f32 = 33.3;

    /// Creates a new [`PerfRing`] anchored at `now`.
    pub fn new(now: Instant) -> Self {
        Self {
            cpu_ms: [0.0; Self::CAPACITY],
            gpu_ms: [0.0; Self::CAPACITY],
            acquire_ms: [0.0; Self::CAPACITY],
            interval_ms: [0.0; Self::CAPACITY],
            count: 0,
            interval_count: 0,
            total_frames: 0,
            jank_16ms: 0,
            jank_33ms: 0,
            cmds_sum: 0,
            cmds_max: 0,
            runs_sum: 0,
            runs_max: 0,
            surface_lost: 0,
            surface_outdated: 0,
            surface_timeouts: 0,
            surface_other_errors: 0,
            resize_configures: 0,
            cpu_max_ms: 0.0,
            gpu_max_ms: 0.0,
            acquire_max_ms: 0.0,
            interval_max_ms: 0.0,
            window_start: now,
            last_frame_at: None,
        }
    }

    /// Creates a new [`PerfRing`] anchored at [`Instant::now`].
    pub fn new_now() -> Self {
        Self::new(Instant::now())
    }

    /// Returns total frames recorded in the current flush window.
    pub const fn total_frames(&self) -> u32 {
        self.total_frames
    }

    /// Returns the number of samples currently stored in the ring (`<= 256`).
    pub fn buffered_frames(&self) -> usize {
        self.count.min(Self::CAPACITY)
    }

    /// Records a [`FrameSample`] using an explicit timestamp `now` for deterministic testing.
    pub fn record_at(&mut self, sample: FrameSample, now: Instant) {
        let cpu = sanitize_ms(sample.cpu_ms);
        let gpu = sanitize_ms(sample.gpu_ms);
        let acquire = sanitize_ms(sample.acquire_ms);

        if let Some(prev) = self.last_frame_at {
            let iv = now.saturating_duration_since(prev).as_secs_f32() * 1000.0;
            let iv_idx = self.interval_count % Self::CAPACITY;
            self.interval_ms[iv_idx] = iv;
            self.interval_count += 1;
            if iv > self.interval_max_ms {
                self.interval_max_ms = iv;
            }
        }
        self.last_frame_at = Some(now);

        let idx = self.count % Self::CAPACITY;
        self.cpu_ms[idx] = cpu;
        self.gpu_ms[idx] = gpu;
        self.acquire_ms[idx] = acquire;
        self.count += 1;
        self.total_frames = self.total_frames.saturating_add(1);

        if cpu > self.cpu_max_ms {
            self.cpu_max_ms = cpu;
        }
        if gpu > self.gpu_max_ms {
            self.gpu_max_ms = gpu;
        }
        if acquire > self.acquire_max_ms {
            self.acquire_max_ms = acquire;
        }

        let total_ms = cpu + gpu;
        if total_ms > Self::JANK_16MS_THRESHOLD {
            self.jank_16ms = self.jank_16ms.saturating_add(1);
        }
        if total_ms > Self::JANK_33MS_THRESHOLD {
            self.jank_33ms = self.jank_33ms.saturating_add(1);
        }

        self.cmds_sum = self.cmds_sum.saturating_add(sample.cmds as u64);
        if sample.cmds > self.cmds_max {
            self.cmds_max = sample.cmds;
        }
        self.runs_sum = self.runs_sum.saturating_add(sample.runs as u64);
        if sample.runs > self.runs_max {
            self.runs_max = sample.runs;
        }
    }

    /// Records a [`FrameSample`] stamped with [`Instant::now`].
    pub fn record(&mut self, sample: FrameSample) {
        self.record_at(sample, Instant::now());
    }

    /// Increments the surface error counter for `kind`.
    pub fn record_surface_error(&mut self, kind: SurfaceErrorKind) {
        match kind {
            SurfaceErrorKind::Lost => self.surface_lost = self.surface_lost.saturating_add(1),
            SurfaceErrorKind::Outdated => {
                self.surface_outdated = self.surface_outdated.saturating_add(1);
            }
            SurfaceErrorKind::Timeout => {
                self.surface_timeouts = self.surface_timeouts.saturating_add(1);
            }
            SurfaceErrorKind::OutOfMemory | SurfaceErrorKind::Other => {
                self.surface_other_errors = self.surface_other_errors.saturating_add(1);
            }
        }
    }

    /// Increments the swapchain resize/reconfigure counter.
    pub fn record_resize_configure(&mut self) {
        self.resize_configures = self.resize_configures.saturating_add(1);
    }

    /// Returns `true` when at least `15s` have elapsed since the start of the current window.
    pub fn should_flush(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.window_start) >= Self::FLUSH_INTERVAL
    }

    /// Computes a percentile in `[0.0, 1.0]` using nearest-rank indexing over `buf`.
    fn percentile(buf: &mut [f32], p: f32) -> f32 {
        if buf.is_empty() {
            return 0.0;
        }
        buf.sort_by(f32::total_cmp);
        let idx = (((buf.len() - 1) as f32) * p.clamp(0.0, 1.0)).round() as usize;
        buf[idx.min(buf.len() - 1)]
    }

    /// Flushes and resets the ring buffer at an explicit timestamp `now`, returning `None`
    /// when zero frames were recorded in the window.
    pub fn flush_snapshot_at(
        &mut self,
        now: Instant,
        atlas_used_pct: f32,
        text_cache: TextCacheStats,
        viewport_w: f32,
        viewport_h: f32,
        scale_factor: f32,
    ) -> Option<FrameTelemetrySnapshot> {
        if self.total_frames == 0 {
            self.window_start = now;
            return None;
        }

        let n = self.count.min(Self::CAPACITY);
        let iv_n = self.interval_count.min(Self::CAPACITY);
        let mut cpu = self.cpu_ms[..n].to_vec();
        let mut gpu = self.gpu_ms[..n].to_vec();
        let mut acq = self.acquire_ms[..n].to_vec();
        let mut iv = self.interval_ms[..iv_n].to_vec();
        let frames = self.total_frames;

        let snap = FrameTelemetrySnapshot {
            window_secs: now.saturating_duration_since(self.window_start).as_secs_f32(),
            frames,
            jank_16ms: self.jank_16ms,
            jank_33ms: self.jank_33ms,
            cpu_p50_ms: Self::percentile(&mut cpu, 0.50),
            cpu_p95_ms: Self::percentile(&mut cpu, 0.95),
            cpu_p99_ms: Self::percentile(&mut cpu, 0.99),
            cpu_max_ms: self.cpu_max_ms,
            gpu_p50_ms: Self::percentile(&mut gpu, 0.50),
            gpu_p95_ms: Self::percentile(&mut gpu, 0.95),
            gpu_p99_ms: Self::percentile(&mut gpu, 0.99),
            gpu_max_ms: self.gpu_max_ms,
            acquire_p50_ms: Self::percentile(&mut acq, 0.50),
            acquire_p95_ms: Self::percentile(&mut acq, 0.95),
            acquire_p99_ms: Self::percentile(&mut acq, 0.99),
            acquire_max_ms: self.acquire_max_ms,
            interval_p50_ms: Self::percentile(&mut iv, 0.50),
            interval_p95_ms: Self::percentile(&mut iv, 0.95),
            interval_p99_ms: Self::percentile(&mut iv, 0.99),
            interval_max_ms: self.interval_max_ms,
            resize_configures: self.resize_configures,
            cmds_avg: self.cmds_sum as f32 / frames.max(1) as f32,
            cmds_max: self.cmds_max,
            runs_avg: self.runs_sum as f32 / frames.max(1) as f32,
            runs_max: self.runs_max,
            atlas_used_pct: if atlas_used_pct.is_finite() {
                atlas_used_pct.clamp(0.0, 100.0)
            } else {
                0.0
            },
            text_cache,
            surface_lost: self.surface_lost,
            surface_outdated: self.surface_outdated,
            surface_timeouts: self.surface_timeouts,
            surface_other_errors: self.surface_other_errors,
            viewport_w,
            viewport_h,
            scale_factor,
        };

        *self = Self::new(now);
        Some(snap)
    }

    /// Flushes and resets the ring buffer using [`Instant::now`].
    pub fn flush_snapshot(
        &mut self,
        atlas_used_pct: f32,
        text_cache: TextCacheStats,
        viewport_w: f32,
        viewport_h: f32,
        scale_factor: f32,
    ) -> Option<FrameTelemetrySnapshot> {
        self.flush_snapshot_at(
            Instant::now(),
            atlas_used_pct,
            text_cache,
            viewport_w,
            viewport_h,
            scale_factor,
        )
    }
}

fn sanitize_ms(v: f32) -> f32 {
    if v.is_finite() && v >= 0.0 { v } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perf_ring_computes_percentiles_jank_and_resets_on_flush() {
        let t0 = Instant::now();
        let mut ring = PerfRing::new(t0);

        // Empty window flushes to None.
        assert!(!ring.should_flush(t0 + Duration::from_secs(14)));
        assert!(ring.should_flush(t0 + Duration::from_secs(15)));
        assert!(
            ring.flush_snapshot_at(t0 + Duration::from_secs(15), 25.0, TextCacheStats::default(), 1280.0, 720.0, 2.0)
                .is_none()
        );

        // Record 101 frames: cpu = 0.0..=100.0 ms, gpu = 0.0..=10.0 ms, acquire = 1.0 ms.
        // Every frame spaced 16ms apart, except frame 100 spaced 50ms.
        let t_start = t0 + Duration::from_secs(15);
        let mut ts = t_start;
        for i in 0..=100u32 {
            if i > 0 {
                ts += if i == 100 {
                    Duration::from_millis(50)
                } else {
                    Duration::from_millis(16)
                };
            }
            ring.record_at(
                FrameSample::new(i as f32, (i as f32) * 0.1, 1.0 + (i as f32) * 0.02, 100 + i, 4 + (i % 5)),
                ts,
            );
        }
        ring.record_surface_error(SurfaceErrorKind::Lost);
        ring.record_surface_error(SurfaceErrorKind::Outdated);
        ring.record_surface_error(SurfaceErrorKind::Timeout);
        ring.record_surface_error(SurfaceErrorKind::OutOfMemory);
        ring.record_resize_configure();

        let text_stats = TextCacheStats::new(900, 100, 12);
        assert!((text_stats.hit_rate() - 0.9).abs() < 1e-6);

        let snap = ring
            .flush_snapshot_at(t_start + Duration::from_secs(15), 42.5, text_stats, 1280.0, 760.0, 2.0)
            .expect("snapshot expected");

        assert_eq!(snap.frames, 101);
        assert!((snap.window_secs - 15.0).abs() < 1e-3);
        assert!((snap.cpu_p50_ms - 50.0).abs() < 1e-4);
        assert!((snap.cpu_p95_ms - 95.0).abs() < 1e-4);
        assert!((snap.cpu_p99_ms - 99.0).abs() < 1e-4);
        assert!((snap.cpu_max_ms - 100.0).abs() < 1e-4);
        assert!((snap.gpu_p50_ms - 5.0).abs() < 1e-4);
        assert!((snap.gpu_p95_ms - 9.5).abs() < 1e-4);
        assert!((snap.gpu_p99_ms - 9.9).abs() < 1e-4);
        assert!((snap.gpu_max_ms - 10.0).abs() < 1e-4);
        assert!((snap.acquire_p50_ms - 2.0).abs() < 1e-4);
        assert!((snap.acquire_max_ms - 3.0).abs() < 1e-4);
        assert!((snap.interval_p50_ms - 16.0).abs() < 1e-3);
        assert!((snap.interval_max_ms - 50.0).abs() < 1e-3);

        // cpu + gpu = 1.1 * i:
        // > 16.7ms for i >= 16 => 16..=100 = 85 frames
        // > 33.3ms for i >= 31 => 31..=100 = 70 frames
        assert_eq!(snap.jank_16ms, 85);
        assert_eq!(snap.jank_33ms, 70);

        assert!((snap.cmds_avg - 150.0).abs() < 1e-4);
        assert_eq!(snap.cmds_max, 200);
        assert_eq!(snap.runs_max, 8);
        assert_eq!(snap.resize_configures, 1);
        assert_eq!(snap.surface_lost, 1);
        assert_eq!(snap.surface_outdated, 1);
        assert_eq!(snap.surface_timeouts, 1);
        assert_eq!(snap.surface_other_errors, 1);
        assert_eq!(snap.text_cache, text_stats);
        assert_eq!(snap.atlas_used_pct, 42.5);
        assert_eq!(snap.viewport_w, 1280.0);
        assert_eq!(snap.viewport_h, 760.0);
        assert_eq!(snap.scale_factor, 2.0);

        // Flush resets the ring cleanly.
        assert_eq!(ring.total_frames(), 0);
        assert_eq!(ring.buffered_frames(), 0);
        assert!(!ring.should_flush(t_start + Duration::from_secs(20)));
    }

    #[test]
    fn perf_ring_wraps_cleanly_past_256_frames_and_preserves_totals() {
        let t0 = Instant::now();
        let mut ring = PerfRing::new(t0);

        // Push 300 frames: first 10 frames are slow (40ms), remaining 290 frames are fast (2ms).
        for i in 0..300u32 {
            let cpu = if i < 10 { 40.0 } else { 2.0 };
            ring.record_at(
                FrameSample::new(cpu, 1.0, 0.5, 20, 2),
                t0 + Duration::from_millis(i as u64 * 16),
            );
        }

        assert_eq!(ring.total_frames(), 300);
        assert_eq!(ring.buffered_frames(), PerfRing::CAPACITY);

        let snap = ring
            .flush_snapshot_at(
                t0 + Duration::from_secs(15),
                10.0,
                TextCacheStats::default(),
                800.0,
                600.0,
                1.0,
            )
            .unwrap();

        assert_eq!(snap.frames, 300);
        assert_eq!(snap.jank_16ms, 10);
        assert_eq!(snap.jank_33ms, 10);
        assert_eq!(snap.cpu_max_ms, 40.0);
        // Latest 256 samples are all 2.0ms -> percentiles reflect recent steady-state!
        assert_eq!(snap.cpu_p50_ms, 2.0);
        assert_eq!(snap.cpu_p99_ms, 2.0);
    }

    #[test]
    fn perf_ring_sanitizes_non_finite_timings_and_serializes_snapshot() {
        let t0 = Instant::now();
        let mut ring = PerfRing::new(t0);
        ring.record_at(
            FrameSample::new(f32::NAN, -5.0, f32::INFINITY, 10, 1),
            t0,
        );
        ring.record_at(
            FrameSample::new(4.0, 2.0, 0.5, 20, 2),
            t0 + Duration::from_millis(16),
        );

        let snap = ring
            .flush_snapshot_at(
                t0 + Duration::from_secs(15),
                f32::NAN,
                TextCacheStats::default(),
                1000.0,
                700.0,
                1.5,
            )
            .unwrap();
        assert_eq!(snap.cpu_max_ms, 4.0);
        assert_eq!(snap.gpu_max_ms, 2.0);
        assert_eq!(snap.acquire_max_ms, 0.5);
        assert_eq!(snap.atlas_used_pct, 0.0);
        assert_eq!(snap.jank_16ms, 0);
        assert_eq!(TextCacheStats::default().hit_rate(), 0.0);

        let json = serde_json::to_string(&snap).unwrap();
        let round: FrameTelemetrySnapshot = serde_json::from_str(&json).unwrap();
        assert_eq!(round, snap);
    }

    #[test]
    fn text_engine_cache_stats_convert_into_perf_ring_telemetry() {
        let engine_stats = vellum_text::TextCacheStats {
            shape_hits: 180,
            shape_misses: 20,
            glyph_hits: 720,
            glyph_misses: 80,
            culled_draws: 45,
            evictions: 7,
        };
        let converted: TextCacheStats = engine_stats.into();
        assert_eq!(converted.hits, 900);
        assert_eq!(converted.misses, 100);
        assert_eq!(converted.evictions, 7);
        assert!((converted.hit_rate() - 0.9).abs() < 1e-6);

        let t0 = Instant::now();
        let mut ring = PerfRing::new(t0);
        ring.record_at(FrameSample::new(3.0, 1.5, 0.4, 42, 4), t0);
        let snap = ring
            .flush_snapshot_at(
                t0 + Duration::from_secs(15),
                12.5,
                converted,
                1280.0,
                760.0,
                1.0,
            )
            .expect("snapshot");
        assert_eq!(snap.text_cache, converted);
    }
}
