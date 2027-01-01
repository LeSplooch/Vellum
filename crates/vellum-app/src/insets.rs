//! Safe-area & keyboard inset merging, dynamic display refresh-rate frame intervals,
//! and zero-idle redraw deadline scheduling across desktop, Android, and iOS.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use vellum_core::{Edges, Rect, Size};
use vellum_platform::Insets as PlatformInsets;
use winit::event_loop::ControlFlow;

/// Lower clamp bound for [`display_min_frame_interval`] (`4.0ms`, ~250 Hz ceiling).
pub const MIN_FRAME_INTERVAL: Duration = Duration::from_millis(4);
/// Upper clamp bound for [`display_min_frame_interval`] (`16.7ms`, ~60 Hz floor including 59.94 Hz).
pub const MAX_FRAME_INTERVAL: Duration = Duration::from_micros(16_700);
/// Fallback frame interval used when the OS does not report a monitor refresh rate (`8.333ms` / 120 Hz).
pub const FALLBACK_FRAME_INTERVAL: Duration = Duration::from_micros(8_333);

/// Merges base safe-area insets with a dynamic docked soft-keyboard bottom inset
/// without clobbering `base.bottom` (`bottom = base.bottom.max(keyboard_bottom)`).
///
/// Negative or non-finite inputs are sanitized to `0.0`.
pub fn merge_safe_and_keyboard_insets(base: Edges, keyboard_bottom: f32) -> Edges {
    let top = sanitize_non_neg(base.top);
    let right = sanitize_non_neg(base.right);
    let bottom = sanitize_non_neg(base.bottom).max(sanitize_non_neg(keyboard_bottom));
    let left = sanitize_non_neg(base.left);
    Edges::new(top, right, bottom, left)
}

/// Physical-pixel `(left, top, right, bottom)` safe-area + keyboard merge helper.
pub const fn merge_physical_insets_px(
    base: (i32, i32, i32, i32),
    keyboard_bottom_px: i32,
) -> (i32, i32, i32, i32) {
    let l = if base.0 > 0 { base.0 } else { 0 };
    let t = if base.1 > 0 { base.1 } else { 0 };
    let r = if base.2 > 0 { base.2 } else { 0 };
    let base_b = if base.3 > 0 { base.3 } else { 0 };
    let kb_b = if keyboard_bottom_px > 0 {
        keyboard_bottom_px
    } else {
        0
    };
    let b = if base_b >= kb_b { base_b } else { kb_b };
    (l, t, r, b)
}

/// Tracks base safe-area insets and soft-keyboard bottom occlusion independently so
/// updating one never clobbers the other (critical on iOS and Android).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct MergedInsets {
    pub safe_area: Edges,
    pub keyboard_bottom: f32,
}

impl MergedInsets {
    /// Creates a [`MergedInsets`] container with sanitized non-negative edges.
    pub fn new(safe_area: Edges, keyboard_bottom: f32) -> Self {
        Self {
            safe_area: Edges::new(
                sanitize_non_neg(safe_area.top),
                sanitize_non_neg(safe_area.right),
                sanitize_non_neg(safe_area.bottom),
                sanitize_non_neg(safe_area.left),
            ),
            keyboard_bottom: sanitize_non_neg(keyboard_bottom),
        }
    }

    /// Converts `vellum_platform::Insets` and keyboard height (dividing by `scale_factor`
    /// when platform coordinates are in physical pixels; pass `1.0` if already logical dp).
    pub fn from_platform(
        safe_area: PlatformInsets,
        keyboard_bottom: f32,
        scale_factor: f32,
    ) -> Self {
        let s = if scale_factor.is_finite() && scale_factor > 0.0 {
            scale_factor.max(0.5)
        } else {
            1.0
        };
        Self::new(
            Edges::new(
                safe_area.top / s,
                safe_area.right / s,
                safe_area.bottom / s,
                safe_area.left / s,
            ),
            keyboard_bottom / s,
        )
    }

    /// Converts physical `(left, top, right, bottom)` safe insets and keyboard height to logical dp.
    pub fn from_physical_px(
        base_px: (i32, i32, i32, i32),
        keyboard_bottom_px: i32,
        scale_factor: f32,
    ) -> Self {
        let s = if scale_factor.is_finite() && scale_factor > 0.0 {
            scale_factor.max(0.5)
        } else {
            1.0
        };
        Self::new(
            Edges::new(
                base_px.1.max(0) as f32 / s,
                base_px.2.max(0) as f32 / s,
                base_px.3.max(0) as f32 / s,
                base_px.0.max(0) as f32 / s,
            ),
            keyboard_bottom_px.max(0) as f32 / s,
        )
    }

    /// Updates base safe-area insets while preserving any active `keyboard_bottom`.
    pub fn set_safe_area(&mut self, safe_area: Edges) {
        self.safe_area = Edges::new(
            sanitize_non_neg(safe_area.top),
            sanitize_non_neg(safe_area.right),
            sanitize_non_neg(safe_area.bottom),
            sanitize_non_neg(safe_area.left),
        );
    }

    /// Updates the docked keyboard bottom inset while preserving `safe_area`.
    pub fn set_keyboard_bottom(&mut self, keyboard_bottom: f32) {
        self.keyboard_bottom = sanitize_non_neg(keyboard_bottom);
    }

    /// Computes effective merged insets (`bottom = safe_area.bottom.max(keyboard_bottom)`).
    pub fn effective(&self) -> Edges {
        merge_safe_and_keyboard_insets(self.safe_area, self.keyboard_bottom)
    }

    /// Computes the safe interactive viewport inside `logical_size`, guaranteeing
    /// width and height are at least `1.0` dp.
    pub fn safe_viewport(&self, logical_size: Size) -> Rect {
        let eff = self.effective();
        let w = (logical_size.width - eff.left - eff.right).max(1.0);
        let h = (logical_size.height - eff.top - eff.bottom).max(1.0);
        Rect::new(eff.left, eff.top, w, h)
    }
}

/// Computes the minimum frame pacing interval from a monitor's reported refresh rate
/// in millihertz (e.g. `60_000` for 60 Hz, `144_000` for 144 Hz, `240_000` for 240 Hz).
///
/// Dynamically adapts to the display instead of hardcoding 120 Hz, clamped to
/// `4.0ms..=16.7ms` (250 Hz ceiling .. ~60 Hz floor). Returns [`FALLBACK_FRAME_INTERVAL`]
/// when `refresh_rate_millihertz` is `None` or `0`.
pub fn display_min_frame_interval(refresh_rate_millihertz: Option<u32>) -> Duration {
    let raw = match refresh_rate_millihertz.filter(|&mhz| mhz > 0) {
        Some(mhz) => {
            let hz = (mhz as f64 / 1000.0).max(1.0);
            Duration::from_secs_f64(1.0 / hz)
        }
        None => FALLBACK_FRAME_INTERVAL,
    };
    raw.clamp(MIN_FRAME_INTERVAL, MAX_FRAME_INTERVAL)
}

/// Outcome returned by [`RedrawSchedule::plan_wait`] for the `winit` event loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedrawDecision {
    /// Sleep indefinitely until an input, window, or [`crate::WakeProxy`] event arrives.
    Wait,
    /// Sleep until the given monotonic deadline.
    WaitUntil(Instant),
    /// Request an immediate redraw and return to `ControlFlow::Wait`.
    RedrawNow,
}

impl RedrawDecision {
    /// Converts this decision into the corresponding `winit::event_loop::ControlFlow`.
    pub const fn control_flow(self) -> ControlFlow {
        match self {
            Self::Wait | Self::RedrawNow => ControlFlow::Wait,
            Self::WaitUntil(deadline) => ControlFlow::WaitUntil(deadline),
        }
    }
}

/// Zero-idle frame scheduling and deadline computation for desktop, Android, and iOS runners.
#[derive(Debug, Clone, Copy)]
pub struct RedrawSchedule {
    last_draw_at: Instant,
    last_ambient_draw: Instant,
}

impl RedrawSchedule {
    /// Polling cadence while a touch finger is held down (supports long-press recognition).
    pub const TOUCH_HELD_INTERVAL: Duration = Duration::from_millis(32);
    /// Early wake tolerance for iOS `CFRunLoopTimer` so `winit`'s `EventLoopWaker` never stalls.
    pub const IOS_TIMER_WAKE_TOLERANCE: Duration = Duration::from_millis(1);
    /// Default ambient continuous-FX refresh frequency (`30.0` Hz).
    pub const DEFAULT_CONTINUOUS_FX_HZ: f32 = 30.0;

    /// Creates a new schedule anchored at `now`.
    pub const fn new(now: Instant) -> Self {
        Self {
            last_draw_at: now,
            last_ambient_draw: now,
        }
    }

    /// Creates a new schedule anchored at [`Instant::now`].
    pub fn new_now() -> Self {
        Self::new(Instant::now())
    }

    /// Records that a frame was presented at `now`.
    pub fn mark_drawn(&mut self, now: Instant) {
        self.last_draw_at = now;
        self.last_ambient_draw = now;
    }

    /// Returns the timestamp of the most recent presented frame.
    pub const fn last_draw_at(&self) -> Instant {
        self.last_draw_at
    }

    /// Returns the timestamp of the most recent ambient/FX draw.
    pub const fn last_ambient_draw(&self) -> Instant {
        self.last_ambient_draw
    }

    /// Converts a continuous FX frequency in Hz into its frame interval (clamped to `1..=240` Hz;
    /// invalid/non-positive values default to `30.0` Hz).
    pub fn continuous_fx_interval(fx_hz: f32) -> Duration {
        let hz = if fx_hz.is_finite() && fx_hz > 0.0 {
            (fx_hz as f64).clamp(1.0, 240.0)
        } else {
            Self::DEFAULT_CONTINUOUS_FX_HZ as f64
        };
        Duration::from_secs_f64(1.0 / hz)
    }

    /// Computes the earliest upcoming redraw deadline relative to `now`, or `None` when
    /// completely idle (preserving zero-idle `ControlFlow::Wait`).
    ///
    /// Preserves:
    /// - Zero-idle (`None`) when `!animating && !continuous_fx && !touch_held && app_deadline.is_none()`.
    /// - Dynamic animation pacing (`now + min_interval`).
    /// - Continuous FX cadence (`now + 1/fx_hz`, defaulting to 30 Hz / ~33.3ms).
    /// - Touch-held long-press cadence (`now + 32ms`).
    /// - Exact unquantized `app_deadline` (e.g. animated image frame boundaries).
    #[allow(clippy::too_many_arguments)]
    pub fn compute_next_deadline(
        now: Instant,
        animating: bool,
        continuous_fx: bool,
        touch_held: bool,
        app_deadline: Option<Instant>,
        min_interval: Duration,
        fx_hz: f32,
    ) -> Option<Instant> {
        let mut earliest: Option<Instant> = None;
        let mut consider = |dl: Instant| {
            earliest = Some(match earliest {
                Some(cur) => cur.min(dl),
                None => dl,
            });
        };

        if animating {
            consider(now + min_interval);
        }
        if continuous_fx {
            consider(now + Self::continuous_fx_interval(fx_hz));
        }
        if touch_held {
            consider(now + Self::TOUCH_HELD_INTERVAL);
        }
        if let Some(dl) = app_deadline {
            consider(dl);
        }

        earliest
    }

    /// Converts an optional deadline from [`Self::compute_next_deadline`] into `ControlFlow`.
    pub const fn control_flow_for_deadline(deadline: Option<Instant>) -> ControlFlow {
        match deadline {
            Some(dl) => ControlFlow::WaitUntil(dl),
            None => ControlFlow::Wait,
        }
    }

    /// Desktop / Android `about_to_wait` planner honoring focus, active surface, Mailbox
    /// frame-rate capping, continuous FX cadence, touch-held polling, and exact app deadlines.
    #[allow(clippy::too_many_arguments)]
    pub fn plan_wait(
        &self,
        now: Instant,
        window_focused: bool,
        has_surface: bool,
        pending_resize: bool,
        springs_or_dirty: bool,
        using_mailbox: bool,
        min_interval: Duration,
        continuous_fx: bool,
        fx_hz: f32,
        app_deadline: Option<Instant>,
        touch_held: bool,
    ) -> RedrawDecision {
        if !window_focused || !has_surface {
            return RedrawDecision::Wait;
        }
        if pending_resize {
            return RedrawDecision::RedrawNow;
        }
        if springs_or_dirty {
            if using_mailbox {
                let next = self.last_draw_at + min_interval;
                if now >= next {
                    return RedrawDecision::RedrawNow;
                }
                return RedrawDecision::WaitUntil(next);
            }
            return RedrawDecision::RedrawNow;
        }

        let mut earliest: Option<Instant> = None;
        let mut consider = |dl: Instant| {
            earliest = Some(match earliest {
                Some(cur) => cur.min(dl),
                None => dl,
            });
        };

        if continuous_fx {
            consider(self.last_ambient_draw + Self::continuous_fx_interval(fx_hz));
        }
        if let Some(dl) = app_deadline {
            consider(dl);
        }
        if touch_held {
            consider(now + Self::TOUCH_HELD_INTERVAL);
        }

        match earliest {
            Some(next) if now >= next => {
                if using_mailbox {
                    let capped = self.last_draw_at + min_interval;
                    if now < capped {
                        return RedrawDecision::WaitUntil(capped);
                    }
                }
                RedrawDecision::RedrawNow
            }
            Some(next) => RedrawDecision::WaitUntil(next),
            None => RedrawDecision::Wait,
        }
    }

    /// Decides whether the iOS runner should render immediately inside `about_to_wait`,
    /// accounting for `1ms` `CFRunLoopTimer` early-wake tolerance.
    #[allow(clippy::too_many_arguments)]
    pub fn ios_should_draw_now(
        &self,
        now: Instant,
        window_focused: bool,
        has_surface: bool,
        explicit_redraw: bool,
        pending_resize: bool,
        dirty: bool,
        springs_active: bool,
        min_interval: Duration,
        continuous_fx: bool,
        fx_hz: f32,
        app_deadline: Option<Instant>,
        touch_held: bool,
    ) -> bool {
        if !window_focused || !has_surface {
            return false;
        }
        if explicit_redraw || pending_resize || dirty {
            return true;
        }
        let due_now = now + Self::IOS_TIMER_WAKE_TOLERANCE;
        if springs_active && due_now >= self.last_draw_at + min_interval {
            return true;
        }
        if continuous_fx && due_now >= self.last_ambient_draw + Self::continuous_fx_interval(fx_hz)
        {
            return true;
        }
        if let Some(dl) = app_deadline
            && due_now >= dl
        {
            return true;
        }
        if touch_held && due_now >= self.last_draw_at + Self::TOUCH_HELD_INTERVAL {
            return true;
        }
        false
    }

    /// Computes post-frame `ControlFlow` for iOS `about_to_wait`, clamping `WaitUntil`
    /// forward by at least `1ms` so `winit`'s `EventLoopWaker` always re-arms `CFRunLoopTimer`.
    #[allow(clippy::too_many_arguments)]
    pub fn ios_next_control_flow(
        &self,
        now: Instant,
        window_focused: bool,
        has_surface: bool,
        explicit_redraw: bool,
        pending_resize: bool,
        dirty: bool,
        springs_active: bool,
        min_interval: Duration,
        continuous_fx: bool,
        fx_hz: f32,
        app_deadline: Option<Instant>,
        touch_held: bool,
    ) -> ControlFlow {
        if !window_focused || !has_surface {
            return ControlFlow::Wait;
        }
        let mut earliest: Option<Instant> = None;
        let mut consider = |dl: Instant| {
            earliest = Some(match earliest {
                Some(cur) => cur.min(dl),
                None => dl,
            });
        };
        if explicit_redraw || pending_resize || dirty || springs_active {
            consider(self.last_draw_at + min_interval);
        }
        if continuous_fx {
            consider(self.last_ambient_draw + Self::continuous_fx_interval(fx_hz));
        }
        if let Some(dl) = app_deadline {
            consider(dl);
        }
        if touch_held {
            consider(self.last_draw_at + Self::TOUCH_HELD_INTERVAL);
        }
        match earliest {
            Some(next) => ControlFlow::WaitUntil(next.max(now + Self::IOS_TIMER_WAKE_TOLERANCE)),
            None => ControlFlow::Wait,
        }
    }
}

fn sanitize_non_neg(v: f32) -> f32 {
    if v.is_finite() && v > 0.0 { v } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_safe_and_keyboard_insets_preserves_base_and_sanitizes() {
        let base = Edges::new(48.0, 12.0, 34.0, 8.0);
        assert_eq!(merge_safe_and_keyboard_insets(base, 0.0), base);
        assert_eq!(merge_safe_and_keyboard_insets(base, 20.0), base);
        assert_eq!(
            merge_safe_and_keyboard_insets(base, 310.0),
            Edges::new(48.0, 12.0, 310.0, 8.0)
        );
        assert_eq!(
            merge_safe_and_keyboard_insets(Edges::new(-5.0, f32::NAN, 40.0, f32::INFINITY), -10.0),
            Edges::new(0.0, 0.0, 40.0, 0.0)
        );
        assert_eq!(merge_physical_insets_px((-4, 48, 12, 40), 720), (0, 48, 12, 720));

        // MergedInsets preserves keyboard inset across safe-area refreshes and restores base on hide.
        let mut merged = MergedInsets::new(Edges::new(48.0, 0.0, 34.0, 0.0), 0.0);
        merged.set_keyboard_bottom(320.0);
        assert_eq!(merged.effective().bottom, 320.0);
        merged.set_safe_area(Edges::new(52.0, 0.0, 34.0, 0.0));
        assert_eq!(merged.effective(), Edges::new(52.0, 0.0, 320.0, 0.0));
        merged.set_keyboard_bottom(0.0);
        assert_eq!(merged.effective(), Edges::new(52.0, 0.0, 34.0, 0.0));

        let vp = merged.safe_viewport(Size::new(390.0, 844.0));
        assert_eq!(vp, Rect::new(0.0, 52.0, 390.0, 758.0));

        // Platform bridge conversion scales physical px cleanly.
        let from_plat = MergedInsets::from_platform(
            PlatformInsets::new(96.0, 0.0, 68.0, 0.0),
            600.0,
            2.0,
        );
        assert_eq!(from_plat.effective(), Edges::new(48.0, 0.0, 300.0, 0.0));
    }

    #[test]
    fn display_min_frame_interval_adapts_across_refresh_rates() {
        let approx_ms = |d: Duration, expected_ms: f64| {
            let actual_ms = d.as_secs_f64() * 1000.0;
            assert!(
                (actual_ms - expected_ms).abs() < 0.05,
                "expected ~{expected_ms}ms, got {actual_ms}ms"
            );
        };

        // 59.94 Hz (common NTSC monitor) stays just under 16.7ms ceiling without clamping
        approx_ms(display_min_frame_interval(Some(59_940)), 16.683);
        // 60 Hz -> ~16.67ms
        approx_ms(display_min_frame_interval(Some(60_000)), 16.667);
        // 120 Hz -> ~8.33ms
        approx_ms(display_min_frame_interval(Some(120_000)), 8.333);
        // 144 Hz -> ~6.94ms
        approx_ms(display_min_frame_interval(Some(144_000)), 6.944);
        // 240 Hz -> ~4.17ms
        approx_ms(display_min_frame_interval(Some(240_000)), 4.167);
        // 360 Hz -> clamped to 4.0ms ceiling
        assert_eq!(display_min_frame_interval(Some(360_000)), MIN_FRAME_INTERVAL);
        // 30 Hz -> clamped to 16.7ms floor
        assert_eq!(display_min_frame_interval(Some(30_000)), MAX_FRAME_INTERVAL);
        // None / 0 -> fallback 8.333ms inside [4.0ms, 16.7ms]
        assert_eq!(display_min_frame_interval(None), FALLBACK_FRAME_INTERVAL);
        assert_eq!(display_min_frame_interval(Some(0)), FALLBACK_FRAME_INTERVAL);
    }

    #[test]
    fn redraw_schedule_preserves_zero_idle_and_exact_deadlines() {
        let t0 = Instant::now();
        let iv_144 = display_min_frame_interval(Some(144_000));

        // Zero-idle -> None -> ControlFlow::Wait
        let idle = RedrawSchedule::compute_next_deadline(t0, false, false, false, None, iv_144, 30.0);
        assert_eq!(idle, None);
        assert_eq!(RedrawSchedule::control_flow_for_deadline(idle), ControlFlow::Wait);

        // Animating uses dynamic monitor min_interval
        assert_eq!(
            RedrawSchedule::compute_next_deadline(t0, true, false, false, None, iv_144, 30.0),
            Some(t0 + iv_144)
        );

        // Continuous FX at 30 Hz -> ~33.33ms
        let fx_dl = RedrawSchedule::compute_next_deadline(t0, false, true, false, None, iv_144, 30.0)
            .unwrap();
        let fx_ms = fx_dl.duration_since(t0).as_secs_f64() * 1000.0;
        assert!((fx_ms - 33.333).abs() < 0.1);

        // Touch held -> 32ms (beats 30Hz FX)
        assert_eq!(
            RedrawSchedule::compute_next_deadline(t0, false, true, true, None, iv_144, 30.0),
            Some(t0 + Duration::from_millis(32))
        );

        // Exact app deadline (e.g., 70ms GIF frame) is not quantized to 33ms when continuous_fx=false
        let dl_70 = t0 + Duration::from_millis(70);
        assert_eq!(
            RedrawSchedule::compute_next_deadline(t0, false, false, false, Some(dl_70), iv_144, 30.0),
            Some(dl_70)
        );

        // Fast 20ms app deadline beats both 30Hz FX and 32ms touch held
        let dl_20 = t0 + Duration::from_millis(20);
        assert_eq!(
            RedrawSchedule::compute_next_deadline(t0, false, true, true, Some(dl_20), iv_144, 30.0),
            Some(dl_20)
        );
    }

    #[test]
    fn redraw_schedule_desktop_mailbox_and_ios_plans() {
        let t0 = Instant::now();
        let min_iv = Duration::from_micros(8_333);
        let sched = RedrawSchedule::new(t0);

        // Unfocused or missing surface always sleeps indefinitely.
        assert_eq!(
            sched.plan_wait(t0, false, true, false, true, false, min_iv, true, 30.0, Some(t0), true),
            RedrawDecision::Wait
        );
        assert_eq!(
            sched.plan_wait(t0, true, false, false, true, false, min_iv, true, 30.0, Some(t0), true),
            RedrawDecision::Wait
        );

        // Mailbox caps dirty/animating redraws to min_frame_interval.
        assert_eq!(
            sched.plan_wait(
                t0 + Duration::from_millis(2),
                true,
                true,
                false,
                true,
                true,
                min_iv,
                false,
                30.0,
                None,
                false,
            ),
            RedrawDecision::WaitUntil(t0 + min_iv)
        );
        assert_eq!(
            sched.plan_wait(
                t0 + min_iv,
                true,
                true,
                false,
                true,
                true,
                min_iv,
                false,
                30.0,
                None,
                false,
            ),
            RedrawDecision::RedrawNow
        );

        // iOS early-wake 1ms tolerance and forward-clamped WaitUntil.
        let slightly_early = t0 + min_iv - Duration::from_micros(500);
        assert!(sched.ios_should_draw_now(
            slightly_early,
            true,
            true,
            false,
            false,
            false,
            true,
            min_iv,
            false,
            30.0,
            None,
            false,
        ));
        let now = t0 + Duration::from_millis(50);
        assert_eq!(
            sched.ios_next_control_flow(
                now,
                true,
                true,
                false,
                false,
                false,
                false,
                min_iv,
                false,
                30.0,
                Some(t0),
                false,
            ),
            ControlFlow::WaitUntil(now + RedrawSchedule::IOS_TIMER_WAKE_TOLERANCE)
        );
    }
}
