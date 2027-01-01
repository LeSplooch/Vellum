//! Bounded GPU surface error escalation and re-initialization circuit breaker.
//!
//! Ensures transient `wgpu::Surface::get_current_texture()` and `surface.configure()`
//! errors self-heal quietly, while persistent driver/surface failures escalate cleanly to
//! full GPU re-initialization without infinite reinit storms.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// Normalized classification of `wgpu::SurfaceError` outcomes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SurfaceErrorKind {
    Timeout,
    Lost,
    Outdated,
    OutOfMemory,
    Other,
}

impl SurfaceErrorKind {
    /// Converts a `wgpu::SurfaceError` into [`SurfaceErrorKind`].
    pub fn from_wgpu(err: &wgpu::SurfaceError) -> Self {
        match err {
            wgpu::SurfaceError::Timeout => Self::Timeout,
            wgpu::SurfaceError::Lost => Self::Lost,
            wgpu::SurfaceError::Outdated => Self::Outdated,
            wgpu::SurfaceError::OutOfMemory => Self::OutOfMemory,
            wgpu::SurfaceError::Other => Self::Other,
        }
    }

    /// Stable machine-readable error class label for GPU telemetry events.
    pub const fn error_class(self) -> &'static str {
        match self {
            Self::Timeout => "surface_timeout",
            Self::Lost => "surface_lost",
            Self::Outdated => "surface_outdated",
            Self::OutOfMemory => "surface_oom",
            Self::Other => "surface_other",
        }
    }
}

impl From<&wgpu::SurfaceError> for SurfaceErrorKind {
    fn from(err: &wgpu::SurfaceError) -> Self {
        Self::from_wgpu(err)
    }
}

impl From<wgpu::SurfaceError> for SurfaceErrorKind {
    fn from(err: wgpu::SurfaceError) -> Self {
        Self::from_wgpu(&err)
    }
}

/// Recovery step selected by [`SurfaceErrorTracker`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RecoveryAction {
    /// Retry acquiring on the next frame without reconfiguring the swapchain.
    RetryNextFrame,
    /// Reconfigure the existing surface with current physical dimensions and retry.
    ReconfigureSurface,
    /// Drop the active surface and GPU context, then perform full GPU backend re-init.
    ReinitGpu,
    /// Reinit circuit breaker is open (cooldown or sliding-window budget exhausted); skip frame.
    CircuitOpenWait,
}

impl RecoveryAction {
    /// Stable telemetry label for this recovery action.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RetryNextFrame => "retry_redraw",
            Self::ReconfigureSurface => "reconfigure",
            Self::ReinitGpu => "drop_gpu_reinit",
            Self::CircuitOpenWait => "budget_exhausted",
        }
    }
}

/// Complete decision returned by [`SurfaceErrorTracker`] for a surface failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurfaceErrorDecision {
    pub action: RecoveryAction,
    pub consecutive_errors: u32,
    pub emit_telemetry: bool,
    pub is_error: bool,
}

/// Bounded escalation state machine and sliding-window circuit breaker for surface errors.
///
/// Escalation thresholds:
/// - [`SurfaceErrorKind::Timeout`]: `< 4` -> [`RecoveryAction::RetryNextFrame`],
///   `< 8` -> [`RecoveryAction::ReconfigureSurface`], `>= 8` -> [`RecoveryAction::ReinitGpu`].
/// - [`SurfaceErrorKind::Lost`] / [`SurfaceErrorKind::Outdated`]:
///   `< 3` -> [`RecoveryAction::ReconfigureSurface`], `>= 3` -> [`RecoveryAction::ReinitGpu`].
/// - [`SurfaceErrorKind::OutOfMemory`] / [`SurfaceErrorKind::Other`]:
///   `1` -> [`RecoveryAction::ReconfigureSurface`], `>= 2` -> [`RecoveryAction::ReinitGpu`].
///
/// Re-initialization circuit breaker:
/// - Minimum `5s` cooldown between consecutive GPU reinits.
/// - Maximum `3` GPU reinits within any rolling `60s` sliding window.
#[derive(Debug, Clone, Default)]
pub struct SurfaceErrorTracker {
    consecutive_errors: u32,
    reinit_history: VecDeque<Instant>,
}

impl SurfaceErrorTracker {
    /// Minimum cooldown between full GPU re-initializations.
    pub const REINIT_COOLDOWN: Duration = Duration::from_secs(5);
    /// Sliding window length for bounding GPU re-initialization frequency.
    pub const REINIT_BUDGET_WINDOW: Duration = Duration::from_secs(60);
    /// Maximum number of full GPU re-initializations allowed in [`Self::REINIT_BUDGET_WINDOW`].
    pub const MAX_REINITS_PER_WINDOW: usize = 3;

    /// Creates a fresh tracker with zero consecutive errors and full reinit budget.
    pub fn new() -> Self {
        Self::default()
    }

    /// Resets the consecutive error counter after a frame acquires cleanly.
    ///
    /// Preserves the sliding-window reinit history so repeated flap-then-fail loops remain bounded.
    pub fn record_success(&mut self) {
        self.consecutive_errors = 0;
    }

    /// Returns the current consecutive surface error count.
    pub const fn consecutive_errors(&self) -> u32 {
        self.consecutive_errors
    }

    /// Returns how many GPU reinits are currently active in the rolling 60s window at `now`.
    pub fn reinits_in_window(&self, now: Instant) -> usize {
        self.reinit_history
            .iter()
            .filter(|&&ts| now.saturating_duration_since(ts) < Self::REINIT_BUDGET_WINDOW)
            .count()
    }

    /// Returns the remaining cooldown duration at `now` (`Duration::ZERO` if not in cooldown).
    pub fn cooldown_remaining(&self, now: Instant) -> Duration {
        let Some(&last) = self.reinit_history.back() else {
            return Duration::ZERO;
        };
        let elapsed = now.saturating_duration_since(last);
        Self::REINIT_COOLDOWN.saturating_sub(elapsed)
    }

    /// Returns `true` when the 5-second reinit cooldown is currently active at `now`.
    pub fn is_in_cooldown(&self, now: Instant) -> bool {
        !self.cooldown_remaining(now).is_zero()
    }

    fn prune_window(&mut self, now: Instant) {
        while let Some(&oldest) = self.reinit_history.front() {
            if now.saturating_duration_since(oldest) >= Self::REINIT_BUDGET_WINDOW {
                self.reinit_history.pop_front();
            } else {
                break;
            }
        }
    }

    fn try_consume_reinit_budget(&mut self, now: Instant) -> bool {
        if let Some(&last) = self.reinit_history.back()
            && now.saturating_duration_since(last) < Self::REINIT_COOLDOWN
        {
            return false;
        }
        self.prune_window(now);
        if self.reinit_history.len() >= Self::MAX_REINITS_PER_WINDOW {
            return false;
        }
        self.reinit_history.push_back(now);
        true
    }

    /// Records a surface acquisition error at `now` and computes the next recovery step.
    pub fn on_error(&mut self, kind: SurfaceErrorKind, now: Instant) -> SurfaceErrorDecision {
        self.consecutive_errors = self.consecutive_errors.saturating_add(1);
        let n = self.consecutive_errors;
        match kind {
            SurfaceErrorKind::Timeout => {
                if n < 4 {
                    SurfaceErrorDecision {
                        action: RecoveryAction::RetryNextFrame,
                        consecutive_errors: n,
                        emit_telemetry: n == 3,
                        is_error: false,
                    }
                } else if n < 8 {
                    SurfaceErrorDecision {
                        action: RecoveryAction::ReconfigureSurface,
                        consecutive_errors: n,
                        emit_telemetry: n == 4,
                        is_error: false,
                    }
                } else if self.try_consume_reinit_budget(now) {
                    SurfaceErrorDecision {
                        action: RecoveryAction::ReinitGpu,
                        consecutive_errors: n,
                        emit_telemetry: true,
                        is_error: true,
                    }
                } else {
                    SurfaceErrorDecision {
                        action: RecoveryAction::CircuitOpenWait,
                        consecutive_errors: n,
                        emit_telemetry: n == 8,
                        is_error: true,
                    }
                }
            }
            SurfaceErrorKind::Lost | SurfaceErrorKind::Outdated => {
                if n < 3 {
                    SurfaceErrorDecision {
                        action: RecoveryAction::ReconfigureSurface,
                        consecutive_errors: n,
                        emit_telemetry: n >= 2,
                        is_error: false,
                    }
                } else if self.try_consume_reinit_budget(now) {
                    SurfaceErrorDecision {
                        action: RecoveryAction::ReinitGpu,
                        consecutive_errors: n,
                        emit_telemetry: true,
                        is_error: true,
                    }
                } else {
                    SurfaceErrorDecision {
                        action: RecoveryAction::CircuitOpenWait,
                        consecutive_errors: n,
                        emit_telemetry: n == 3,
                        is_error: true,
                    }
                }
            }
            SurfaceErrorKind::OutOfMemory | SurfaceErrorKind::Other => {
                if n == 1 {
                    SurfaceErrorDecision {
                        action: RecoveryAction::ReconfigureSurface,
                        consecutive_errors: n,
                        emit_telemetry: true,
                        is_error: true,
                    }
                } else if self.try_consume_reinit_budget(now) {
                    SurfaceErrorDecision {
                        action: RecoveryAction::ReinitGpu,
                        consecutive_errors: n,
                        emit_telemetry: true,
                        is_error: true,
                    }
                } else {
                    SurfaceErrorDecision {
                        action: RecoveryAction::CircuitOpenWait,
                        consecutive_errors: n,
                        emit_telemetry: n == 2,
                        is_error: true,
                    }
                }
            }
        }
    }

    /// Escalates a checked `surface.configure()` failure directly to GPU re-init (subject to circuit breaker).
    pub fn on_reconfigure_failed(&mut self, now: Instant) -> SurfaceErrorDecision {
        let n = self.consecutive_errors.max(1);
        if self.try_consume_reinit_budget(now) {
            SurfaceErrorDecision {
                action: RecoveryAction::ReinitGpu,
                consecutive_errors: n,
                emit_telemetry: true,
                is_error: true,
            }
        } else {
            SurfaceErrorDecision {
                action: RecoveryAction::CircuitOpenWait,
                consecutive_errors: n,
                emit_telemetry: true,
                is_error: true,
            }
        }
    }
}

/// Decision for warm GPU context reuse across mobile suspend -> resume transitions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReuseSurfaceDecision {
    /// Existing GPU device/pipelines/atlas can safely bind the newly created surface.
    ReuseOk,
    /// Warm surface validation failed; drop `gpu_ctx` and perform a clean full GPU re-init.
    DropGpuAndReinit {
        error_class: &'static str,
        detail: String,
    },
}

/// Evaluates whether a warm reused GPU surface can be safely kept or must drop the GPU context
/// and fall through to full GPU re-initialization.
pub fn decide_reused_surface(
    create_res: Result<(), String>,
    format_compatible: bool,
    has_alpha_mode: bool,
    configure_res: Result<(), String>,
) -> ReuseSurfaceDecision {
    if let Err(detail) = create_res {
        return ReuseSurfaceDecision::DropGpuAndReinit {
            error_class: "create_surface",
            detail,
        };
    }
    if !format_compatible || !has_alpha_mode {
        return ReuseSurfaceDecision::DropGpuAndReinit {
            error_class: "format_mismatch",
            detail: format!(
                "incompatible warm surface capabilities (format_ok={format_compatible}, alpha_ok={has_alpha_mode})"
            ),
        };
    }
    if let Err(detail) = configure_res {
        return ReuseSurfaceDecision::DropGpuAndReinit {
            error_class: "configure_error",
            detail,
        };
    }
    ReuseSurfaceDecision::ReuseOk
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeout_escalation_thresholds_match_spec() {
        let t0 = Instant::now();
        let mut tr = SurfaceErrorTracker::new();

        // 1..=3: RetryNextFrame (telemetry only at #3)
        for i in 1..=3 {
            let d = tr.on_error(SurfaceErrorKind::Timeout, t0 + Duration::from_millis(i * 16));
            assert_eq!(d.action, RecoveryAction::RetryNextFrame);
            assert_eq!(d.consecutive_errors, i as u32);
            assert_eq!(d.emit_telemetry, i == 3);
            assert!(!d.is_error);
        }

        // 4..=7: ReconfigureSurface (telemetry only at #4)
        for i in 4..=7 {
            let d = tr.on_error(SurfaceErrorKind::Timeout, t0 + Duration::from_millis(i * 16));
            assert_eq!(d.action, RecoveryAction::ReconfigureSurface);
            assert_eq!(d.consecutive_errors, i as u32);
            assert_eq!(d.emit_telemetry, i == 4);
            assert!(!d.is_error);
        }

        // 8: ReinitGpu
        let d8 = tr.on_error(SurfaceErrorKind::Timeout, t0 + Duration::from_millis(8 * 16));
        assert_eq!(d8.action, RecoveryAction::ReinitGpu);
        assert_eq!(d8.consecutive_errors, 8);
        assert!(d8.emit_telemetry && d8.is_error);

        // 9 immediately after: cooldown active -> CircuitOpenWait (no duplicate telemetry past #8)
        let d9 = tr.on_error(SurfaceErrorKind::Timeout, t0 + Duration::from_millis(9 * 16));
        assert_eq!(d9.action, RecoveryAction::CircuitOpenWait);
        assert!(!d9.emit_telemetry && d9.is_error);
    }

    #[test]
    fn lost_outdated_oom_and_success_reset_thresholds() {
        let t0 = Instant::now();
        let mut tr = SurfaceErrorTracker::new();

        // Lost / Outdated: 1..=2 ReconfigureSurface, 3 ReinitGpu
        let d1 = tr.on_error(SurfaceErrorKind::Lost, t0);
        assert_eq!(d1.action, RecoveryAction::ReconfigureSurface);
        assert!(!d1.emit_telemetry && !d1.is_error);

        let d2 = tr.on_error(SurfaceErrorKind::Outdated, t0 + Duration::from_millis(16));
        assert_eq!(d2.action, RecoveryAction::ReconfigureSurface);
        assert!(d2.emit_telemetry && !d2.is_error);

        let d3 = tr.on_error(SurfaceErrorKind::Lost, t0 + Duration::from_millis(32));
        assert_eq!(d3.action, RecoveryAction::ReinitGpu);
        assert!(d3.emit_telemetry && d3.is_error);

        // Success resets consecutive errors cleanly without erasing circuit-breaker history.
        tr.record_success();
        assert_eq!(tr.consecutive_errors(), 0);
        assert_eq!(tr.reinits_in_window(t0 + Duration::from_secs(1)), 1);

        // OOM / Other: 1 ReconfigureSurface (with error telemetry), 2 ReinitGpu (or CircuitOpenWait during 5s cooldown).
        let o1 = tr.on_error(SurfaceErrorKind::Other, t0 + Duration::from_secs(1));
        assert_eq!(o1.action, RecoveryAction::ReconfigureSurface);
        assert!(o1.emit_telemetry && o1.is_error);
        assert!(tr.is_in_cooldown(t0 + Duration::from_secs(2)));

        let o2 = tr.on_error(SurfaceErrorKind::OutOfMemory, t0 + Duration::from_secs(2));
        assert_eq!(o2.action, RecoveryAction::CircuitOpenWait);
        assert!(o2.emit_telemetry && o2.is_error);
    }

    #[test]
    fn circuit_breaker_enforces_5s_cooldown_and_true_60s_sliding_window() {
        let t0 = Instant::now();
        let mut tr = SurfaceErrorTracker::new();

        // Reinit #1 at t=0s via reconfigure failure.
        assert_eq!(tr.on_reconfigure_failed(t0).action, RecoveryAction::ReinitGpu);
        // 4.999s -> still in cooldown.
        assert_eq!(
            tr.on_reconfigure_failed(t0 + Duration::from_millis(4_999))
                .action,
            RecoveryAction::CircuitOpenWait
        );
        // Reinit #2 at t=10s.
        assert_eq!(
            tr.on_reconfigure_failed(t0 + Duration::from_secs(10)).action,
            RecoveryAction::ReinitGpu
        );
        // Reinit #3 at t=25s.
        assert_eq!(
            tr.on_reconfigure_failed(t0 + Duration::from_secs(25)).action,
            RecoveryAction::ReinitGpu
        );
        // Window now holds [0s, 10s, 25s] -> 3/3 used.
        assert_eq!(tr.reinits_in_window(t0 + Duration::from_secs(40)), 3);
        assert_eq!(
            tr.on_reconfigure_failed(t0 + Duration::from_secs(40)).action,
            RecoveryAction::CircuitOpenWait
        );

        // At t=60s, t=0s slides out -> window has [10s, 25s] (2/3) -> Reinit #4 allowed!
        assert_eq!(
            tr.on_reconfigure_failed(t0 + Duration::from_secs(60)).action,
            RecoveryAction::ReinitGpu
        );
        // Window is now [10s, 25s, 60s] -> 3/3 again!
        // At t=66s (>5s cooldown, but 10s is only 56s old), a true sliding window MUST block!
        assert_eq!(
            tr.on_reconfigure_failed(t0 + Duration::from_secs(66)).action,
            RecoveryAction::CircuitOpenWait
        );
        // At t=70s, t=10s slides out -> window has [25s, 60s] (2/3) -> allowed!
        assert_eq!(
            tr.on_reconfigure_failed(t0 + Duration::from_secs(70)).action,
            RecoveryAction::ReinitGpu
        );
    }

    #[test]
    fn surface_error_kind_maps_all_wgpu_variants_and_recovers_after_cooldown() {
        assert_eq!(
            SurfaceErrorKind::from(&wgpu::SurfaceError::Timeout),
            SurfaceErrorKind::Timeout
        );
        assert_eq!(
            SurfaceErrorKind::from(&wgpu::SurfaceError::Lost),
            SurfaceErrorKind::Lost
        );
        assert_eq!(
            SurfaceErrorKind::from(&wgpu::SurfaceError::Outdated),
            SurfaceErrorKind::Outdated
        );
        assert_eq!(
            SurfaceErrorKind::from(&wgpu::SurfaceError::OutOfMemory),
            SurfaceErrorKind::OutOfMemory
        );
        assert_eq!(
            SurfaceErrorKind::from(&wgpu::SurfaceError::Other),
            SurfaceErrorKind::Other
        );
        assert_eq!(SurfaceErrorKind::Timeout.error_class(), "surface_timeout");
        assert_eq!(SurfaceErrorKind::Lost.error_class(), "surface_lost");
        assert_eq!(SurfaceErrorKind::Outdated.error_class(), "surface_outdated");
        assert_eq!(SurfaceErrorKind::OutOfMemory.error_class(), "surface_oom");
        assert_eq!(SurfaceErrorKind::Other.error_class(), "surface_other");

        // After a circuit-open wait during cooldown, subsequent errors can reinit once cooldown expires.
        let t0 = Instant::now();
        let mut tr = SurfaceErrorTracker::new();
        assert_eq!(tr.on_reconfigure_failed(t0).action, RecoveryAction::ReinitGpu);
        assert_eq!(
            tr.cooldown_remaining(t0 + Duration::from_secs(2)),
            Duration::from_secs(3)
        );
        assert_eq!(
            tr.on_error(SurfaceErrorKind::Other, t0 + Duration::from_secs(2))
                .action,
            RecoveryAction::ReconfigureSurface
        );
        assert_eq!(
            tr.on_error(SurfaceErrorKind::Other, t0 + Duration::from_secs(3))
                .action,
            RecoveryAction::CircuitOpenWait
        );
        assert_eq!(
            tr.on_error(SurfaceErrorKind::Other, t0 + Duration::from_secs(6))
                .action,
            RecoveryAction::ReinitGpu
        );
    }

    #[test]
    fn reused_surface_decision_validates_create_format_alpha_and_configure() {
        assert_eq!(
            decide_reused_surface(Ok(()), true, true, Ok(())),
            ReuseSurfaceDecision::ReuseOk
        );
        assert_eq!(
            decide_reused_surface(Err("ANativeWindow lost".into()), true, true, Ok(())),
            ReuseSurfaceDecision::DropGpuAndReinit {
                error_class: "create_surface",
                detail: "ANativeWindow lost".into(),
            }
        );
        assert!(matches!(
            decide_reused_surface(Ok(()), false, true, Ok(())),
            ReuseSurfaceDecision::DropGpuAndReinit {
                error_class: "format_mismatch",
                ..
            }
        ));
        assert!(matches!(
            decide_reused_surface(Ok(()), true, false, Ok(())),
            ReuseSurfaceDecision::DropGpuAndReinit {
                error_class: "format_mismatch",
                ..
            }
        ));
        assert_eq!(
            decide_reused_surface(Ok(()), true, true, Err("VK_ERROR_SURFACE_LOST_KHR".into())),
            ReuseSurfaceDecision::DropGpuAndReinit {
                error_class: "configure_error",
                detail: "VK_ERROR_SURFACE_LOST_KHR".into(),
            }
        );
    }
}
