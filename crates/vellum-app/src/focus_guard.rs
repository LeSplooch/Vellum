//! Desktop unfocused-relaunch startup focus guard and Android focus/lifecycle gating.
//!
//! Preserves battle-tested compositor hardening against Wayland/X11 WMs that ignore
//! `WindowAttributes::with_active(false)` and emit spurious `WindowEvent::Focused(true)`
//! or `wl_pointer::enter` events when a background-relaunched window maps its first frame.

use std::time::{Duration, Instant};

/// Duration after launch during which spurious `WindowEvent::Focused(true)` events are
/// suppressed for `start_unfocused` desktop launches.
pub const STARTUP_FOCUS_GUARD_WINDOW: Duration = Duration::from_millis(1500);

/// Minimum logical pointer travel distance (in dp/px) required to treat pointer movement
/// as deliberate user engagement rather than `wl_pointer::enter` placement or micro-jitter.
pub const DELIBERATE_POINTER_MOVE_PX: f32 = 24.0;

/// Computes the initial desktop focus state honoring `start_unfocused`.
pub const fn initial_desktop_focus(start_unfocused: bool, os_has_focus: bool) -> bool {
    if start_unfocused {
        false
    } else {
        os_has_focus
    }
}

/// Guards desktop unfocused auto-update / background relaunches against compositors and WMs
/// (especially Wayland/X11, where `with_active(false)` is unsupported) that briefly or
/// permanently emit `WindowEvent::Focused(true)` when the new window maps its first frame.
///
/// All time-dependent methods accept an explicit [`Instant`] so behavior is 100% deterministic
/// in unit tests without sleeping.
#[derive(Debug, Clone)]
pub struct StartupFocusGuard {
    suppress_initial_focus: bool,
    pending_initial_minimize: bool,
    launched_at: Instant,
    initial_pointer: Option<(f32, f32)>,
}

impl StartupFocusGuard {
    /// Creates a new guard anchored at `now`.
    pub fn new(start_unfocused: bool, now: Instant) -> Self {
        Self {
            suppress_initial_focus: start_unfocused,
            pending_initial_minimize: start_unfocused,
            launched_at: now,
            initial_pointer: None,
        }
    }

    /// Creates a new guard anchored at [`Instant::now`].
    pub fn new_now(start_unfocused: bool) -> Self {
        Self::new(start_unfocused, Instant::now())
    }

    /// Returns `true` while startup focus suppression is still armed.
    pub const fn is_suppressing(&self) -> bool {
        self.suppress_initial_focus
    }

    /// Returns `true` if a one-shot post-first-frame minimize is still pending.
    pub const fn is_minimize_pending(&self) -> bool {
        self.pending_initial_minimize
    }

    /// Returns `true` once after the first frame presents on an unfocused relaunch so
    /// Wayland/X11 compositors that ignore pre-map minimize requests receive
    /// `window.set_minimized(true)` on a mapped surface.
    pub fn on_first_frame_presented(&mut self) -> bool {
        if self.pending_initial_minimize {
            self.pending_initial_minimize = false;
            true
        } else {
            false
        }
    }

    /// Filters OS `WindowEvent::Focused`.
    ///
    /// Returns `None` when a spurious startup focus event should be suppressed without
    /// forwarding `UiEvent::FocusChanged(true)`.
    pub fn on_window_focused(&mut self, focused: bool, now: Instant) -> Option<bool> {
        if !self.suppress_initial_focus {
            return Some(focused);
        }
        if !focused {
            if !self.pending_initial_minimize {
                self.suppress_initial_focus = false;
            }
            return Some(false);
        }
        if self.pending_initial_minimize
            || now.saturating_duration_since(self.launched_at) < STARTUP_FOCUS_GUARD_WINDOW
        {
            return None;
        }
        self.suppress_initial_focus = false;
        Some(true)
    }

    /// Promotes focus when the user deliberately interacts (mouse click, keyboard press,
    /// scroll, touch start, or IME commit) with a window that already has OS focus
    /// (for example, on a WM that ignored `set_minimized(true)`).
    pub fn on_user_interaction(&mut self, os_has_focus: bool) -> bool {
        if !self.suppress_initial_focus || !os_has_focus {
            return false;
        }
        self.suppress_initial_focus = false;
        self.pending_initial_minimize = false;
        true
    }

    /// Ignores the initial `wl_pointer::enter` position and `< 24px` pointer jitter,
    /// promoting focus only on deliberate movement (`>= 24px`) while the OS window has focus.
    pub fn on_pointer_move(&mut self, x: f32, y: f32, os_has_focus: bool) -> bool {
        if !self.suppress_initial_focus || !os_has_focus || !x.is_finite() || !y.is_finite() {
            return false;
        }
        match self.initial_pointer {
            None => {
                self.initial_pointer = Some((x, y));
                false
            }
            Some((x0, y0)) => {
                if (x - x0).hypot(y - y0) >= DELIBERATE_POINTER_MOVE_PX {
                    self.suppress_initial_focus = false;
                    self.pending_initial_minimize = false;
                    true
                } else {
                    false
                }
            }
        }
    }
}

/// Decision produced for an Android `user_event` wakeup so the runner never restores focus
/// or draws onto a stale/invalid `Surface` and still runs non-GPU background work cleanly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AndroidUserEventDecision {
    /// Whether the next rendered frame should acknowledge `resume_seq` (`kind = 2`).
    pub arm_frame_ack: bool,
    /// Whether an already-live valid surface should acknowledge native `resumed` (`kind = 1`).
    pub ack_resumed_on_existing_surface: bool,
    /// Whether the app's non-GPU `update_background()` hook should execute instead of rendering.
    pub run_background_update: bool,
    /// Whether a GPU redraw can safely be requested.
    pub request_redraw: bool,
}

/// Evaluates how an Android `Runner::user_event()` wake should behave while foregrounded,
/// paused, or suspended in RAM.
#[allow(clippy::too_many_arguments)]
pub const fn decide_android_user_event(
    initialized: bool,
    has_active_surface: bool,
    window_focused: bool,
    activity_foreground: bool,
    surface_valid: bool,
    resume_seq: u64,
    last_ack_resumed_seq: u64,
    last_ack_frame_seq: u64,
) -> AndroidUserEventDecision {
    let arm_frame_ack = activity_foreground && resume_seq > last_ack_frame_seq;
    let ack_resumed_on_existing_surface = activity_foreground
        && has_active_surface
        && surface_valid
        && resume_seq > last_ack_resumed_seq;
    let effective_focused =
        activity_foreground && (window_focused || ack_resumed_on_existing_surface);
    let can_render = has_active_surface && effective_focused && surface_valid;
    let run_background_update = initialized && !can_render;
    AndroidUserEventDecision {
        arm_frame_ack,
        ack_resumed_on_existing_surface,
        run_background_update,
        request_redraw: can_render,
    }
}

/// Guards Android `WindowEvent::Focused(true)` against arriving while `active_surface` is absent,
/// the `Surface` is invalid, or the host Activity is already paused/stopped.
///
/// `Focused(false)` is always accepted so focus loss is never missed.
pub const fn should_accept_android_focus_event(
    focused: bool,
    has_active_surface: bool,
    activity_foreground: bool,
    surface_valid: bool,
) -> bool {
    if !focused {
        return true;
    }
    has_active_surface && activity_foreground && surface_valid
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_focus_honors_unfocused_relaunch() {
        assert!(!initial_desktop_focus(true, true));
        assert!(!initial_desktop_focus(true, false));
        assert!(initial_desktop_focus(false, true));
        assert!(!initial_desktop_focus(false, false));
    }

    #[test]
    fn normal_launch_never_suppresses_or_minimizes() {
        let t0 = Instant::now();
        let mut normal = StartupFocusGuard::new(false, t0);
        assert!(!normal.is_suppressing());
        assert!(!normal.is_minimize_pending());
        assert!(!normal.on_first_frame_presented());
        assert_eq!(normal.on_window_focused(true, t0), Some(true));
        assert_eq!(normal.on_window_focused(false, t0), Some(false));
        assert!(!normal.on_user_interaction(true));
        assert!(!normal.on_pointer_move(100.0, 100.0, true));
    }

    #[test]
    fn suppresses_spurious_focus_until_window_expires_or_minimize_unfocuses() {
        let t0 = Instant::now();

        // Scenario A: WM briefly focuses during map, first frame triggers one-shot minimize,
        // WM sends Focused(false), then taskbar click restores focus even inside 1500ms.
        let mut g = StartupFocusGuard::new(true, t0);
        assert!(g.is_suppressing());
        assert!(g.is_minimize_pending());
        assert_eq!(g.on_window_focused(true, t0 + Duration::from_millis(15)), None);
        // Pre-first-frame Focused(false) keeps guard armed until first-frame minimize fires.
        assert_eq!(g.on_window_focused(false, t0 + Duration::from_millis(20)), Some(false));
        assert!(g.is_suppressing());
        assert!(g.on_first_frame_presented());
        assert!(!g.on_first_frame_presented());
        assert!(!g.is_minimize_pending());
        assert_eq!(g.on_window_focused(true, t0 + Duration::from_millis(30)), None);
        assert_eq!(g.on_window_focused(false, t0 + Duration::from_millis(60)), Some(false));
        assert!(!g.is_suppressing());
        assert_eq!(g.on_window_focused(true, t0 + Duration::from_millis(300)), Some(true));

        // Scenario B: WM stays silent until after 1500ms; pre-first-frame focus is STILL blocked
        // even past 1500ms, then allowed once first frame presented and >= 1500ms elapsed.
        let mut delayed = StartupFocusGuard::new(true, t0);
        assert_eq!(delayed.on_window_focused(true, t0 + Duration::from_secs(5)), None);
        assert!(delayed.on_first_frame_presented());
        assert_eq!(
            delayed.on_window_focused(true, t0 + Duration::from_millis(1499)),
            None
        );
        assert_eq!(
            delayed.on_window_focused(true, t0 + STARTUP_FOCUS_GUARD_WINDOW),
            Some(true)
        );
        assert!(!delayed.is_suppressing());
    }

    #[test]
    fn rogue_wm_ignores_wl_pointer_enter_and_jitter_but_promotes_on_deliberate_input() {
        let t0 = Instant::now();

        // Pointer enter + <24px jitter ignored; >=24px promotes when OS has focus.
        let mut rogue = StartupFocusGuard::new(true, t0);
        assert!(rogue.on_first_frame_presented());
        assert_eq!(rogue.on_window_focused(true, t0 + Duration::from_millis(20)), None);
        // Pointer movement while OS reports unfocused does not arm or promote.
        assert!(!rogue.on_pointer_move(200.0, 200.0, false));
        // NaN coordinates are ignored safely.
        assert!(!rogue.on_pointer_move(f32::NAN, 200.0, true));
        // First valid pointer sample is treated as wl_pointer::enter anchor.
        assert!(!rogue.on_pointer_move(200.0, 200.0, true));
        // Distance = sqrt(16^2 + 17^2) = 23.34px < 24px -> jitter ignored.
        assert!(!rogue.on_pointer_move(216.0, 217.0, true));
        assert!(rogue.is_suppressing());
        // Distance = 24.0px exact -> promotes!
        assert!(rogue.on_pointer_move(224.0, 200.0, true));
        assert!(!rogue.is_suppressing());
        assert!(!rogue.is_minimize_pending());

        // Deliberate click / key / scroll / touch promotes only when OS reports focused.
        let mut rogue_click = StartupFocusGuard::new(true, t0);
        assert!(!rogue_click.on_user_interaction(false));
        assert!(rogue_click.is_suppressing());
        assert!(rogue_click.on_user_interaction(true));
        assert!(!rogue_click.is_suppressing());
        assert!(!rogue_click.is_minimize_pending());
    }

    #[test]
    fn android_user_event_and_focus_guards_protect_stale_and_suspended_surfaces() {
        let suspended = decide_android_user_event(true, false, false, false, false, 3, 3, 3);
        assert_eq!(
            suspended,
            AndroidUserEventDecision {
                arm_frame_ack: false,
                ack_resumed_on_existing_surface: false,
                run_background_update: true,
                request_redraw: false,
            }
        );

        let paused = decide_android_user_event(true, true, true, false, true, 4, 3, 3);
        assert!(!paused.ack_resumed_on_existing_surface);
        assert!(!paused.request_redraw);
        assert!(paused.run_background_update);

        let stale = decide_android_user_event(true, true, false, true, false, 5, 4, 4);
        assert!(stale.arm_frame_ack);
        assert!(!stale.ack_resumed_on_existing_surface);
        assert!(!stale.request_redraw);
        assert!(stale.run_background_update);

        let valid = decide_android_user_event(true, true, false, true, true, 5, 4, 4);
        assert_eq!(
            valid,
            AndroidUserEventDecision {
                arm_frame_ack: true,
                ack_resumed_on_existing_surface: true,
                run_background_update: false,
                request_redraw: true,
            }
        );

        assert!(should_accept_android_focus_event(false, false, false, false));
        assert!(!should_accept_android_focus_event(true, false, true, true));
        assert!(!should_accept_android_focus_event(true, true, false, true));
        assert!(!should_accept_android_focus_event(true, true, true, false));
        assert!(should_accept_android_focus_event(true, true, true, true));
    }
}
