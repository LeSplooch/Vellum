//! `vellum-anim`: spring physics, easing curves, bounded keyed spring banks,
//! momentum scrolling with configurable sticky-bottom & rubber-band overscroll,
//! unified gesture tracking, celebratory floating bursts, and dynamic refresh-rate
//! dirty-frame scheduling.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use vellum_core::{Color, Point, Rect};

/// Standard analytical easing curves mapping `t in [0.0, 1.0]` to eased progress.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Ease {
    Linear,
    CubicIn,
    #[default]
    CubicOut,
    CubicInOut,
    QuintOut,
    QuintInOut,
    BackOut,
    ElasticOut,
    OutExpo,
    SineInOut,
}

impl Ease {
    pub fn eval(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        if t <= 0.0 {
            return 0.0;
        }
        if t >= 1.0 {
            return 1.0;
        }
        match self {
            Self::Linear => t,
            Self::CubicIn => t * t * t,
            Self::CubicOut => 1.0 - (1.0 - t).powi(3),
            Self::CubicInOut => {
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(3) * 0.5
                }
            }
            Self::QuintOut => 1.0 - (1.0 - t).powi(5),
            Self::QuintInOut => {
                if t < 0.5 {
                    16.0 * t.powi(5)
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(5) * 0.5
                }
            }
            Self::BackOut => {
                const C1: f32 = 1.70158;
                const C3: f32 = C1 + 1.0;
                1.0 + C3 * (t - 1.0).powi(3) + C1 * (t - 1.0).powi(2)
            }
            Self::ElasticOut => {
                const C4: f32 = std::f32::consts::TAU / 3.0;
                2.0_f32.powf(-10.0 * t) * ((t * 10.0 - 0.75) * C4).sin() + 1.0
            }
            Self::OutExpo => 1.0 - 2.0_f32.powf(-10.0 * t),
            Self::SineInOut => -((std::f32::consts::PI * t).cos() - 1.0) * 0.5,
        }
    }
}

/// Critically/under-damped 1D spring for smooth tactile UI motion.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpringF32 {
    pub value: f32,
    pub target: f32,
    pub velocity: f32,
    pub stiffness: f32,
    pub damping: f32,
}

impl SpringF32 {
    pub const fn new(initial: f32, stiffness: f32, damping: f32) -> Self {
        Self {
            value: initial,
            target: initial,
            velocity: 0.0,
            stiffness,
            damping,
        }
    }

    pub const fn gentle(initial: f32) -> Self {
        Self::new(initial, 220.0, 24.0)
    }

    pub const fn snappy(initial: f32) -> Self {
        Self::new(initial, 420.0, 32.0)
    }

    pub const fn bouncy(initial: f32) -> Self {
        Self::new(initial, 320.0, 18.0)
    }

    pub const fn modal(initial: f32) -> Self {
        Self::new(initial, 380.0, 30.0)
    }

    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    pub fn snap(&mut self, v: f32) {
        self.value = v;
        self.target = v;
        self.velocity = 0.0;
    }

    pub fn is_settled(&self) -> bool {
        (self.value - self.target).abs() < 0.001 && self.velocity.abs() < 0.002
    }

    /// Advances the spring by `dt` seconds. Returns `true` if still animating.
    pub fn step(&mut self, dt: f32, reduced_motion: bool) -> bool {
        if reduced_motion {
            let changed = (self.value - self.target).abs() > 0.0005;
            self.snap(self.target);
            return changed;
        }
        let mut remaining = dt.clamp(0.0, 0.05);
        const MAX_SUBSTEP: f32 = 1.0 / 120.0;
        while remaining > 1e-6 {
            let h = remaining.min(MAX_SUBSTEP);
            let disp = self.value - self.target;
            let force = -self.stiffness * disp - self.damping * self.velocity;
            self.velocity += force * h;
            self.value += self.velocity * h;
            remaining -= h;
        }
        if self.is_settled() {
            self.snap(self.target);
            false
        } else {
            true
        }
    }
}

/// 2D spring for smooth position, drag-rebound, and indicator glide animations.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpringVec2 {
    pub x: SpringF32,
    pub y: SpringF32,
}

impl SpringVec2 {
    pub const fn new(x: f32, y: f32, stiffness: f32, damping: f32) -> Self {
        Self {
            x: SpringF32::new(x, stiffness, damping),
            y: SpringF32::new(y, stiffness, damping),
        }
    }

    pub const fn from_point(p: Point, stiffness: f32, damping: f32) -> Self {
        Self::new(p.x, p.y, stiffness, damping)
    }

    pub const fn gentle(x: f32, y: f32) -> Self {
        Self {
            x: SpringF32::gentle(x),
            y: SpringF32::gentle(y),
        }
    }

    pub const fn snappy(x: f32, y: f32) -> Self {
        Self {
            x: SpringF32::snappy(x),
            y: SpringF32::snappy(y),
        }
    }

    pub fn set_target(&mut self, x: f32, y: f32) {
        self.x.set_target(x);
        self.y.set_target(y);
    }

    pub fn set_target_point(&mut self, p: Point) {
        self.set_target(p.x, p.y);
    }

    pub fn snap(&mut self, x: f32, y: f32) {
        self.x.snap(x);
        self.y.snap(y);
    }

    pub fn step(&mut self, dt: f32, reduced_motion: bool) -> bool {
        let a = self.x.step(dt, reduced_motion);
        let b = self.y.step(dt, reduced_motion);
        a || b
    }

    pub const fn current(&self) -> [f32; 2] {
        [self.x.value, self.y.value]
    }

    pub const fn point(&self) -> Point {
        Point::new(self.x.value, self.y.value)
    }

    pub fn is_settled(&self) -> bool {
        self.x.is_settled() && self.y.is_settled()
    }
}

/// 4-channel sRGB color spring for tactile hover/focus/theme transitions.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpringColor {
    pub r: SpringF32,
    pub g: SpringF32,
    pub b: SpringF32,
    pub a: SpringF32,
}

impl SpringColor {
    pub fn new(c: Color) -> Self {
        Self {
            r: SpringF32::snappy(c.r),
            g: SpringF32::snappy(c.g),
            b: SpringF32::snappy(c.b),
            a: SpringF32::snappy(c.a),
        }
    }

    pub fn with_params(c: Color, stiffness: f32, damping: f32) -> Self {
        Self {
            r: SpringF32::new(c.r, stiffness, damping),
            g: SpringF32::new(c.g, stiffness, damping),
            b: SpringF32::new(c.b, stiffness, damping),
            a: SpringF32::new(c.a, stiffness, damping),
        }
    }

    pub fn set_target(&mut self, c: Color) {
        self.r.set_target(c.r);
        self.g.set_target(c.g);
        self.b.set_target(c.b);
        self.a.set_target(c.a);
    }

    pub fn snap(&mut self, c: Color) {
        self.r.snap(c.r);
        self.g.snap(c.g);
        self.b.snap(c.b);
        self.a.snap(c.a);
    }

    pub fn step(&mut self, dt: f32, reduced_motion: bool) -> bool {
        let a = self.r.step(dt, reduced_motion);
        let b = self.g.step(dt, reduced_motion);
        let c = self.b.step(dt, reduced_motion);
        let d = self.a.step(dt, reduced_motion);
        a || b || c || d
    }

    pub const fn current(&self) -> Color {
        Color::rgba(self.r.value, self.g.value, self.b.value, self.a.value)
    }

    pub fn is_settled(&self) -> bool {
        self.r.is_settled() && self.g.is_settled() && self.b.is_settled() && self.a.is_settled()
    }
}

/// Motion personality / scaling preset for [`AnimBank`] and spring choreography.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum MotionPreset {
    /// Playful, tactile spring motion with lively overshoot, staggers, and micro-particles.
    #[default]
    CozyChaos,
    /// Snappy, critically-damped motion without bouncy overshoot or decorative particles.
    Gentle,
    /// Honors reduced-motion accessibility: snaps immediately with zero particles or idle ticks.
    Reduced,
}

impl MotionPreset {
    #[inline]
    pub const fn is_reduced(self) -> bool {
        matches!(self, Self::Reduced)
    }

    #[inline]
    pub const fn is_playful(self) -> bool {
        matches!(self, Self::CozyChaos)
    }

    #[inline]
    pub const fn particles_enabled(self) -> bool {
        matches!(self, Self::CozyChaos)
    }

    #[inline]
    pub const fn overshoot_scale(self) -> f32 {
        match self {
            Self::CozyChaos => 1.0,
            Self::Gentle => 0.25,
            Self::Reduced => 0.0,
        }
    }

    #[inline]
    pub const fn stagger_scale(self) -> f32 {
        match self {
            Self::CozyChaos => 1.0,
            Self::Gentle => 0.55,
            Self::Reduced => 0.0,
        }
    }

    /// Scales base `(stiffness, damping)` constants according to the active motion preset.
    #[inline]
    pub fn scale_spring(self, stiffness: f32, damping: f32) -> (f32, f32) {
        match self {
            Self::CozyChaos => (stiffness, (damping * 0.86).max(6.0)),
            Self::Gentle => (stiffness * 1.12, damping * 1.16),
            Self::Reduced => (stiffness, damping),
        }
    }
}

/// Coarse motion state reported by [`AnimBank`] and spring containers for zero-idle checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum SpringMotionState {
    #[default]
    Idle,
    Animating,
    ReducedSnap,
}

/// Lightweight telemetry snapshot for proving bounded memory and 0 idle springs in benchmarks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AnimTelemetry {
    pub active_springs: usize,
    pub total_springs: usize,
    pub active_particles: usize,
    pub pruned_springs_last_step: usize,
    pub total_pruned_springs: u64,
    pub max_springs_capacity: usize,
    pub peak_springs: usize,
}

/// Default per-item entrance duration used by [`stagger_progress`].
pub const DEFAULT_STAGGER_ITEM_DURATION: f32 = 0.22;

/// Computes capped cascading entrance progress (`0.0..=1.0`) for item `index` at `elapsed` seconds.
///
/// The total delay across arbitrarily long lists is clamped to `max_total_delay` so long feeds
/// never feel sluggish.
#[inline]
pub fn stagger_progress(
    index: usize,
    base_delay: f32,
    step: f32,
    max_total_delay: f32,
    elapsed: f32,
) -> f32 {
    stagger_progress_with_duration(
        index,
        base_delay,
        step,
        max_total_delay,
        DEFAULT_STAGGER_ITEM_DURATION,
        elapsed,
    )
}

/// Computes capped cascading entrance progress (`0.0..=1.0`) with an explicit per-item `duration`.
#[inline]
pub fn stagger_progress_with_duration(
    index: usize,
    base_delay: f32,
    step: f32,
    max_total_delay: f32,
    duration: f32,
    elapsed: f32,
) -> f32 {
    let delay = base_delay.max(0.0) + (index as f32 * step.max(0.0)).min(max_total_delay.max(0.0));
    let dur = duration.max(1e-4);
    ((elapsed - delay) / dur).clamp(0.0, 1.0)
}

/// Reusable configuration for capped cascading menu, list, and grid entrances.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StaggerConfig {
    pub base_delay: f32,
    pub step: f32,
    pub max_total_delay: f32,
    pub item_duration: f32,
    pub ease: Ease,
}

impl Default for StaggerConfig {
    fn default() -> Self {
        Self::list()
    }
}

impl StaggerConfig {
    pub const fn new(
        base_delay: f32,
        step: f32,
        max_total_delay: f32,
        item_duration: f32,
        ease: Ease,
    ) -> Self {
        Self {
            base_delay,
            step,
            max_total_delay,
            item_duration,
            ease,
        }
    }

    /// Snappy cascade tuned for context menus & dropdown rows (~200ms max stagger window).
    pub const fn menu() -> Self {
        Self::new(0.0, 0.022, 0.20, 0.18, Ease::BackOut)
    }

    /// Balanced cascade tuned for channel switches, cards, and lists (~240ms max stagger window).
    pub const fn list() -> Self {
        Self::new(0.0, 0.026, 0.24, 0.22, Ease::CubicOut)
    }

    /// Crisp tighter cascade tuned for emoji/sticker/mini-app grids (~280ms max stagger window).
    pub const fn grid() -> Self {
        Self::new(0.0, 0.016, 0.28, 0.20, Ease::BackOut)
    }

    /// Returns a copy scaled by a motion multiplier (`0.0` snaps everything immediately).
    pub fn scaled(self, factor: f32) -> Self {
        let f = factor.clamp(0.0, 2.0);
        Self {
            base_delay: self.base_delay * f,
            step: self.step * f,
            max_total_delay: self.max_total_delay * f,
            item_duration: (self.item_duration * f.max(0.35)).max(0.04),
            ease: self.ease,
        }
    }

    #[inline]
    pub fn delay_for(&self, index: usize) -> f32 {
        self.base_delay.max(0.0)
            + (index as f32 * self.step.max(0.0)).min(self.max_total_delay.max(0.0))
    }

    /// Linear progress (`0.0..=1.0`) for `index` at `elapsed` seconds (snaps to `1.0` on `reduced_motion`).
    #[inline]
    pub fn progress(&self, index: usize, elapsed: f32, reduced_motion: bool) -> f32 {
        if reduced_motion {
            return 1.0;
        }
        stagger_progress_with_duration(
            index,
            self.base_delay,
            self.step,
            self.max_total_delay,
            self.item_duration,
            elapsed,
        )
    }

    /// Eased progress for `index` at `elapsed` seconds (snaps to `1.0` on `reduced_motion`).
    #[inline]
    pub fn eased(&self, index: usize, elapsed: f32, reduced_motion: bool) -> f32 {
        if reduced_motion {
            return 1.0;
        }
        let p = self.progress(index, elapsed, false);
        self.ease.eval(p)
    }

    /// Total time in seconds until all `count` items settle.
    pub fn total_duration(&self, count: usize) -> f32 {
        if count == 0 {
            return 0.0;
        }
        self.delay_for(count - 1) + self.item_duration.max(0.0)
    }

    #[inline]
    pub fn is_complete(&self, count: usize, elapsed: f32, reduced_motion: bool) -> bool {
        reduced_motion || count == 0 || elapsed >= self.total_duration(count)
    }
}

/// Resting-equilibrium impulse spring for micro-bounces, shakes, icon hops, and celebratory pops.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ImpulseSpring {
    pub spring: SpringF32,
    pub rest: f32,
}

impl Default for ImpulseSpring {
    fn default() -> Self {
        Self::bouncy(0.0)
    }
}

impl ImpulseSpring {
    pub const fn new(rest: f32, stiffness: f32, damping: f32) -> Self {
        Self {
            spring: SpringF32::new(rest, stiffness, damping),
            rest,
        }
    }

    pub const fn snappy(rest: f32) -> Self {
        Self::new(rest, 420.0, 26.0)
    }

    pub const fn bouncy(rest: f32) -> Self {
        Self::new(rest, 340.0, 15.0)
    }

    pub const fn playful(rest: f32) -> Self {
        Self::new(rest, 380.0, 14.0)
    }

    /// Applies a clamped velocity impulse around equilibrium (`rest`).
    pub fn kick(&mut self, vel: f32, reduced_motion: bool) {
        if reduced_motion {
            self.snap_rest();
            return;
        }
        self.spring.target = self.rest;
        self.spring.velocity = (self.spring.velocity + vel).clamp(-40.0, 40.0);
    }

    /// Displaces the spring directly and imparts a velocity kick.
    pub fn trigger_offset(&mut self, offset: f32, vel: f32, reduced_motion: bool) {
        if reduced_motion {
            self.snap_rest();
            return;
        }
        self.spring.value = self.rest + offset;
        self.spring.target = self.rest;
        self.spring.velocity = vel.clamp(-40.0, 40.0);
    }

    pub fn snap_rest(&mut self) {
        self.spring.snap(self.rest);
    }

    #[inline]
    pub fn value(&self) -> f32 {
        self.spring.value
    }

    #[inline]
    pub fn offset(&self) -> f32 {
        self.spring.value - self.rest
    }

    #[inline]
    pub fn is_settled(&self) -> bool {
        self.spring.is_settled()
    }

    pub fn step(&mut self, dt: f32, reduced_motion: bool) -> bool {
        self.spring.target = self.rest;
        self.spring.step(dt, reduced_motion)
    }
}

/// Tactile press-squash → release pop-overshoot → settle recoil spring pair for buttons, pills,
/// chips, toggles, and reaction badges.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SquashSpring {
    pub press: SpringF32,
    pub recoil: ImpulseSpring,
    was_pressed: bool,
    pub squash_x: f32,
    pub squash_y: f32,
    pub pop_strength: f32,
}

impl Default for SquashSpring {
    fn default() -> Self {
        Self::playful()
    }
}

impl SquashSpring {
    pub const fn playful() -> Self {
        Self {
            press: SpringF32::new(0.0, 480.0, 32.0),
            recoil: ImpulseSpring::playful(0.0),
            was_pressed: false,
            squash_x: 0.04,
            squash_y: 0.08,
            pop_strength: 6.5,
        }
    }

    pub const fn gentle() -> Self {
        Self {
            press: SpringF32::new(0.0, 500.0, 38.0),
            recoil: ImpulseSpring::new(0.0, 420.0, 30.0),
            was_pressed: false,
            squash_x: 0.015,
            squash_y: 0.03,
            pop_strength: 2.5,
        }
    }

    /// Updates pressed state; releasing from pressed automatically kicks a tactile pop recoil.
    pub fn set_pressed(&mut self, pressed: bool, reduced_motion: bool) {
        if reduced_motion {
            self.press.snap(if pressed { 1.0 } else { 0.0 });
            self.recoil.snap_rest();
            self.was_pressed = pressed;
            return;
        }
        self.press.set_target(if pressed { 1.0 } else { 0.0 });
        if self.was_pressed && !pressed {
            self.recoil.kick(self.pop_strength, false);
        }
        self.was_pressed = pressed;
    }

    /// Triggers a standalone celebratory pop (e.g. reaction toggle, badge update, toggle flip).
    pub fn pop(&mut self, strength: f32, reduced_motion: bool) {
        self.recoil.kick(strength, reduced_motion);
    }

    pub fn step(&mut self, dt: f32, reduced_motion: bool) -> bool {
        let a = self.press.step(dt, reduced_motion);
        let b = self.recoil.step(dt, reduced_motion);
        a || b
    }

    #[inline]
    pub fn is_settled(&self) -> bool {
        self.press.is_settled() && self.recoil.is_settled()
    }

    /// Returns `(scale_x, scale_y)` combining press squash (`wider / shorter`) with release pop.
    pub fn scale_xy(&self) -> (f32, f32) {
        let p = self.press.value.clamp(0.0, 1.0);
        let r = self.recoil.offset().clamp(-0.35, 0.55);
        let sx = (1.0 + self.squash_x * p + r * 0.14).clamp(0.84, 1.18);
        let sy = (1.0 - self.squash_y * p + r * 0.18).clamp(0.84, 1.18);
        (sx, sy)
    }

    /// Morphs `rect` symmetrically around its center using [`Self::scale_xy`].
    pub fn morph_rect(&self, rect: Rect) -> Rect {
        if rect.is_empty() {
            return rect;
        }
        let (sx, sy) = self.scale_xy();
        if (sx - 1.0).abs() < 0.001 && (sy - 1.0).abs() < 0.001 {
            return rect;
        }
        let nw = rect.w * sx;
        let nh = rect.h * sy;
        Rect::new(
            rect.x + (rect.w - nw) * 0.5,
            rect.y + (rect.h - nh) * 0.5,
            nw,
            nh,
        )
    }
}

/// Maps clamped scroll velocity into subtle jelly-wave row lag, micro-lean, and elastic stretch
/// that decays strictly to `0.0` once scrolling settles.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ScrollLean {
    pub velocity_spring: SpringF32,
    pub max_velocity: f32,
    pub max_offset_dp: f32,
    pub row_lag_dp: f32,
    pub max_stretch_ratio: f32,
}

impl Default for ScrollLean {
    fn default() -> Self {
        Self::playful()
    }
}

impl ScrollLean {
    pub const fn playful() -> Self {
        Self {
            velocity_spring: SpringF32::new(0.0, 210.0, 24.0),
            max_velocity: 2200.0,
            max_offset_dp: 5.5,
            row_lag_dp: 0.65,
            max_stretch_ratio: 0.018,
        }
    }

    pub const fn subtle() -> Self {
        Self {
            velocity_spring: SpringF32::new(0.0, 260.0, 30.0),
            max_velocity: 2400.0,
            max_offset_dp: 2.2,
            row_lag_dp: 0.25,
            max_stretch_ratio: 0.006,
        }
    }

    /// Updates lean spring from raw scroll velocity (dp/s). Returns `true` while non-zero.
    pub fn update(&mut self, scroll_velocity: f32, dt: f32, reduced_motion: bool) -> bool {
        if reduced_motion {
            let changed = self.velocity_spring.value.abs() > 0.001;
            self.velocity_spring.snap(0.0);
            return changed;
        }
        let max_v = self.max_velocity.max(1.0);
        let norm = (scroll_velocity / max_v).clamp(-1.0, 1.0);
        self.velocity_spring.set_target(norm);
        let active = self.velocity_spring.step(dt, false);
        if !active && self.velocity_spring.target == 0.0 {
            self.velocity_spring.snap(0.0);
        }
        active || self.velocity_spring.value.abs() > 0.002
    }

    #[inline]
    pub fn normalized(&self) -> f32 {
        self.velocity_spring.value.clamp(-1.0, 1.0)
    }

    /// Subtle per-row vertical elastic lag (`±max_offset_dp`) for jelly-wave scrolling.
    #[inline]
    pub fn row_offset_y(&self, visible_index: usize) -> f32 {
        let n = self.normalized();
        if n.abs() < 0.003 {
            return 0.0;
        }
        let wave = (visible_index.min(10) as f32 * self.row_lag_dp).min(self.max_offset_dp);
        (-n * wave).clamp(-self.max_offset_dp, self.max_offset_dp)
    }

    /// Very gentle horizontal card micro-tilt (`±2.2dp`) that keeps text effortlessly readable.
    #[inline]
    pub fn row_tilt_x(&self, visible_index: usize) -> f32 {
        let n = self.normalized();
        if n.abs() < 0.003 {
            return 0.0;
        }
        let sign = if visible_index.is_multiple_of(2) {
            1.0
        } else {
            -1.0
        };
        (n * sign * (self.max_offset_dp * 0.25)).clamp(-2.2, 2.2)
    }

    /// Subtle vertical stretch factor (`1.0 ..= 1.0 + max_stretch_ratio`) during fast flings.
    #[inline]
    pub fn stretch_y(&self) -> f32 {
        1.0 + self.normalized().abs() * self.max_stretch_ratio
    }

    #[inline]
    pub fn is_settled(&self) -> bool {
        self.velocity_spring.is_settled() && self.velocity_spring.value.abs() < 0.002
    }
}

/// Stateless viewport parallax & overscroll peek helpers.
pub struct ScrollParallax;

impl ScrollParallax {
    /// Computes clamped vertical parallax shift (`±max_shift_dp`) based on item position in viewport.
    #[inline]
    pub fn offset(
        item_center_y: f32,
        viewport_center_y: f32,
        viewport_height: f32,
        max_shift_dp: f32,
        reduced_motion: bool,
    ) -> f32 {
        if reduced_motion || viewport_height <= 1.0 || max_shift_dp <= 0.0 {
            return 0.0;
        }
        let rel = ((item_center_y - viewport_center_y) / (viewport_height * 0.5)).clamp(-1.0, 1.0);
        rel * max_shift_dp
    }

    /// Maps rubber-band `overscroll` (`-max..=+max`) into eased `0.0..=1.0` peek progress.
    #[inline]
    pub fn overscroll_peek(overscroll: f32, max_overscroll: f32, reduced_motion: bool) -> f32 {
        if reduced_motion || max_overscroll <= 0.0 {
            return 0.0;
        }
        let frac = (overscroll.abs() / max_overscroll).clamp(0.0, 1.0);
        Ease::CubicOut.eval(frac)
    }
}

/// Generic particle primitive shape rendered via batched SDF/FX passes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum ParticleShape {
    #[default]
    Sparkle,
    Ring,
    Dot,
    Confetti,
    Crumb,
}

/// Lightweight pooled UI particle with ballistic motion, drag, spin, and smooth fade/scale curves.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Particle {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub gravity: f32,
    pub drag: f32,
    pub age: f32,
    pub life: f32,
    pub size: f32,
    pub rotation: f32,
    pub spin: f32,
    pub color: Color,
    pub shape: ParticleShape,
}

impl Particle {
    #[inline]
    pub fn progress(&self) -> f32 {
        (self.age / self.life.max(0.01)).clamp(0.0, 1.0)
    }

    #[inline]
    pub fn alpha(&self) -> f32 {
        if self.age < 0.0 {
            return 0.0;
        }
        let t = self.progress();
        if t < 0.12 {
            t / 0.12
        } else {
            (1.0 - (t - 0.12) / 0.88).powf(1.35)
        }
    }

    #[inline]
    pub fn scale(&self) -> f32 {
        if self.age < 0.0 {
            return 0.0;
        }
        let t = self.progress();
        match self.shape {
            ParticleShape::Ring => 0.35 + 1.45 * Ease::CubicOut.eval(t),
            ParticleShape::Sparkle => {
                if t < 0.25 {
                    0.4 + 0.85 * (t / 0.25)
                } else {
                    1.25 * (1.0 - (t - 0.25) / 0.75).max(0.0)
                }
            }
            _ => {
                if t < 0.18 {
                    0.5 + 0.65 * (t / 0.18)
                } else {
                    1.15 - 0.45 * ((t - 0.18) / 0.82)
                }
            }
        }
    }
}

/// Fixed-capacity, zero-heap-churn UI particle pool with deterministic PRNG and instant
/// `reduced_motion` clearing.
#[derive(Debug, Clone)]
pub struct ParticlePool {
    particles: Vec<Particle>,
    max_particles: usize,
    rng_state: u64,
}

impl Default for ParticlePool {
    fn default() -> Self {
        Self::new(Self::DEFAULT_MAX_PARTICLES)
    }
}

impl ParticlePool {
    pub const DEFAULT_MAX_PARTICLES: usize = 128;

    pub fn new(max_particles: usize) -> Self {
        let cap = max_particles.max(1);
        Self {
            particles: Vec::with_capacity(cap),
            max_particles: cap,
            rng_state: 0x9E37_79B9_7F4A_7C15,
        }
    }

    #[inline]
    fn next_u32(&mut self) -> u32 {
        // Fast deterministic SplitMix64 step — zero external RNG dependencies.
        self.rng_state = self.rng_state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.rng_state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 32) as u32
    }

    #[inline]
    fn next_f32(&mut self) -> f32 {
        (self.next_u32() as f32) / (u32::MAX as f32)
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.particles.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.particles.is_empty()
    }

    #[inline]
    pub fn capacity(&self) -> usize {
        self.max_particles
    }

    #[inline]
    pub fn active(&self) -> &[Particle] {
        &self.particles
    }

    pub fn clear(&mut self) {
        self.particles.clear();
    }

    /// Spawns a single particle if `!reduced_motion`, evicting the oldest entry if at capacity
    /// without ever growing the underlying `Vec` past `max_particles`.
    pub fn spawn(&mut self, particle: Particle, reduced_motion: bool) {
        if reduced_motion {
            return;
        }
        if self.particles.len() >= self.max_particles {
            let mut oldest_idx = 0usize;
            let mut oldest_age = f32::NEG_INFINITY;
            for (i, p) in self.particles.iter().enumerate() {
                if p.age > oldest_age {
                    oldest_age = p.age;
                    oldest_idx = i;
                }
            }
            self.particles[oldest_idx] = particle;
        } else {
            self.particles.push(particle);
        }
    }

    /// Emits a radial burst of twinkling sparkles (toggle ON, reaction pop, check off, unlock).
    pub fn emit_sparkle_burst(
        &mut self,
        x: f32,
        y: f32,
        color: Color,
        count: usize,
        reduced_motion: bool,
    ) {
        if reduced_motion || count == 0 {
            return;
        }
        let n = count.min(24);
        for i in 0..n {
            let base_ang = (i as f32 / n as f32) * std::f32::consts::TAU;
            let jitter = (self.next_f32() - 0.5) * 0.45;
            let ang = base_ang + jitter;
            let speed = 38.0 + self.next_f32() * 68.0;
            let life = 0.34 + self.next_f32() * 0.24;
            let size = 5.5 + self.next_f32() * 4.5;
            let rotation = self.next_f32() * std::f32::consts::TAU;
            let spin = (self.next_f32() - 0.5) * 7.0;
            self.spawn(
                Particle {
                    x,
                    y,
                    vx: ang.cos() * speed,
                    vy: ang.sin() * speed - 22.0,
                    gravity: 95.0,
                    drag: 3.4,
                    age: 0.0,
                    life,
                    size,
                    rotation,
                    spin,
                    color,
                    shape: if i.is_multiple_of(3) {
                        ParticleShape::Dot
                    } else {
                        ParticleShape::Sparkle
                    },
                },
                false,
            );
        }
    }

    /// Emits celebratory tumbling confetti shards (proposal greenlight, ship pop, auth unlock).
    pub fn emit_confetti_burst(
        &mut self,
        x: f32,
        y: f32,
        colors: &[Color],
        count: usize,
        reduced_motion: bool,
    ) {
        if reduced_motion || count == 0 || colors.is_empty() {
            return;
        }
        let n = count.min(32);
        for i in 0..n {
            let spread = (self.next_f32() - 0.5) * 2.4;
            let ang = -std::f32::consts::FRAC_PI_2 + spread;
            let speed = 85.0 + self.next_f32() * 140.0;
            let color = colors[i % colors.len()];
            let px = x + (self.next_f32() - 0.5) * 14.0;
            let age = -(self.next_f32() * 0.05);
            let life = 0.65 + self.next_f32() * 0.45;
            let size = 5.0 + self.next_f32() * 3.5;
            let rotation = self.next_f32() * std::f32::consts::TAU;
            let spin = (self.next_f32() - 0.5) * 11.0;
            self.spawn(
                Particle {
                    x: px,
                    y,
                    vx: ang.cos() * speed,
                    vy: ang.sin() * speed,
                    gravity: 260.0,
                    drag: 2.1,
                    age,
                    life,
                    size,
                    rotation,
                    spin,
                    color,
                    shape: if i.is_multiple_of(4) {
                        ParticleShape::Sparkle
                    } else {
                        ParticleShape::Confetti
                    },
                },
                false,
            );
        }
    }

    /// Emits warm falling crumbs/dust motes (gauge celebration, playful impact).
    pub fn emit_crumb_burst(
        &mut self,
        x: f32,
        y: f32,
        color: Color,
        count: usize,
        reduced_motion: bool,
    ) {
        if reduced_motion || count == 0 {
            return;
        }
        let n = count.min(18);
        for _ in 0..n {
            let ang = -std::f32::consts::FRAC_PI_2 + (self.next_f32() - 0.5) * 2.6;
            let speed = 34.0 + self.next_f32() * 56.0;
            let px = x + (self.next_f32() - 0.5) * 16.0;
            let py = y + (self.next_f32() - 0.5) * 8.0;
            let life = 0.45 + self.next_f32() * 0.35;
            let size = 3.5 + self.next_f32() * 3.0;
            let rotation = self.next_f32() * std::f32::consts::TAU;
            let spin = (self.next_f32() - 0.5) * 6.0;
            self.spawn(
                Particle {
                    x: px,
                    y: py,
                    vx: ang.cos() * speed,
                    vy: ang.sin() * speed,
                    gravity: 165.0,
                    drag: 1.8,
                    age: 0.0,
                    life,
                    size,
                    rotation,
                    spin,
                    color,
                    shape: ParticleShape::Crumb,
                },
                false,
            );
        }
    }

    /// Emits a single expanding ring pop centered at `(x, y)`.
    pub fn emit_ring_pop(
        &mut self,
        x: f32,
        y: f32,
        color: Color,
        size: f32,
        reduced_motion: bool,
    ) {
        self.spawn(
            Particle {
                x,
                y,
                vx: 0.0,
                vy: 0.0,
                gravity: 0.0,
                drag: 0.0,
                age: 0.0,
                life: 0.38,
                size: size.max(12.0),
                rotation: 0.0,
                spin: 0.0,
                color,
                shape: ParticleShape::Ring,
            },
            reduced_motion,
        );
    }

    /// Advances all pooled particles. Immediately clears everything on `reduced_motion`.
    /// Returns `true` if any particle remains active (or if a reduced-motion clear just occurred).
    pub fn step(&mut self, dt: f32, reduced_motion: bool) -> bool {
        if reduced_motion {
            let had_any = !self.particles.is_empty();
            self.particles.clear();
            return had_any;
        }
        let dt = dt.clamp(0.0, 0.05);
        let mut i = 0;
        while i < self.particles.len() {
            let p = &mut self.particles[i];
            p.age += dt;
            if p.age >= p.life {
                self.particles.swap_remove(i);
                continue;
            }
            if p.age >= 0.0 {
                if p.drag > 0.0 {
                    let damp = (-p.drag * dt).exp();
                    p.vx *= damp;
                    p.vy *= damp;
                }
                p.vy += p.gravity * dt;
                p.x += p.vx * dt;
                p.y += p.vy * dt;
                p.rotation += p.spin * dt;
            }
            i += 1;
        }
        !self.particles.is_empty()
    }
}

/// Lifecycle phase of an [`AnimatedPresence`] enter/exit spring state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum PresencePhase {
    #[default]
    Hidden,
    Entering,
    Visible,
    Exiting,
}

/// Enter/exit spring state machine ensuring popovers, modals, context menus, banners, and toasts
/// animate smoothly on BOTH open AND close without abrupt vanishing or stuck idle springs.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AnimatedPresence {
    pub target_open: bool,
    pub progress: SpringF32,
    pub enter_stiffness: f32,
    pub enter_damping: f32,
    pub exit_stiffness: f32,
    pub exit_damping: f32,
    pub phase: PresencePhase,
}

impl Default for AnimatedPresence {
    fn default() -> Self {
        Self::modal(false)
    }
}

impl AnimatedPresence {
    pub const fn with_springs(
        open: bool,
        enter_stiffness: f32,
        enter_damping: f32,
        exit_stiffness: f32,
        exit_damping: f32,
    ) -> Self {
        let initial = if open { 1.0 } else { 0.0 };
        Self {
            target_open: open,
            progress: SpringF32::new(initial, enter_stiffness, enter_damping),
            enter_stiffness,
            enter_damping,
            exit_stiffness,
            exit_damping,
            phase: if open {
                PresencePhase::Visible
            } else {
                PresencePhase::Hidden
            },
        }
    }

    /// Elastic enter (`380 / 24`) + crisp damped exit (`480 / 38`) tuned for modals & dialogs.
    pub const fn modal(open: bool) -> Self {
        Self::with_springs(open, 380.0, 24.0, 480.0, 38.0)
    }

    /// Bouncy pop-in (`440 / 23`) + rapid clean vanish (`520 / 40`) tuned for popovers & context menus.
    pub const fn popover(open: bool) -> Self {
        Self::with_springs(open, 440.0, 23.0, 520.0, 40.0)
    }

    /// Playful slide-up settle (`400 / 22`) + smooth shrink exit (`460 / 36`) tuned for toasts & banners.
    pub const fn toast(open: bool) -> Self {
        Self::with_springs(open, 400.0, 22.0, 460.0, 36.0)
    }

    pub fn set_open(&mut self, open: bool) {
        if self.target_open == open {
            return;
        }
        self.target_open = open;
        self.progress.set_target(if open { 1.0 } else { 0.0 });
        self.phase = if open {
            PresencePhase::Entering
        } else {
            PresencePhase::Exiting
        };
    }

    pub fn snap(&mut self, open: bool) {
        self.target_open = open;
        self.progress.snap(if open { 1.0 } else { 0.0 });
        self.phase = if open {
            PresencePhase::Visible
        } else {
            PresencePhase::Hidden
        };
    }

    /// Steps the presence spring with preset scaling. Returns `true` while still animating.
    pub fn step_with_preset(&mut self, dt: f32, preset: MotionPreset, reduced_motion: bool) -> bool {
        let rm = reduced_motion || preset.is_reduced();
        if self.target_open {
            let (k, d) = preset.scale_spring(self.enter_stiffness, self.enter_damping);
            self.progress.stiffness = k;
            self.progress.damping = d;
        } else {
            self.progress.stiffness = self.exit_stiffness;
            self.progress.damping = self.exit_damping;
        }
        self.step(dt, rm)
    }

    /// Steps the presence spring. Returns `true` while still animating.
    pub fn step(&mut self, dt: f32, reduced_motion: bool) -> bool {
        self.progress.set_target(if self.target_open { 1.0 } else { 0.0 });
        if reduced_motion {
            let changed = self.progress.step(dt, true);
            self.phase = if self.target_open {
                PresencePhase::Visible
            } else {
                PresencePhase::Hidden
            };
            return changed;
        }
        let active = self.progress.step(dt, false);
        if !self.target_open && self.progress.value <= 0.005 {
            self.progress.snap(0.0);
            self.phase = PresencePhase::Hidden;
            return false;
        }
        if !active {
            self.phase = if self.target_open {
                PresencePhase::Visible
            } else {
                PresencePhase::Hidden
            };
        } else {
            self.phase = if self.target_open {
                PresencePhase::Entering
            } else {
                PresencePhase::Exiting
            };
        }
        active
    }

    #[inline]
    pub fn should_render(&self) -> bool {
        self.target_open || self.progress.value > 0.005
    }

    #[inline]
    pub fn is_interactive(&self) -> bool {
        self.target_open
    }

    /// Raw spring progress (may slightly overshoot `1.0` during elastic open).
    #[inline]
    pub fn value(&self) -> f32 {
        self.progress.value
    }

    /// Clamped `0.0..=1.0` opacity suitable for alpha fades.
    #[inline]
    pub fn alpha(&self) -> f32 {
        self.progress.value.clamp(0.0, 1.0)
    }

    /// Scale interpolating from `min_scale` to `1.0` (preserving subtle elastic overshoot when entering).
    #[inline]
    pub fn scale(&self, min_scale: f32) -> f32 {
        (min_scale + (1.0 - min_scale) * self.progress.value).clamp(min_scale * 0.85, 1.08)
    }

    /// Vertical translation interpolating from `travel_dp` to `0.0` (with gentle overshoot).
    #[inline]
    pub fn slide_y(&self, travel_dp: f32) -> f32 {
        (1.0 - self.progress.value) * travel_dp
    }

    #[inline]
    pub fn is_settled(&self) -> bool {
        matches!(self.phase, PresencePhase::Hidden | PresencePhase::Visible)
            && self.progress.is_settled()
    }
}

#[derive(Debug, Clone, Copy)]
struct BankEntry {
    spring: SpringF32,
    last_touched_frame: u64,
    idle_secs: f32,
    active: bool,
}

/// Lightweight keyed spring bank for hover lifts, presses, entrances, and glides
/// with automatic bounded settled-spring pruning so long-running apps never leak memory.
#[derive(Debug)]
pub struct AnimBank {
    springs: HashMap<u64, BankEntry>,
    frame: u64,
    max_springs: usize,
    idle_ttl_secs: f32,
    preset: MotionPreset,
    pruned_last_step: usize,
    total_pruned: u64,
    peak_springs: usize,
    last_motion_state: SpringMotionState,
}

impl Default for AnimBank {
    fn default() -> Self {
        Self::new()
    }
}

impl AnimBank {
    pub const DEFAULT_MAX_SPRINGS: usize = 2048;
    pub const DEFAULT_IDLE_TTL_SECS: f32 = 30.0;

    pub fn new() -> Self {
        Self {
            springs: HashMap::new(),
            frame: 0,
            max_springs: Self::DEFAULT_MAX_SPRINGS,
            idle_ttl_secs: Self::DEFAULT_IDLE_TTL_SECS,
            preset: MotionPreset::CozyChaos,
            pruned_last_step: 0,
            total_pruned: 0,
            peak_springs: 0,
            last_motion_state: SpringMotionState::Idle,
        }
    }

    pub fn with_preset(mut self, preset: MotionPreset) -> Self {
        self.preset = preset;
        self
    }

    pub fn set_preset(&mut self, preset: MotionPreset) {
        self.preset = preset;
    }

    #[inline]
    pub const fn preset(&self) -> MotionPreset {
        self.preset
    }

    pub fn with_max_springs(mut self, max_springs: usize) -> Self {
        self.max_springs = max_springs;
        self
    }

    pub fn with_idle_ttl_secs(mut self, idle_ttl_secs: f32) -> Self {
        self.idle_ttl_secs = idle_ttl_secs.max(0.0);
        self
    }

    pub fn set_max_springs(&mut self, max_springs: usize) {
        self.max_springs = max_springs;
    }

    pub fn set_idle_ttl_secs(&mut self, idle_ttl_secs: f32) {
        self.idle_ttl_secs = idle_ttl_secs.max(0.0);
    }

    pub fn max_springs(&self) -> usize {
        self.max_springs
    }

    pub fn idle_ttl_secs(&self) -> f32 {
        self.idle_ttl_secs
    }

    pub fn len(&self) -> usize {
        self.springs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.springs.is_empty()
    }

    pub fn active_count(&self) -> usize {
        self.springs.values().filter(|e| e.active).count()
    }

    #[inline]
    pub const fn motion_state(&self) -> SpringMotionState {
        self.last_motion_state
    }

    pub fn telemetry(&self, active_particles: usize) -> AnimTelemetry {
        AnimTelemetry {
            active_springs: self.active_count(),
            total_springs: self.springs.len(),
            active_particles,
            pruned_springs_last_step: self.pruned_last_step,
            total_pruned_springs: self.total_pruned,
            max_springs_capacity: self.max_springs,
            peak_springs: self.peak_springs,
        }
    }

    pub fn clear(&mut self) {
        self.springs.clear();
        self.last_motion_state = SpringMotionState::Idle;
    }

    pub fn remove(&mut self, key: u64) -> bool {
        self.springs.remove(&key).is_some()
    }

    /// Deterministic 64-bit FNV-1a key.
    pub fn key(label: &str) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in label.bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h
    }

    /// Zero-allocation composite FNV-1a key matching `key(&format!("{prefix}:{id}"))`.
    pub fn key2(prefix: &str, id: &str) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in prefix.bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h ^= b':' as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
        for b in id.bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h
    }

    /// Zero-allocation 3-part composite FNV-1a key matching `key(&format!("{a}:{b}:{c}"))`.
    pub fn key3(a: &str, b: &str, c: &str) -> u64 {
        let mut h = Self::key2(a, b);
        h ^= b':' as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
        for byte in c.bytes() {
            h ^= byte as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h
    }

    /// Zero-allocation integer composite key avoiding `format!` inside hot render loops.
    pub fn key_u64(prefix: &str, id: u64) -> u64 {
        let mut h = Self::key(prefix);
        h ^= b':' as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
        for byte in id.to_le_bytes() {
            h ^= byte as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h
    }

    pub fn value(&self, key: u64, default: f32) -> f32 {
        self.springs
            .get(&key)
            .map(|e| e.spring.value)
            .unwrap_or(default)
    }

    pub fn animate(&mut self, key: u64, target: f32, stiffness: f32, damping: f32) -> f32 {
        let (k, d) = self.preset.scale_spring(stiffness, damping);
        let frame = self.frame;
        let entry = self.springs.entry(key).or_insert_with(|| BankEntry {
            spring: SpringF32::new(target, k, d),
            last_touched_frame: frame,
            idle_secs: 0.0,
            active: false,
        });
        entry.spring.stiffness = k;
        entry.spring.damping = d;
        entry.spring.set_target(target);
        if self.preset.is_reduced() {
            entry.spring.snap(target);
        }
        entry.last_touched_frame = frame;
        entry.idle_secs = 0.0;
        entry.active = !entry.spring.is_settled();
        let val = entry.spring.value;
        self.peak_springs = self.peak_springs.max(self.springs.len());
        val
    }

    /// Paired zero-allocation hover + press spring helper for tactile interactive controls.
    ///
    /// Uses deterministic `key3` hashing with zero heap formatting, scales spring physics via
    /// `self.preset`, avoids allocating entries for untouched resting controls (`!hovered && !pressed`),
    /// and returns `(hover_t, press_t)`.
    pub fn animate_hover_press(
        &mut self,
        prefix: &str,
        id: &str,
        hovered: bool,
        pressed: bool,
    ) -> (f32, f32) {
        let hk = Self::key3(prefix, id, "h");
        let pk = Self::key3(prefix, id, "p");
        let ht = if !hovered && !self.springs.contains_key(&hk) {
            0.0
        } else {
            self.animate_from(hk, 0.0, if hovered { 1.0 } else { 0.0 }, 380.0, 28.0)
        };
        let pt = if !pressed && !self.springs.contains_key(&pk) {
            0.0
        } else {
            self.animate_from(pk, 0.0, if pressed { 1.0 } else { 0.0 }, 520.0, 32.0)
        };
        (ht, pt)
    }

    /// Paired zero-allocation hover + press + release-pop recoil helper returning
    /// `(hover_t, press_t, pop_recoil)` for bouncy tactile controls.
    pub fn animate_hover_press_squash(
        &mut self,
        prefix: &str,
        id: &str,
        hovered: bool,
        pressed: bool,
    ) -> (f32, f32, f32) {
        let pk = Self::key3(prefix, id, "p");
        let was_pressed = self
            .springs
            .get(&pk)
            .is_some_and(|e| e.spring.target > 0.5);
        let (ht, pt) = self.animate_hover_press(prefix, id, hovered, pressed);
        let rk = Self::key3(prefix, id, "r");
        let recoil = if self.preset.is_reduced() {
            0.0
        } else {
            if was_pressed && !pressed {
                let strength = 6.5 * self.preset.overshoot_scale();
                if strength > 0.1 {
                    self.impulse(rk, 0.0, strength, 360.0, 15.0);
                }
            }
            if self.springs.contains_key(&rk) {
                self.animate(rk, 0.0, 360.0, 15.0)
            } else {
                0.0
            }
        };
        (ht, pt, recoil)
    }

    /// Zero-allocation integer-ID variant of [`Self::animate_hover_press_squash`].
    pub fn animate_hover_press_squash_u64(
        &mut self,
        prefix: &str,
        id: u64,
        hovered: bool,
        pressed: bool,
    ) -> (f32, f32, f32) {
        let base = Self::key_u64(prefix, id);
        let hk = base.wrapping_mul(0x0000_0100_0000_01b3) ^ 0x68;
        let pk = base.wrapping_mul(0x0000_0100_0000_01b3) ^ 0x70;
        let rk = base.wrapping_mul(0x0000_0100_0000_01b3) ^ 0x72;
        let was_pressed = self
            .springs
            .get(&pk)
            .is_some_and(|e| e.spring.target > 0.5);
        let ht = if !hovered && !self.springs.contains_key(&hk) {
            0.0
        } else {
            self.animate_from(hk, 0.0, if hovered { 1.0 } else { 0.0 }, 380.0, 28.0)
        };
        let pt = if !pressed && !self.springs.contains_key(&pk) {
            0.0
        } else {
            self.animate_from(pk, 0.0, if pressed { 1.0 } else { 0.0 }, 520.0, 32.0)
        };
        let recoil = if self.preset.is_reduced() {
            0.0
        } else {
            if was_pressed && !pressed {
                let strength = 6.5 * self.preset.overshoot_scale();
                if strength > 0.1 {
                    self.impulse(rk, 0.0, strength, 360.0, 15.0);
                }
            }
            if self.springs.contains_key(&rk) {
                self.animate(rk, 0.0, 360.0, 15.0)
            } else {
                0.0
            }
        };
        (ht, pt, recoil)
    }

    pub fn animate_from(
        &mut self,
        key: u64,
        initial: f32,
        target: f32,
        stiffness: f32,
        damping: f32,
    ) -> f32 {
        let (k, d) = self.preset.scale_spring(stiffness, damping);
        let start = if self.preset.is_reduced() {
            target
        } else {
            initial
        };
        let frame = self.frame;
        let entry = self.springs.entry(key).or_insert_with(|| BankEntry {
            spring: SpringF32::new(start, k, d),
            last_touched_frame: frame,
            idle_secs: 0.0,
            active: !self.preset.is_reduced(),
        });
        entry.spring.stiffness = k;
        entry.spring.damping = d;
        entry.spring.set_target(target);
        if self.preset.is_reduced() {
            entry.spring.snap(target);
        }
        entry.last_touched_frame = frame;
        entry.idle_secs = 0.0;
        entry.active = !entry.spring.is_settled();
        let val = entry.spring.value;
        self.peak_springs = self.peak_springs.max(self.springs.len());
        val
    }

    pub fn impulse(&mut self, key: u64, base: f32, vel: f32, stiffness: f32, damping: f32) {
        if self.preset.is_reduced() {
            return;
        }
        let (k, d) = self.preset.scale_spring(stiffness, damping);
        let scaled_vel = vel * self.preset.overshoot_scale().max(0.25);
        let frame = self.frame;
        let entry = self.springs.entry(key).or_insert_with(|| BankEntry {
            spring: SpringF32::new(base, k, d),
            last_touched_frame: frame,
            idle_secs: 0.0,
            active: true,
        });
        entry.spring.stiffness = k;
        entry.spring.damping = d;
        entry.spring.target = base;
        entry.spring.velocity = scaled_vel;
        entry.last_touched_frame = frame;
        entry.idle_secs = 0.0;
        entry.active = true;
        self.peak_springs = self.peak_springs.max(self.springs.len());
    }

    /// Steps every spring in the bank and prunes expired or over-capacity settled springs.
    /// Returns `true` if any spring is still animating.
    pub fn step_all(&mut self, dt: f32, reduced_motion: bool) -> bool {
        self.frame = self.frame.wrapping_add(1);
        let safe_dt = dt.max(0.0);
        let rm = reduced_motion || self.preset.is_reduced();
        let mut any_active = false;

        for entry in self.springs.values_mut() {
            if entry.spring.step(safe_dt, rm) {
                entry.active = !rm;
                entry.idle_secs = 0.0;
                any_active = true;
            } else {
                entry.active = false;
                entry.idle_secs += safe_dt;
            }
        }

        let pruned = self.prune_settled();
        self.pruned_last_step = pruned;
        self.total_pruned = self.total_pruned.saturating_add(pruned as u64);
        self.last_motion_state = if any_active {
            if rm {
                SpringMotionState::ReducedSnap
            } else {
                SpringMotionState::Animating
            }
        } else {
            SpringMotionState::Idle
        };
        any_active
    }

    /// Prunes settled springs exceeding `idle_ttl_secs` and, if still above `max_springs`,
    /// evicts the oldest-touched settled springs until within budget. Active springs are never evicted.
    pub fn prune_settled(&mut self) -> usize {
        let before = self.springs.len();
        let ttl = self.idle_ttl_secs;
        if ttl > 0.0 {
            self.springs
                .retain(|_, entry| entry.active || entry.idle_secs < ttl);
        }

        if self.springs.len() > self.max_springs {
            let excess = self.springs.len() - self.max_springs;
            let mut settled: Vec<(u64, u64, f32)> = self
                .springs
                .iter()
                .filter(|(_, e)| !e.active)
                .map(|(&k, e)| (k, e.last_touched_frame, e.idle_secs))
                .collect();
            settled.sort_by(|a, b| {
                a.1.cmp(&b.1)
                    .then_with(|| b.2.total_cmp(&a.2))
                    .then_with(|| a.0.cmp(&b.0))
            });
            for (k, _, _) in settled.into_iter().take(excess) {
                self.springs.remove(&k);
            }
        }

        before.saturating_sub(self.springs.len())
    }
}

/// Celebratory floating emoji/particle burst (reaction pop, double-tap heart, sparkle).
#[derive(Debug, Clone, PartialEq)]
pub struct FloatingBurst {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub age: f32,
    pub life: f32,
    pub text: String,
    pub color: Color,
    pub size: f32,
}

impl FloatingBurst {
    pub fn step_all(bursts: &mut Vec<Self>, dt: f32) -> bool {
        for b in bursts.iter_mut() {
            b.age += dt;
            b.x += b.vx * dt;
            b.y += b.vy * dt;
            b.vx *= (-1.8 * dt).exp();
            b.vy += 28.0 * dt;
        }
        bursts.retain(|b| b.age < b.life);
        !bursts.is_empty()
    }

    pub fn alpha(&self) -> f32 {
        let t = (self.age / self.life.max(0.01)).clamp(0.0, 1.0);
        if t < 0.14 {
            t / 0.14
        } else {
            (1.0 - (t - 0.14) / 0.86).powf(1.3)
        }
    }

    pub fn scale(&self) -> f32 {
        let t = (self.age / self.life.max(0.01)).clamp(0.0, 1.0);
        if t < 0.22 {
            0.55 + 0.65 * (t / 0.22)
        } else {
            1.20 - 0.28 * ((t - 0.22) / 0.78)
        }
    }
}

/// Smooth programmatic scroll animation (e.g. jumping to a target item or anchor).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SmoothScrollAnim {
    pub start_offset: f32,
    pub target_offset: f32,
    pub elapsed: f32,
    pub duration: f32,
}

/// Momentum scroll state with configurable `sticky_to_bottom` tracking and `rubber_band` overscroll.
#[derive(Debug, Clone)]
pub struct MomentumScroll {
    pub offset: f32,
    pub velocity: f32,
    pub overscroll: f32,
    pub content_height: f32,
    pub viewport_height: f32,
    /// When `true`, content/viewport growth while pinned or near the bottom keeps the
    /// viewport anchored to the bottom (ideal for live feeds & streams).
    pub sticky_to_bottom: bool,
    /// When `true`, touch dragging or flinging past scroll bounds produces damped ±56dp
    /// elastic overscroll; when `false`, scrolling clamps hard to `[0.0, max_offset()]`.
    pub rubber_band: bool,
    pub pinned_to_bottom: bool,
    pub smooth_scroll: Option<SmoothScrollAnim>,
}

impl Default for MomentumScroll {
    fn default() -> Self {
        Self {
            offset: 0.0,
            velocity: 0.0,
            overscroll: 0.0,
            content_height: 0.0,
            viewport_height: 0.0,
            sticky_to_bottom: true,
            rubber_band: true,
            pinned_to_bottom: true,
            smooth_scroll: None,
        }
    }
}

impl MomentumScroll {
    /// Arrival tolerance (dp) below which a programmatic jump is considered landed.
    pub const SMOOTH_SCROLL_ARRIVAL_EPS: f32 = 1.0;

    /// Creates a top-anchored scroll state (`sticky_to_bottom = false`, `pinned_to_bottom = false`).
    pub fn top_anchored() -> Self {
        Self {
            sticky_to_bottom: false,
            pinned_to_bottom: false,
            ..Self::default()
        }
    }

    /// Creates a sticky-to-bottom scroll state (default).
    pub fn sticky_bottom() -> Self {
        Self::default()
    }

    pub fn with_sticky_to_bottom(mut self, sticky: bool) -> Self {
        self.sticky_to_bottom = sticky;
        if !sticky {
            self.pinned_to_bottom = false;
        }
        self
    }

    pub fn with_rubber_band(mut self, enabled: bool) -> Self {
        self.rubber_band = enabled;
        if !enabled {
            self.overscroll = 0.0;
        }
        self
    }

    pub fn max_offset(&self) -> f32 {
        (self.content_height - self.viewport_height).max(0.0)
    }

    pub fn distance_from_bottom(&self) -> f32 {
        (self.max_offset() - self.offset).max(0.0)
    }

    pub fn is_near_bottom(&self, threshold_dp: f32) -> bool {
        self.distance_from_bottom() <= threshold_dp
    }

    pub fn is_smooth_scrolling(&self) -> bool {
        self.smooth_scroll.is_some()
    }

    pub fn smooth_scroll_target(&self) -> Option<f32> {
        self.smooth_scroll.map(|a| a.target_offset)
    }

    fn update_pinned(&mut self, value: bool) {
        self.pinned_to_bottom = self.sticky_to_bottom && value;
    }

    /// Starts a smooth programmatic scroll toward `target_offset` (or snaps immediately
    /// when `reduced_motion` is enabled or already within `SMOOTH_SCROLL_ARRIVAL_EPS`).
    /// Returns `true` if `offset` is already at / snapped to the clamped target.
    pub fn start_smooth_scroll(&mut self, target_offset: f32, reduced_motion: bool) -> bool {
        let clamped = target_offset.clamp(0.0, self.max_offset());
        self.velocity = 0.0;
        self.overscroll = 0.0;
        let dist = (clamped - self.offset).abs();
        if reduced_motion || dist <= Self::SMOOTH_SCROLL_ARRIVAL_EPS {
            self.offset = clamped;
            self.smooth_scroll = None;
            let near = self.is_near_bottom(24.0);
            self.update_pinned(near);
            return true;
        }
        let duration = (0.24 + (dist / 2400.0).sqrt() * 0.20).clamp(0.26, 0.44);
        self.smooth_scroll = Some(SmoothScrollAnim {
            start_offset: self.offset,
            target_offset: clamped,
            elapsed: 0.0,
            duration,
        });
        if clamped < self.offset {
            self.pinned_to_bottom = false;
        } else {
            let near = self.is_near_bottom(24.0);
            self.update_pinned(near);
        }
        false
    }

    /// Updates the destination of an in-flight programmatic scroll without jerking if
    /// intermediate layout measurements slightly shift the target row's offset.
    pub fn retarget_smooth_scroll(&mut self, new_target: f32) {
        let clamped = new_target.clamp(0.0, self.max_offset());
        if let Some(ref mut anim) = self.smooth_scroll
            && (anim.target_offset - clamped).abs() > 0.5
        {
            let remaining = (anim.duration - anim.elapsed).max(0.12);
            anim.start_offset = self.offset;
            anim.target_offset = clamped;
            anim.elapsed = 0.0;
            anim.duration = remaining;
        }
    }

    /// Cancels any active programmatic scroll animation, leaving `offset` at its current position.
    pub fn cancel_smooth_scroll(&mut self) -> bool {
        self.smooth_scroll.take().is_some()
    }

    pub fn on_viewport_height_changed(&mut self, new_viewport_h: f32) {
        if self.viewport_height <= 1.0 {
            self.viewport_height = new_viewport_h;
            if let Some(mut anim) = self.smooth_scroll {
                let new_max = self.max_offset();
                self.offset = self.offset.clamp(0.0, new_max);
                anim.start_offset = anim.start_offset.clamp(0.0, new_max);
                anim.target_offset = anim.target_offset.clamp(0.0, new_max);
                self.smooth_scroll = Some(anim);
            } else if self.sticky_to_bottom && self.pinned_to_bottom {
                self.offset = self.max_offset();
            } else {
                self.offset = self.offset.clamp(0.0, self.max_offset());
            }
            return;
        }
        if (new_viewport_h - self.viewport_height).abs() <= 0.5 {
            return;
        }
        let prev_vp = self.viewport_height;
        let was_near = self.sticky_to_bottom && (self.pinned_to_bottom || self.is_near_bottom(80.0));
        self.viewport_height = new_viewport_h;
        let new_max = self.max_offset();
        if let Some(mut anim) = self.smooth_scroll {
            self.offset = self.offset.clamp(0.0, new_max);
            anim.start_offset = anim.start_offset.clamp(0.0, new_max);
            anim.target_offset = anim.target_offset.clamp(0.0, new_max);
            self.smooth_scroll = Some(anim);
            let pin = anim.target_offset >= anim.start_offset && self.is_near_bottom(24.0);
            self.update_pinned(pin);
            return;
        }
        if !self.sticky_to_bottom {
            self.offset = self.offset.clamp(0.0, new_max);
            self.pinned_to_bottom = false;
            return;
        }
        if was_near && self.velocity >= -1.0 {
            self.offset = new_max;
            self.velocity = 0.0;
            self.overscroll = 0.0;
            self.pinned_to_bottom = true;
        } else {
            self.offset = (self.offset + (prev_vp - new_viewport_h)).clamp(0.0, new_max);
        }
    }

    pub fn update_bounds(&mut self, content_h: f32, viewport_h: f32) {
        let prev_max = self.max_offset();
        let prev_vp = self.viewport_height;
        let was_near = self.sticky_to_bottom && (self.pinned_to_bottom || self.is_near_bottom(80.0));
        self.content_height = content_h;
        self.viewport_height = viewport_h;
        let new_max = self.max_offset();
        if let Some(mut anim) = self.smooth_scroll {
            self.offset = self.offset.clamp(0.0, new_max);
            anim.start_offset = anim.start_offset.clamp(0.0, new_max);
            anim.target_offset = anim.target_offset.clamp(0.0, new_max);
            self.smooth_scroll = Some(anim);
            let pin = anim.target_offset >= anim.start_offset && self.is_near_bottom(24.0);
            self.update_pinned(pin);
            return;
        }
        if !self.sticky_to_bottom {
            self.offset = self.offset.clamp(0.0, new_max);
            self.pinned_to_bottom = false;
            return;
        }
        if self.velocity >= -1.0
            && (self.pinned_to_bottom || (was_near && new_max > prev_max + 0.5))
        {
            self.offset = new_max;
            self.velocity = 0.0;
            self.overscroll = 0.0;
            self.pinned_to_bottom = true;
        } else if prev_vp > 1.0 && (viewport_h - prev_vp).abs() > 0.5 {
            self.offset = (self.offset + (prev_vp - viewport_h)).clamp(0.0, new_max);
        } else {
            self.offset = self.offset.clamp(0.0, new_max);
        }
    }

    /// Updates scroll bounds for top-anchored panels (sidebars, rails, modals, pickers).
    pub fn update_bounds_top(&mut self, content_h: f32, viewport_h: f32) {
        self.content_height = content_h.max(0.0);
        self.viewport_height = viewport_h.max(0.0);
        self.pinned_to_bottom = false;
        self.smooth_scroll = None;
        self.offset = self.offset.clamp(0.0, self.max_offset());
    }

    /// Updates scroll bounds while preserving a specific anchor offset (e.g., when
    /// prepending older history) without snapping to the bottom.
    pub fn update_bounds_anchored(&mut self, content_h: f32, viewport_h: f32, anchored_offset: f32) {
        self.content_height = content_h.max(0.0);
        self.viewport_height = viewport_h.max(0.0);
        self.smooth_scroll = None;
        self.offset = anchored_offset.clamp(0.0, self.max_offset());
        self.overscroll = 0.0;
        self.pinned_to_bottom = false;
    }

    /// Resets a scroll view cleanly to the top.
    pub fn reset_top(&mut self) {
        self.offset = 0.0;
        self.velocity = 0.0;
        self.overscroll = 0.0;
        self.pinned_to_bottom = false;
        self.smooth_scroll = None;
    }

    pub fn scroll_by(&mut self, delta_y: f32) {
        self.smooth_scroll = None;
        self.offset = (self.offset + delta_y).clamp(0.0, self.max_offset());
        self.overscroll = 0.0;
        if delta_y < 0.0 {
            self.pinned_to_bottom = false;
        } else {
            let near = self.is_near_bottom(24.0);
            self.update_pinned(near);
        }
    }

    /// Touch drag with optional damped overscroll resistance (±56dp) when `rubber_band` is `true`.
    pub fn scroll_by_touch(&mut self, delta_y: f32) {
        self.smooth_scroll = None;
        let max_o = self.max_offset();
        let next = self.offset + delta_y;
        if next < 0.0 {
            self.offset = 0.0;
            if self.rubber_band {
                self.overscroll = (self.overscroll + delta_y * 0.35).clamp(-56.0, 0.0);
            } else {
                self.overscroll = 0.0;
            }
        } else if next > max_o {
            self.offset = max_o;
            if self.rubber_band {
                self.overscroll = (self.overscroll + delta_y * 0.35).clamp(0.0, 56.0);
            } else {
                self.overscroll = 0.0;
            }
        } else if self.rubber_band
            && ((self.overscroll < -0.5 && delta_y > 0.0)
                || (self.overscroll > 0.5 && delta_y < 0.0))
        {
            self.overscroll += delta_y * 0.65;
            if self.overscroll.abs() < 1.0 {
                self.overscroll = 0.0;
            }
        } else {
            self.offset = next;
            self.overscroll = 0.0;
        }
        if delta_y < 0.0 && next < max_o {
            self.pinned_to_bottom = false;
        } else if next >= max_o {
            self.update_pinned(true);
        } else {
            let near = self.is_near_bottom(24.0);
            self.update_pinned(near);
        }
    }

    /// Adds smooth momentum impulse for desktop mouse-wheel scrolling.
    pub fn wheel_scroll(&mut self, delta_y: f32) {
        self.smooth_scroll = None;
        let impulse = delta_y * 6.5;
        if self.velocity.signum() != impulse.signum() {
            self.velocity = impulse;
        } else {
            self.velocity = (self.velocity * 0.55 + impulse).clamp(-2800.0, 2800.0);
        }
        if delta_y < 0.0 {
            self.pinned_to_bottom = false;
        } else {
            let near = self.is_near_bottom(24.0);
            self.update_pinned(near);
        }
    }

    pub fn fling(&mut self, vel_y: f32) {
        self.smooth_scroll = None;
        self.velocity = vel_y.clamp(-4200.0, 4200.0);
        if vel_y < 0.0 {
            self.pinned_to_bottom = false;
        }
    }

    pub fn scroll_to_bottom(&mut self) {
        self.smooth_scroll = None;
        self.offset = self.max_offset();
        self.velocity = 0.0;
        self.overscroll = 0.0;
        self.update_pinned(true);
    }

    pub fn step(&mut self, dt: f32) -> bool {
        let dt = dt.clamp(0.0, 0.05);
        if let Some(mut anim) = self.smooth_scroll {
            self.velocity = 0.0;
            self.overscroll = 0.0;
            let max_o = self.max_offset();
            anim.target_offset = anim.target_offset.clamp(0.0, max_o);
            anim.elapsed += dt;
            let t = if anim.duration <= 1e-4 {
                1.0
            } else {
                (anim.elapsed / anim.duration).clamp(0.0, 1.0)
            };
            let ease = Ease::CubicOut.eval(t);
            self.offset = (anim.start_offset + (anim.target_offset - anim.start_offset) * ease)
                .clamp(0.0, max_o);
            if t >= 1.0 || (self.offset - anim.target_offset).abs() <= 0.25 {
                self.offset = anim.target_offset;
                self.smooth_scroll = None;
                let near = self.is_near_bottom(24.0);
                self.update_pinned(near);
                return true;
            }
            if anim.target_offset < anim.start_offset {
                self.pinned_to_bottom = false;
            } else {
                let near = self.is_near_bottom(24.0);
                self.update_pinned(near);
            }
            self.smooth_scroll = Some(anim);
            return true;
        }
        let mut active = false;
        if self.rubber_band && self.overscroll.abs() >= 0.4 {
            self.overscroll *= (-12.0 * dt).exp();
            if self.overscroll.abs() < 0.4 {
                self.overscroll = 0.0;
            } else {
                active = true;
            }
        } else {
            self.overscroll = 0.0;
        }
        if self.velocity.abs() < 4.0 {
            self.velocity = 0.0;
            return active;
        }
        let vel = self.velocity;
        self.offset += vel * dt;
        let max_o = self.max_offset();
        if self.offset < 0.0 {
            self.offset = 0.0;
            if self.rubber_band {
                self.overscroll = (self.overscroll + vel * dt * 0.35).clamp(-56.0, 0.0);
            } else {
                self.overscroll = 0.0;
            }
            self.velocity = 0.0;
            if vel < 0.0 {
                self.pinned_to_bottom = false;
            }
        } else if self.offset > max_o {
            self.offset = max_o;
            if self.rubber_band {
                self.overscroll = (self.overscroll + vel * dt * 0.35).clamp(0.0, 56.0);
            } else {
                self.overscroll = 0.0;
            }
            self.velocity = 0.0;
            self.update_pinned(true);
        } else {
            let decay = (-4.2 * dt).exp();
            self.velocity *= decay;
            if vel < 0.0 {
                self.pinned_to_bottom = false;
            } else {
                let near = self.is_near_bottom(24.0);
                self.update_pinned(near);
            }
        }
        active || self.velocity.abs() >= 4.0 || self.overscroll.abs() >= 0.4
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GestureKind {
    Tap { x: i32, y: i32 },
    DoubleTap { x: i32, y: i32 },
    ContextMenu { x: i32, y: i32 },
    SwipeReply { start_x: i32, start_y: i32 },
}

/// Unified touch/mouse gesture recognizer:
/// - 450ms long-press (<10dp drift) -> `ContextMenu`
/// - Horizontal swipe (>48dp) -> `SwipeReply`
/// - Tap & 320ms DoubleTap (<22dp)
#[derive(Debug, Default)]
pub struct GestureTracker {
    active_id: Option<u64>,
    start_x: f32,
    start_y: f32,
    last_x: f32,
    last_y: f32,
    start_time: Option<Instant>,
    start_secs: Option<f64>,
    long_press_fired: bool,
    swipe_offset_x: f32,
    last_tap_at: Option<Instant>,
    last_tap_secs: Option<f64>,
    last_tap_pos: (f32, f32),
}

impl GestureTracker {
    pub const LONG_PRESS_DURATION: Duration = Duration::from_millis(450);
    pub const LONG_PRESS_SECS: f64 = 0.45;
    pub const DOUBLE_TAP_WINDOW_SECS: f64 = 0.32;
    pub const LONG_PRESS_SLOP_DP: f32 = 10.0;
    pub const SWIPE_REPLY_TRIGGER_DP: f32 = 48.0;

    pub fn on_down(&mut self, id: u64, x: f32, y: f32) {
        self.active_id = Some(id);
        self.start_x = x;
        self.start_y = y;
        self.last_x = x;
        self.last_y = y;
        self.start_time = Some(Instant::now());
        self.start_secs = None;
        self.long_press_fired = false;
        self.swipe_offset_x = 0.0;
    }

    /// Deterministic/WASM-friendly variant of `on_down` using explicit monotonic seconds.
    pub fn on_down_at(&mut self, id: u64, x: f32, y: f32, now_secs: f64) {
        self.active_id = Some(id);
        self.start_x = x;
        self.start_y = y;
        self.last_x = x;
        self.last_y = y;
        self.start_time = None;
        self.start_secs = Some(now_secs);
        self.long_press_fired = false;
        self.swipe_offset_x = 0.0;
    }

    pub fn on_move(&mut self, id: u64, x: f32, y: f32) {
        if self.active_id != Some(id) {
            return;
        }
        self.last_x = x;
        self.last_y = y;
        let dx = x - self.start_x;
        let dy = y - self.start_y;
        if dx.abs() > dy.abs() * 1.35 && dx.abs() > 8.0 {
            self.swipe_offset_x = dx.clamp(-78.0, 78.0);
        }
    }

    pub fn poll_long_press(&mut self) -> Option<GestureKind> {
        if self.active_id.is_none() || self.long_press_fired {
            return None;
        }
        let start = self.start_time?;
        let drift = (self.last_x - self.start_x).hypot(self.last_y - self.start_y);
        if drift > Self::LONG_PRESS_SLOP_DP {
            return None;
        }
        if start.elapsed() >= Self::LONG_PRESS_DURATION {
            self.long_press_fired = true;
            return Some(GestureKind::ContextMenu {
                x: self.last_x.round() as i32,
                y: self.last_y.round() as i32,
            });
        }
        None
    }

    /// Deterministic/WASM-friendly variant of `poll_long_press`.
    pub fn poll_long_press_at(&mut self, now_secs: f64) -> Option<GestureKind> {
        if self.active_id.is_none() || self.long_press_fired {
            return None;
        }
        let start = self.start_secs?;
        let drift = (self.last_x - self.start_x).hypot(self.last_y - self.start_y);
        if drift > Self::LONG_PRESS_SLOP_DP {
            return None;
        }
        if now_secs - start >= Self::LONG_PRESS_SECS {
            self.long_press_fired = true;
            return Some(GestureKind::ContextMenu {
                x: self.last_x.round() as i32,
                y: self.last_y.round() as i32,
            });
        }
        None
    }

    pub fn swipe_offset_x(&self) -> f32 {
        self.swipe_offset_x
    }

    pub fn cancel(&mut self, id: u64) {
        if self.active_id == Some(id) {
            self.active_id = None;
            self.start_time = None;
            self.start_secs = None;
            self.long_press_fired = false;
            self.swipe_offset_x = 0.0;
        }
    }

    pub fn on_up(&mut self, id: u64, x: f32, y: f32) -> Option<GestureKind> {
        if self.active_id != Some(id) {
            return None;
        }
        self.active_id = None;
        let dx = x - self.start_x;
        let dy = y - self.start_y;
        let fired_lp = self.long_press_fired;
        let sx = self.start_x;
        let sy = self.start_y;
        self.swipe_offset_x = 0.0;
        self.start_time = None;
        self.start_secs = None;
        if fired_lp {
            return None;
        }
        if dx.abs() >= Self::SWIPE_REPLY_TRIGGER_DP && dx.abs() > dy.abs() * 1.5 {
            return Some(GestureKind::SwipeReply {
                start_x: sx.round() as i32,
                start_y: sy.round() as i32,
            });
        }
        if dx.hypot(dy) <= Self::LONG_PRESS_SLOP_DP {
            let now = Instant::now();
            if let Some(prev) = self.last_tap_at
                && now.duration_since(prev) <= Duration::from_millis(320)
                && (x - self.last_tap_pos.0).hypot(y - self.last_tap_pos.1) < 22.0
            {
                self.last_tap_at = None;
                return Some(GestureKind::DoubleTap {
                    x: x.round() as i32,
                    y: y.round() as i32,
                });
            }
            self.last_tap_at = Some(now);
            self.last_tap_pos = (x, y);
            return Some(GestureKind::Tap {
                x: x.round() as i32,
                y: y.round() as i32,
            });
        }
        None
    }

    /// Deterministic/WASM-friendly variant of `on_up`.
    pub fn on_up_at(&mut self, id: u64, x: f32, y: f32, now_secs: f64) -> Option<GestureKind> {
        if self.active_id != Some(id) {
            return None;
        }
        self.active_id = None;
        let dx = x - self.start_x;
        let dy = y - self.start_y;
        let fired_lp = self.long_press_fired;
        let sx = self.start_x;
        let sy = self.start_y;
        self.swipe_offset_x = 0.0;
        self.start_time = None;
        self.start_secs = None;
        if fired_lp {
            return None;
        }
        if dx.abs() >= Self::SWIPE_REPLY_TRIGGER_DP && dx.abs() > dy.abs() * 1.5 {
            return Some(GestureKind::SwipeReply {
                start_x: sx.round() as i32,
                start_y: sy.round() as i32,
            });
        }
        if dx.hypot(dy) <= Self::LONG_PRESS_SLOP_DP {
            if let Some(prev) = self.last_tap_secs
                && (now_secs - prev) <= Self::DOUBLE_TAP_WINDOW_SECS
                && (x - self.last_tap_pos.0).hypot(y - self.last_tap_pos.1) < 22.0
            {
                self.last_tap_secs = None;
                return Some(GestureKind::DoubleTap {
                    x: x.round() as i32,
                    y: y.round() as i32,
                });
            }
            self.last_tap_secs = Some(now_secs);
            self.last_tap_pos = (x, y);
            return Some(GestureKind::Tap {
                x: x.round() as i32,
                y: y.round() as i32,
            });
        }
        None
    }
}

/// Tracks dirtiness, continuous FX, and dynamic display refresh-rate frame pacing
/// so idle windows draw 0 frames/sec while animations adapt seamlessly to 60Hz–480Hz displays.
#[derive(Debug)]
pub struct FrameScheduler {
    pub dirty: bool,
    pub continuous_fx: bool,
    refresh_hz: f32,
    min_dt: f32,
    max_dt: f32,
    last_frame: Option<Instant>,
    start_time: Option<Instant>,
    manual_elapsed_secs: f32,
}

impl Default for FrameScheduler {
    fn default() -> Self {
        Self::new()
    }
}

impl FrameScheduler {
    pub const DEFAULT_REFRESH_HZ: f32 = 60.0;
    pub const MIN_REFRESH_HZ: f32 = 24.0;
    pub const MAX_REFRESH_HZ: f32 = 480.0;
    pub const DEFAULT_MAX_DT: f32 = 0.05;

    pub fn new() -> Self {
        Self::with_refresh_hz(Self::DEFAULT_REFRESH_HZ)
    }

    pub fn with_refresh_hz(hz: f32) -> Self {
        let clamped_hz = hz.clamp(Self::MIN_REFRESH_HZ, Self::MAX_REFRESH_HZ);
        let now = Self::try_now();
        Self {
            dirty: true,
            continuous_fx: false,
            refresh_hz: clamped_hz,
            min_dt: 0.001,
            max_dt: Self::DEFAULT_MAX_DT,
            last_frame: now,
            start_time: now,
            manual_elapsed_secs: 0.0,
        }
    }

    fn try_now() -> Option<Instant> {
        #[cfg(target_arch = "wasm32")]
        {
            None
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            Some(Instant::now())
        }
    }

    /// Updates the target display refresh rate in Hz (clamped to `24.0..=480.0`).
    pub fn set_refresh_hz(&mut self, hz: f32) {
        if hz.is_finite() {
            self.refresh_hz = hz.clamp(Self::MIN_REFRESH_HZ, Self::MAX_REFRESH_HZ);
        }
    }

    pub const fn refresh_hz(&self) -> f32 {
        self.refresh_hz
    }

    /// Target frame interval (`1.0 / refresh_hz`) as a `Duration`.
    pub fn frame_interval(&self) -> Duration {
        Duration::from_secs_f64(1.0 / self.refresh_hz as f64)
    }

    /// Target frame interval in seconds.
    pub fn frame_interval_secs(&self) -> f32 {
        1.0 / self.refresh_hz
    }

    pub fn set_max_dt(&mut self, max_dt: f32) {
        if max_dt.is_finite() {
            self.max_dt = max_dt.clamp(0.004, 0.25);
        }
    }

    pub fn max_dt(&self) -> f32 {
        self.max_dt
    }

    /// Clamps a raw delta time to `[min_dt, max_dt]` so pauses/hitches never destabilize physics.
    pub fn clamp_dt(&self, raw_dt: f32) -> f32 {
        if !raw_dt.is_finite() {
            return self.frame_interval_secs().clamp(self.min_dt, self.max_dt);
        }
        raw_dt.clamp(self.min_dt, self.max_dt)
    }

    /// Returns the next frame pacing deadline relative to the last frame timestamp (native).
    pub fn next_frame_deadline(&self) -> Option<Instant> {
        self.last_frame.map(|last| last + self.frame_interval())
    }

    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    pub fn elapsed_secs(&self) -> f32 {
        if let Some(start) = self.start_time {
            start.elapsed().as_secs_f32()
        } else {
            self.manual_elapsed_secs
        }
    }

    /// Begins a frame using wall-clock time on native platforms (or the target frame interval
    /// if no monotonic clock is available), returning clamped `dt` in seconds.
    pub fn begin_frame(&mut self) -> f32 {
        self.dirty = false;
        if let Some(now) = Self::try_now() {
            let raw = self
                .last_frame
                .map(|last| now.duration_since(last).as_secs_f32())
                .unwrap_or_else(|| self.frame_interval_secs());
            self.last_frame = Some(now);
            if self.start_time.is_none() {
                self.start_time = Some(now);
            }
            self.clamp_dt(raw)
        } else {
            let dt = self.clamp_dt(self.frame_interval_secs());
            self.manual_elapsed_secs += dt;
            dt
        }
    }

    /// Begins a frame with an externally supplied `raw_dt` (ideal for tests and WASM rAF loops).
    pub fn begin_frame_dt(&mut self, raw_dt: f32) -> f32 {
        self.dirty = false;
        let dt = self.clamp_dt(raw_dt);
        self.manual_elapsed_secs += dt;
        dt
    }

    pub fn should_redraw(&self, springs_active: bool) -> bool {
        self.dirty || springs_active || self.continuous_fx
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easing_endpoints_and_monotonic_shapes() {
        for ease in [
            Ease::Linear,
            Ease::CubicIn,
            Ease::CubicOut,
            Ease::CubicInOut,
            Ease::QuintOut,
            Ease::QuintInOut,
            Ease::BackOut,
            Ease::ElasticOut,
            Ease::OutExpo,
            Ease::SineInOut,
        ] {
            assert_eq!(ease.eval(0.0), 0.0);
            assert_eq!(ease.eval(1.0), 1.0);
            assert_eq!(ease.eval(-1.0), 0.0);
            assert_eq!(ease.eval(2.0), 1.0);
        }
        assert!(Ease::BackOut.eval(0.5) > 1.0);
        assert!(Ease::CubicOut.eval(0.5) > 0.5);
        assert!((Ease::CubicInOut.eval(0.5) - 0.5).abs() < 1e-5);
        assert!(Ease::OutExpo.eval(0.5) > 0.95);
    }

    #[test]
    fn spring_vec2_and_color_settle_cleanly() {
        let mut v = SpringVec2::snappy(0.0, 0.0);
        v.set_target(100.0, -50.0);
        let mut active = true;
        for _ in 0..120 {
            active = v.step(1.0 / 60.0, false);
            if !active {
                break;
            }
        }
        assert!(!active);
        assert_eq!(v.point(), Point::new(100.0, -50.0));

        let mut sc = SpringColor::new(Color::BLACK);
        sc.set_target(Color::WHITE);
        assert!(sc.step(0.016, true));
        assert_eq!(sc.current(), Color::WHITE);
        assert!(!sc.step(0.016, true));
    }

    #[test]
    fn anim_bank_prunes_settled_springs_by_ttl_and_capacity() {
        let mut bank = AnimBank::new().with_max_springs(4).with_idle_ttl_secs(5.0);

        // Insert 6 springs that start settled (initial == target).
        for i in 0..6 {
            let k = AnimBank::key2("row", &i.to_string());
            bank.animate(k, 1.0, 420.0, 32.0);
        }
        // Step once: capacity cap (4) prunes the 2 oldest settled springs.
        let active = bank.step_all(0.016, false);
        assert!(!active);
        assert_eq!(bank.len(), 4);

        // Add an actively animating spring that must NOT be pruned while moving.
        let moving = AnimBank::key("moving_pill");
        bank.animate_from(moving, 0.0, 100.0, 220.0, 24.0);
        assert!(bank.step_all(0.016, false));
        assert!(bank.value(moving, -1.0) > 0.0);

        // Advance enough time past idle_ttl_secs: settled springs get pruned by TTL.
        for _ in 0..400 {
            bank.step_all(0.05, false);
        }
        assert_eq!(bank.len(), 0);
    }

    #[test]
    fn momentum_scroll_sticky_and_rubber_band_toggles() {
        // 1. Sticky-to-bottom enabled (default): tracks bottom on content growth.
        let mut sticky = MomentumScroll::sticky_bottom();
        sticky.update_bounds(2000.0, 600.0);
        assert_eq!(sticky.offset, 1400.0);
        assert!(sticky.pinned_to_bottom);
        sticky.update_bounds(2400.0, 600.0);
        assert_eq!(sticky.offset, 1800.0);

        // 2. Sticky-to-bottom disabled: stays at top when content grows.
        let mut top = MomentumScroll::top_anchored();
        assert!(!top.sticky_to_bottom);
        top.update_bounds(2000.0, 600.0);
        assert_eq!(top.offset, 0.0);
        assert!(!top.pinned_to_bottom);
        top.update_bounds(2500.0, 600.0);
        assert_eq!(top.offset, 0.0);

        // 3. Rubber band enabled vs disabled on touch overscroll.
        let mut bouncy = MomentumScroll::top_anchored().with_rubber_band(true);
        bouncy.update_bounds(1000.0, 500.0);
        bouncy.scroll_by_touch(-40.0);
        assert!(bouncy.overscroll < 0.0);

        let mut rigid = MomentumScroll::top_anchored().with_rubber_band(false);
        rigid.update_bounds(1000.0, 500.0);
        rigid.scroll_by_touch(-40.0);
        assert_eq!(rigid.overscroll, 0.0);
        assert_eq!(rigid.offset, 0.0);
        rigid.fling(-2000.0);
        rigid.step(0.05);
        assert_eq!(rigid.overscroll, 0.0);
    }

    #[test]
    fn frame_scheduler_dynamic_refresh_hz_and_clamping() {
        let mut sched = FrameScheduler::new();
        assert_eq!(sched.refresh_hz(), 60.0);
        assert!((sched.frame_interval_secs() - (1.0 / 60.0)).abs() < 1e-5);

        sched.set_refresh_hz(120.0);
        assert_eq!(sched.refresh_hz(), 120.0);
        assert!((sched.frame_interval_secs() - (1.0 / 120.0)).abs() < 1e-5);

        // Clamps extreme refresh rates safely.
        sched.set_refresh_hz(1000.0);
        assert_eq!(sched.refresh_hz(), FrameScheduler::MAX_REFRESH_HZ);
        sched.set_refresh_hz(5.0);
        assert_eq!(sched.refresh_hz(), FrameScheduler::MIN_REFRESH_HZ);

        // Clamps frame hitches to max_dt (0.05s) and tiny dts to min_dt.
        assert_eq!(sched.begin_frame_dt(1.5), FrameScheduler::DEFAULT_MAX_DT);
        assert_eq!(sched.begin_frame_dt(0.0), 0.001);
        assert!(!sched.should_redraw(false));
        assert!(sched.should_redraw(true));
        sched.mark_dirty();
        assert!(sched.should_redraw(false));
    }

    #[test]
    fn gesture_tracker_deterministic_tap_double_tap_long_press_and_swipe() {
        let mut g = GestureTracker::default();
        g.on_down_at(1, 50.0, 50.0, 1.0);
        assert_eq!(g.on_up_at(1, 52.0, 51.0, 1.05), Some(GestureKind::Tap { x: 52, y: 51 }));

        g.on_down_at(2, 53.0, 52.0, 1.2);
        assert_eq!(
            g.on_up_at(2, 54.0, 52.0, 1.25),
            Some(GestureKind::DoubleTap { x: 54, y: 52 })
        );

        g.on_down_at(3, 100.0, 100.0, 2.0);
        assert_eq!(g.poll_long_press_at(2.3), None);
        assert_eq!(
            g.poll_long_press_at(2.5),
            Some(GestureKind::ContextMenu { x: 100, y: 100 })
        );
        assert_eq!(g.on_up_at(3, 100.0, 100.0, 2.6), None);

        g.on_down_at(4, 100.0, 100.0, 3.0);
        g.on_move(4, 160.0, 102.0);
        assert!(g.swipe_offset_x() > 48.0);
        assert_eq!(
            g.on_up_at(4, 160.0, 102.0, 3.1),
            Some(GestureKind::SwipeReply {
                start_x: 100,
                start_y: 100,
            })
        );
    }

    #[test]
    fn keyboard_shrink_and_smooth_scroll_parity() {
        let mut s = MomentumScroll::default();
        s.update_bounds(2000.0, 680.0);
        assert_eq!(s.offset, 1320.0);
        assert!(s.pinned_to_bottom);

        s.on_viewport_height_changed(340.0);
        assert_eq!(s.offset, 1660.0);
        assert!(s.pinned_to_bottom);

        assert!(!s.start_smooth_scroll(400.0, false));
        assert!(s.is_smooth_scrolling());
        let mut frames = 0;
        while s.is_smooth_scrolling() && frames < 40 {
            assert!(s.step(0.02));
            frames += 1;
        }
        assert!(!s.is_smooth_scrolling());
        assert!((s.offset - 400.0).abs() <= MomentumScroll::SMOOTH_SCROLL_ARRIVAL_EPS);
    }

    #[test]
    fn spring_stability_at_low_fps_and_floating_burst_lifecycle() {
        for (name, mut sp) in [
            ("modal", SpringF32::modal(0.0)),
            ("snappy", SpringF32::snappy(0.0)),
            ("gentle", SpringF32::gentle(0.0)),
        ] {
            sp.set_target(1.0);
            let mut settled = false;
            for frame in 0..60 {
                let active = sp.step(0.05, false);
                assert!(
                    sp.value >= -0.05 && sp.value <= 1.25,
                    "{name} frame {frame}: unstable value {}",
                    sp.value
                );
                if !active {
                    settled = true;
                    break;
                }
            }
            assert!(settled, "{name} did not settle");
            assert!((sp.value - 1.0).abs() < 0.001);
        }

        let mut bursts = vec![FloatingBurst {
            x: 100.0,
            y: 200.0,
            vx: 20.0,
            vy: -80.0,
            age: 0.0,
            life: 0.5,
            text: "*".into(),
            color: Color::WHITE,
            size: 16.0,
        }];
        assert!(FloatingBurst::step_all(&mut bursts, 0.1));
        assert!(bursts[0].alpha() > 0.0);
        assert!(bursts[0].scale() > 0.55);
        assert!(!FloatingBurst::step_all(&mut bursts, 0.5));
        assert!(bursts.is_empty());
    }

    #[test]
    fn wheel_scroll_and_anchored_bounds_parity() {
        let mut s = MomentumScroll::default();
        s.update_bounds(2000.0, 680.0);
        assert!(s.pinned_to_bottom);

        s.wheel_scroll(-30.0);
        assert!(!s.pinned_to_bottom);
        assert!(s.step(0.05));
        let after_step = s.offset;
        assert!(after_step < 1320.0);
        s.update_bounds(2000.0, 680.0);
        assert_eq!(s.offset, after_step);

        s.update_bounds_anchored(3000.0, 680.0, 1280.0);
        assert_eq!(s.offset, 1280.0);
        assert!(!s.pinned_to_bottom);
    }

    #[test]
    fn stagger_config_caps_total_delay_and_honors_reduced_motion() {
        let cfg = StaggerConfig::list();
        assert_eq!(cfg.delay_for(0), 0.0);
        assert!((cfg.delay_for(1) - cfg.step).abs() < 1e-6);
        // Very deep indices must clamp to max_total_delay so long lists never lag.
        assert!((cfg.delay_for(500) - cfg.max_total_delay).abs() < 1e-6);
        assert_eq!(cfg.progress(500, 0.0, true), 1.0);
        assert_eq!(cfg.eased(500, 0.0, true), 1.0);
        assert!(cfg.is_complete(500, 0.0, true));

        let p0 = stagger_progress(0, 0.0, 0.03, 0.24, 0.11);
        let p2 = stagger_progress(2, 0.0, 0.03, 0.24, 0.11);
        let p99 = stagger_progress(99, 0.0, 0.03, 0.24, 0.50);
        assert!(p0 > p2 && p2 > 0.0);
        assert_eq!(p99, 1.0);
        assert!(cfg.is_complete(500, cfg.total_duration(500), false));
    }

    #[test]
    fn squash_spring_press_squashes_release_pops_and_settles_cleanly() {
        let mut sq = SquashSpring::playful();
        let base = Rect::new(10.0, 20.0, 100.0, 40.0);
        assert_eq!(sq.morph_rect(base), base);

        sq.set_pressed(true, false);
        for _ in 0..12 {
            sq.step(1.0 / 60.0, false);
        }
        let (sx_p, sy_p) = sq.scale_xy();
        assert!(sx_p > 1.01, "expected wider squash on press, got sx={sx_p}");
        assert!(sy_p < 0.98, "expected shorter squash on press, got sy={sy_p}");

        // Releasing fires a positive recoil overshoot, then settles strictly back to (1.0, 1.0).
        sq.set_pressed(false, false);
        let mut max_sy = 0.0_f32;
        let mut active = true;
        for _ in 0..180 {
            active = sq.step(1.0 / 60.0, false);
            max_sy = max_sy.max(sq.scale_xy().1);
            if !active {
                break;
            }
        }
        assert!(max_sy > 1.01, "expected pop overshoot on release, max_sy={max_sy}");
        assert!(!active && sq.is_settled());
        assert_eq!(sq.scale_xy(), (1.0, 1.0));

        // Reduced motion snaps with zero recoil.
        sq.set_pressed(true, true);
        sq.set_pressed(false, true);
        assert!(sq.is_settled());
        assert_eq!(sq.scale_xy(), (1.0, 1.0));
    }

    #[test]
    fn scroll_lean_and_parallax_clamp_and_settle_to_zero() {
        let mut lean = ScrollLean::playful();
        assert!(lean.is_settled());
        assert!(lean.update(1800.0, 1.0 / 60.0, false));
        for _ in 0..10 {
            lean.update(1800.0, 1.0 / 60.0, false);
        }
        let off1 = lean.row_offset_y(1);
        let off5 = lean.row_offset_y(5);
        assert!(off1.abs() > 0.05);
        assert!(off5.abs() >= off1.abs());
        assert!(off5.abs() <= lean.max_offset_dp + 1e-4);
        assert!(lean.stretch_y() > 1.0);

        // Decays strictly to zero when scroll stops (zero idle redraws).
        let mut active = true;
        for _ in 0..180 {
            active = lean.update(0.0, 1.0 / 60.0, false);
            if !active {
                break;
            }
        }
        assert!(!active && lean.is_settled());
        assert_eq!(lean.row_offset_y(5), 0.0);
        assert_eq!(lean.row_tilt_x(5), 0.0);

        // Reduced motion zeroes immediately.
        lean.update(2000.0, 1.0 / 60.0, false);
        lean.update(2000.0, 1.0 / 60.0, true);
        assert!(lean.is_settled());
        assert_eq!(ScrollParallax::offset(100.0, 300.0, 600.0, 12.0, true), 0.0);
        assert!(ScrollParallax::offset(100.0, 300.0, 600.0, 12.0, false) < 0.0);
        assert_eq!(ScrollParallax::overscroll_peek(-28.0, 56.0, true), 0.0);
        assert!(ScrollParallax::overscroll_peek(-28.0, 56.0, false) > 0.5);
    }

    #[test]
    fn particle_pool_is_bounded_zero_churn_and_clears_on_reduced_motion() {
        let mut pool = ParticlePool::new(16);
        pool.emit_sparkle_burst(100.0, 100.0, Color::WHITE, 10, false);
        pool.emit_confetti_burst(100.0, 100.0, &[Color::WHITE, Color::BLACK], 20, false);
        assert_eq!(pool.len(), 16, "pool must never exceed max_particles cap");

        // Stepping expires all particles eventually.
        let mut steps = 0;
        while pool.step(0.04, false) && steps < 100 {
            steps += 1;
        }
        assert!(pool.is_empty());

        // Reduced motion blocks spawning and clears active particles immediately.
        pool.emit_crumb_burst(50.0, 50.0, Color::WHITE, 8, true);
        assert!(pool.is_empty());
        pool.emit_ring_pop(50.0, 50.0, Color::WHITE, 28.0, false);
        assert_eq!(pool.len(), 1);
        assert!(pool.step(0.016, true));
        assert!(pool.is_empty());
        assert!(!pool.step(0.016, true));
    }

    #[test]
    fn animated_presence_enters_and_exits_smoothly_and_settles() {
        let mut p = AnimatedPresence::popover(false);
        assert_eq!(p.phase, PresencePhase::Hidden);
        assert!(!p.should_render());

        p.set_open(true);
        assert_eq!(p.phase, PresencePhase::Entering);
        assert!(p.should_render() && p.is_interactive());

        let mut active = true;
        let mut saw_overshoot = false;
        for _ in 0..180 {
            active = p.step(1.0 / 60.0, false);
            if p.value() > 1.005 {
                saw_overshoot = true;
            }
            if !active {
                break;
            }
        }
        assert!(saw_overshoot, "elastic popover enter should briefly overshoot 1.0");
        assert!(!active && p.phase == PresencePhase::Visible && p.is_settled());

        // Closing animates smoothly instead of vanishing instantaneously.
        p.set_open(false);
        assert_eq!(p.phase, PresencePhase::Exiting);
        assert!(!p.is_interactive());
        assert!(p.step(1.0 / 60.0, false));
        assert!(p.should_render() && p.alpha() > 0.0 && p.alpha() < 1.0);

        for _ in 0..120 {
            if !p.step(1.0 / 60.0, false) {
                break;
            }
        }
        assert_eq!(p.phase, PresencePhase::Hidden);
        assert!(!p.should_render());
        assert!(p.is_settled());

        // Reduced motion snaps instantaneously on open and close.
        p.set_open(true);
        p.step(0.016, true);
        assert_eq!(p.phase, PresencePhase::Visible);
        assert_eq!(p.alpha(), 1.0);
        p.set_open(false);
        p.step(0.016, true);
        assert_eq!(p.phase, PresencePhase::Hidden);
        assert!(!p.should_render());
    }

    #[test]
    fn anim_bank_hover_press_preset_and_telemetry() {
        let mut bank = AnimBank::new().with_preset(MotionPreset::CozyChaos);
        let (h0, p0) = bank.animate_hover_press("btn", "save", false, false);
        assert_eq!((h0, p0), (0.0, 0.0));
        assert_eq!(bank.len(), 0, "untouched resting buttons should not allocate springs");
        let _ = bank.animate_hover_press("btn", "save", true, false);
        assert!(bank.step_all(1.0 / 60.0, false));
        assert_eq!(bank.motion_state(), SpringMotionState::Animating);
        let telem = bank.telemetry(3);
        assert_eq!(telem.active_springs, 1);
        assert_eq!(telem.active_particles, 3);
        assert!(telem.peak_springs >= 1);

        // Press then release fires a single recoil pop and settles cleanly.
        let _ = bank.animate_hover_press_squash("btn", "save", true, true);
        bank.step_all(1.0 / 60.0, false);
        let _ = bank.animate_hover_press_squash("btn", "save", true, false);
        bank.step_all(1.0 / 60.0, false);
        let (_, _, rec) = bank.animate_hover_press_squash("btn", "save", true, false);
        assert!(rec > 0.01, "expected release recoil impulse, got {rec}");

        // Settle cleanly to Idle (0 active springs).
        for _ in 0..180 {
            if !bank.step_all(1.0 / 60.0, false) {
                break;
            }
        }
        assert_eq!(bank.active_count(), 0);
        assert_eq!(bank.motion_state(), SpringMotionState::Idle);

        // Reduced preset snaps immediately with zero active springs.
        bank.set_preset(MotionPreset::Reduced);
        let (hr, pr) = bank.animate_hover_press("btn", "save", false, true);
        assert_eq!((hr, pr), (0.0, 1.0));
        assert!(!bank.step_all(1.0 / 60.0, false));
        assert_eq!(bank.active_count(), 0);
    }
}
