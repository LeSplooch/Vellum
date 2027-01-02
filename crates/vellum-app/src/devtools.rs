#![forbid(unsafe_code)]
//! Live & headless Vellum DevTools host: executes authenticated bridge commands against
//! any [`VellumApp`], renders AI highlight brackets and the interactive `F12` human-to-AI
//! inspection & pinning HUD overlay using `&Theme` tokens, and records live repro sessions.

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

use vellum_anim::AnimBank;
use vellum_core::{
    A11yNode, A11yTree, Color, ColorScheme, CursorKind, Edges, FocusId, FocusManager, InputState,
    Key, Modifiers, MouseButton, NamedKey, Point, Rect, Size, UiEvent, ViewportClass,
};
use vellum_devtools::{
    ActionDiff, ActionStep, AnnotationMark, AnnotationTarget, AtlasSummary, AuditInput,
    AuditOptions, BatchSummary, DevCommand, DevError, DevEvent, DevResult, DevtoolsBridge,
    DevtoolsConfig, DrawOpSummary, DrawSummary, FocusSummary, FrameInspection, HighlightOverlay,
    HumanPinEvent, PendingDevRequest, PickResult, RecordAction, RecordResult, RecordedEvent,
    ScreenshotResult, TelemetryReport, TextCacheSummary, ThemePatchResult, ThemeSummary,
    ViewportMatrixEntry, ViewportMatrixResult, ViewportSpec, WireResponse,
    annotate_rgba_with_marks, apply_theme_patch, apply_theme_preset, crop_rgba, encode_png_base64,
    generate_rust_repro_test, run_audit, sample_pixel_rgba,
};
use vellum_render::{DrawList, DrawOpKind, IconRegistry, Renderer, TextureAtlas};
use vellum_text::{CapturedTextSpan, TextEngine, TextStyle};
use vellum_theme::Theme;

use crate::app_trait::VellumApp;
use crate::backend::{GpuErrorEvent, GpuInitInfo};
use crate::config::{WakeProxy, WindowId};
use crate::frame_ctx::{EventCtx, FrameCtx, WindowActionQueue};
use crate::telemetry::FrameTelemetrySnapshot;

const MAX_INBOX_EVENTS: usize = 512;
const MAX_RECORDED_EVENTS: usize = 4096;

/// Mutable view into either a live `Runner<A>` or a `HeadlessRunner<A>`, allowing one unified
/// DevTools command executor to drive both live windows and offscreen sandboxes identically.
pub struct DevtoolsRuntimeView<'a, A: VellumApp> {
    pub app: &'a mut A,
    pub renderer: &'a mut Renderer,
    pub atlas: &'a mut TextureAtlas,
    pub text: &'a mut TextEngine,
    pub icons: &'a mut IconRegistry,
    pub theme: &'a mut Theme,
    pub draw_list: &'a mut DrawList,
    pub input: &'a mut InputState,
    pub focus: &'a mut FocusManager,
    pub a11y: &'a mut A11yTree,
    pub anim: &'a mut AnimBank,
    pub wake_proxy: &'a WakeProxy,
    pub actions: &'a mut WindowActionQueue,
    pub viewport: &'a mut Size,
    pub scale_factor: &'a mut f32,
    pub insets: &'a mut Edges,
    pub focused: bool,
    pub system_color_scheme: ColorScheme,
    pub reduced_motion: bool,
    pub time_s: &'a mut f64,
    pub dt: f32,
    pub monitor_size: Option<Size>,
    pub last_cursor: &'a mut CursorKind,
}

#[derive(Debug, Clone)]
struct ActiveHighlight {
    overlay: HighlightOverlay,
    expires_at: Option<Instant>,
}

#[derive(Debug, Clone)]
struct PinDraft {
    x: f32,
    y: f32,
    rect: Rect,
    a11y_node: Option<A11yNode>,
    text_span: Option<CapturedTextSpan>,
    note: String,
}

/// Outcome returned when [`DevtoolsHost::intercept_event`] processes an incoming live [`UiEvent`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InterceptOutcome {
    /// When `true`, the DevTools HUD consumed the event and it must NOT reach `VellumApp::on_event`.
    pub consumed: bool,
    /// When `true`, the runner should schedule a redraw immediately.
    pub request_redraw: bool,
}

/// Per-runner DevTools state, authenticated TCP bridge, bidirectional event inbox,
/// AI highlight overlays, `F12` human inspection HUD, and repro recorder.
pub struct DevtoolsHost {
    config: DevtoolsConfig,
    app_title: String,
    bridge: Option<DevtoolsBridge>,
    started_at: Instant,
    frame_number: u64,
    overlay_visible: bool,
    inspect_mode: bool,
    pin_draft: Option<PinDraft>,
    highlights: Vec<ActiveHighlight>,
    recording: bool,
    record_started_at: Option<Instant>,
    recorded_events: Vec<RecordedEvent>,
    inbox: VecDeque<DevEvent>,
    next_event_seq: u64,
    last_annotations: Vec<AnnotationMark>,
    last_captured_text: Vec<CapturedTextSpan>,
    last_a11y_nodes: Vec<A11yNode>,
    last_a11y_roots: Vec<FocusId>,
    last_clear_color: Color,
    last_gpu_info: Option<GpuInitInfo>,
    last_perf_snapshot: Option<FrameTelemetrySnapshot>,
    pill_pick_rect: Rect,
    pill_rec_rect: Rect,
    pill_close_rect: Rect,
}

impl DevtoolsHost {
    /// Creates a new [`DevtoolsHost`]. Starts the authenticated loopback bridge only when
    /// `config.should_start()` is `true` (zero overhead when disabled).
    pub fn new(config: DevtoolsConfig, app_title: impl Into<String>, wake: WakeProxy) -> Self {
        let app_title = app_title.into();
        let bridge = if config.should_start() {
            let wake_cb = Arc::new(move || wake.wake());
            match DevtoolsBridge::start(
                app_title.clone(),
                config.effective_session_name(),
                wake_cb,
            ) {
                Ok(b) => {
                    eprintln!(
                        "[vellum-devtools] listening on {} (session: {})",
                        b.addr(),
                        b.summary().session_id
                    );
                    Some(b)
                }
                Err(err) => {
                    eprintln!("[vellum-devtools] failed starting bridge: {err}");
                    None
                }
            }
        } else {
            None
        };

        Self {
            config,
            app_title,
            bridge,
            started_at: Instant::now(),
            frame_number: 0,
            overlay_visible: false,
            inspect_mode: false,
            pin_draft: None,
            highlights: Vec::new(),
            recording: false,
            record_started_at: None,
            recorded_events: Vec::new(),
            inbox: VecDeque::new(),
            next_event_seq: 1,
            last_annotations: Vec::new(),
            last_captured_text: Vec::new(),
            last_a11y_nodes: Vec::new(),
            last_a11y_roots: Vec::new(),
            last_clear_color: Theme::default().palette.canvas,
            last_gpu_info: None,
            last_perf_snapshot: None,
            pill_pick_rect: Rect::ZERO,
            pill_rec_rect: Rect::ZERO,
            pill_close_rect: Rect::ZERO,
        }
    }

    /// Creates a headless in-process [`DevtoolsHost`] without binding a TCP listener
    /// (used by [`crate::HeadlessRunner`] and `vellum-mcp` showcase sandboxes).
    pub fn headless(app_title: impl Into<String>) -> Self {
        Self {
            config: DevtoolsConfig::disabled(),
            app_title: app_title.into(),
            bridge: None,
            started_at: Instant::now(),
            frame_number: 0,
            overlay_visible: false,
            inspect_mode: false,
            pin_draft: None,
            highlights: Vec::new(),
            recording: false,
            record_started_at: None,
            recorded_events: Vec::new(),
            inbox: VecDeque::new(),
            next_event_seq: 1,
            last_annotations: Vec::new(),
            last_captured_text: Vec::new(),
            last_a11y_nodes: Vec::new(),
            last_a11y_roots: Vec::new(),
            last_clear_color: Theme::default().palette.canvas,
            last_gpu_info: None,
            last_perf_snapshot: None,
            pill_pick_rect: Rect::ZERO,
            pill_rec_rect: Rect::ZERO,
            pill_close_rect: Rect::ZERO,
        }
    }

    /// Returns `true` when the live TCP bridge is running.
    #[inline]
    pub fn is_bridge_active(&self) -> bool {
        self.bridge.is_some()
    }

    /// Borrows the live [`DevtoolsBridge`] when active.
    #[inline]
    pub fn bridge(&self) -> Option<&DevtoolsBridge> {
        self.bridge.as_ref()
    }

    /// Returns `true` when at least one authenticated DevTools request is queued.
    #[inline]
    pub fn has_pending_requests(&self) -> bool {
        self.bridge.as_ref().is_some_and(DevtoolsBridge::has_pending)
    }

    /// Drains all pending requests from the live TCP bridge.
    #[inline]
    pub fn drain_pending_requests(&self) -> Vec<PendingDevRequest> {
        self.bridge
            .as_ref()
            .map(DevtoolsBridge::drain_pending)
            .unwrap_or_default()
    }

    /// Returns `true` when the live frame should enable per-frame `TextEngine` capture
    /// (true ONLY when the human opened `F12` Inspect Mode, keeping steady-state overhead zero).
    #[inline]
    pub fn needs_live_text_capture(&self) -> bool {
        self.inspect_mode || self.pin_draft.is_some()
    }

    /// Returns `true` when any AI highlights or the in-app DevTools HUD should be drawn.
    #[inline]
    pub fn has_visual_overlay(&self) -> bool {
        self.overlay_visible || self.inspect_mode || self.pin_draft.is_some() || !self.highlights.is_empty()
    }

    /// Records frame completion metadata from a normal live render pass.
    pub fn note_frame_rendered(
        &mut self,
        a11y: &A11yTree,
        captured_text: Option<Vec<CapturedTextSpan>>,
        clear_color: Color,
    ) {
        self.frame_number = self.frame_number.saturating_add(1);
        self.last_clear_color = clear_color;
        self.last_a11y_nodes = a11y.nodes().to_vec();
        self.last_a11y_roots = a11y.roots().to_vec();
        if let Some(spans) = captured_text {
            self.last_captured_text = spans;
        }
        self.prune_expired_highlights();
    }

    /// Records GPU adapter metadata reported during initialization.
    pub fn note_gpu_init(&mut self, info: &GpuInitInfo) {
        self.last_gpu_info = Some(info.clone());
    }

    /// Pushes a GPU/surface recovery error into the bidirectional inbox.
    pub fn note_gpu_error(&mut self, err: &GpuErrorEvent) {
        self.push_event(|seq, ts| DevEvent::GpuError {
            seq,
            timestamp_ms: ts,
            error_class: err.error_class.to_string(),
            detail: err.detail.clone(),
            action: err.action.to_string(),
        });
    }

    /// Records a flushed 15s [`FrameTelemetrySnapshot`] and emits an inbox alert if double-frame
    /// jank (`> 33.3ms`) occurred.
    pub fn note_telemetry_flush(&mut self, snap: &FrameTelemetrySnapshot) {
        self.last_perf_snapshot = Some(*snap);
        if snap.jank_33ms > 0 {
            self.push_event(|seq, ts| DevEvent::TelemetryAlert {
                seq,
                timestamp_ms: ts,
                alert: "jank_33ms".into(),
                detail: format!(
                    "{} frame(s) exceeded 33.3ms (cpu p95={:.1}ms, gpu p95={:.1}ms)",
                    snap.jank_33ms, snap.cpu_p95_ms, snap.gpu_p95_ms
                ),
            });
        }
    }

    /// Appends app-emitted logs drained from [`FrameCtx::devtools_log`].
    pub fn push_console_logs(&mut self, logs: Vec<(String, String)>) {
        for (level, message) in logs {
            self.push_event(|seq, ts| DevEvent::ConsoleLog {
                seq,
                timestamp_ms: ts,
                level,
                message,
            });
        }
    }

    fn push_event(&mut self, build: impl FnOnce(u64, u64) -> DevEvent) {
        let seq = self.next_event_seq;
        self.next_event_seq = self.next_event_seq.saturating_add(1);
        let ts = vellum_devtools::session::now_unix_ms();
        self.inbox.push_back(build(seq, ts));
        while self.inbox.len() > MAX_INBOX_EVENTS {
            self.inbox.pop_front();
        }
    }

    fn prune_expired_highlights(&mut self) {
        let now = Instant::now();
        self.highlights
            .retain(|h| h.expires_at.is_none_or(|exp| exp > now));
    }

    // -----------------------------------------------------------------------
    // Human-in-App Interactive F12 / Ctrl+Shift+I DevTools HUD & Event Interception
    // -----------------------------------------------------------------------

    /// Intercepts DevTools hotkeys (`F12`, `Ctrl+Shift+I`), interactive Pick/Pin clicks,
    /// inline note entry, and repro-session recording before events reach `VellumApp::on_event`.
    pub fn intercept_event(&mut self, ev: &UiEvent) -> InterceptOutcome {
        let active_hotkey = self.config.hotkey_enabled && (self.is_bridge_active() || self.overlay_visible);

        // 1. Toggle DevTools HUD via F12 or Ctrl+Shift+I.
        if active_hotkey
            && let UiEvent::KeyDown { key, mods } = ev
        {
            let is_f12 = *key == Key::Named(NamedKey::F12) && mods.none();
            let is_csi = (mods.ctrl || mods.logo)
                && mods.shift
                && matches!(key, Key::Character(c) if c.eq_ignore_ascii_case("i"));
            if is_f12 || is_csi {
                self.overlay_visible = !self.overlay_visible;
                if !self.overlay_visible {
                    self.inspect_mode = false;
                    self.pin_draft = None;
                }
                return InterceptOutcome {
                    consumed: true,
                    request_redraw: true,
                };
            }
        }

        // 2. If user is currently typing a feedback note for a pinned element, capture keyboard.
        if self.pin_draft.is_some() {
            match ev {
                UiEvent::KeyDown { key, .. } => {
                    if *key == Key::Named(NamedKey::Escape) {
                        self.pin_draft = None;
                        return InterceptOutcome {
                            consumed: true,
                            request_redraw: true,
                        };
                    }
                    if *key == Key::Named(NamedKey::Enter) {
                        self.commit_pin_draft();
                        return InterceptOutcome {
                            consumed: true,
                            request_redraw: true,
                        };
                    }
                    if *key == Key::Named(NamedKey::Backspace) {
                        if let Some(ref mut draft) = self.pin_draft {
                            draft.note.pop();
                        }
                        return InterceptOutcome {
                            consumed: true,
                            request_redraw: true,
                        };
                    }
                    return InterceptOutcome {
                        consumed: true,
                        request_redraw: false,
                    };
                }
                UiEvent::TextInput { text } => {
                    if let Some(ref mut draft) = self.pin_draft {
                        for ch in text.chars() {
                            if !ch.is_control() && draft.note.len() < 240 {
                                draft.note.push(ch);
                            }
                        }
                    }
                    return InterceptOutcome {
                        consumed: true,
                        request_redraw: true,
                    };
                }
                UiEvent::PointerDown { .. } | UiEvent::PointerUp { .. } => {
                    return InterceptOutcome {
                        consumed: true,
                        request_redraw: false,
                    };
                }
                _ => {}
            }
        }

        // 3. Floating HUD pill clicks (PICK / REC / CLOSE) and Esc while inspect_mode active.
        if self.overlay_visible {
            if let UiEvent::KeyDown { key, mods } = ev
                && mods.none()
            {
                if *key == Key::Named(NamedKey::Escape) && self.inspect_mode {
                    self.inspect_mode = false;
                    return InterceptOutcome {
                        consumed: true,
                        request_redraw: true,
                    };
                }
                if self.inspect_mode && matches!(key, Key::Character(c) if c.eq_ignore_ascii_case("p")) {
                    self.inspect_mode = false;
                    return InterceptOutcome {
                        consumed: true,
                        request_redraw: true,
                    };
                }
            }

            if let UiEvent::PointerDown {
                x,
                y,
                button: MouseButton::Left,
            } = *ev
            {
                if self.pill_pick_rect.contains(x, y) {
                    self.inspect_mode = !self.inspect_mode;
                    return InterceptOutcome {
                        consumed: true,
                        request_redraw: true,
                    };
                }
                if self.pill_rec_rect.contains(x, y) {
                    if self.recording {
                        self.recording = false;
                    } else {
                        self.recording = true;
                        self.record_started_at = Some(Instant::now());
                        self.recorded_events.clear();
                    }
                    return InterceptOutcome {
                        consumed: true,
                        request_redraw: true,
                    };
                }
                if self.pill_close_rect.contains(x, y) {
                    self.overlay_visible = false;
                    self.inspect_mode = false;
                    self.pin_draft = None;
                    return InterceptOutcome {
                        consumed: true,
                        request_redraw: true,
                    };
                }
                if self.inspect_mode {
                    let a11y_hit = self.hit_a11y(x, y).cloned();
                    let text_hit = self.hit_text(x, y).cloned();
                    let rect = a11y_hit
                        .as_ref()
                        .map(|n| n.bounds)
                        .or_else(|| text_hit.as_ref().map(|t| t.bounds))
                        .unwrap_or_else(|| Rect::new((x - 16.0).max(0.0), (y - 16.0).max(0.0), 32.0, 32.0));
                    self.pin_draft = Some(PinDraft {
                        x,
                        y,
                        rect,
                        a11y_node: a11y_hit,
                        text_span: text_hit,
                        note: String::new(),
                    });
                    self.inspect_mode = false;
                    return InterceptOutcome {
                        consumed: true,
                        request_redraw: true,
                    };
                }
            }
            if self.inspect_mode
                && matches!(ev, UiEvent::PointerUp { .. } | UiEvent::PointerMove { .. })
            {
                return InterceptOutcome {
                    consumed: matches!(ev, UiEvent::PointerUp { .. }),
                    request_redraw: true,
                };
            }
        }

        // 4. Repro session recording for non-overlay real user events.
        if self.recording && self.recorded_events.len() < MAX_RECORDED_EVENTS {
            let offset_ms = self
                .record_started_at
                .map(|t| t.elapsed().as_millis() as u64)
                .unwrap_or(0);
            let target_hint = match *ev {
                UiEvent::PointerDown { x, y, .. } => self
                    .hit_a11y(x, y)
                    .map(|n| format!("{:?}:{}", n.role, n.label))
                    .or_else(|| self.hit_text(x, y).map(|t| format!("text:{}", t.text))),
                _ => None,
            };
            self.recorded_events.push(RecordedEvent {
                offset_ms,
                event: ev.clone(),
                target_hint,
            });
        }

        InterceptOutcome {
            consumed: false,
            request_redraw: false,
        }
    }

    fn commit_pin_draft(&mut self) {
        let Some(draft) = self.pin_draft.take() else {
            return;
        };
        let note = if draft.note.trim().is_empty() {
            "Pinned from Vellum DevTools HUD".to_string()
        } else {
            draft.note.trim().to_string()
        };
        let pin = HumanPinEvent {
            x: draft.x,
            y: draft.y,
            note: note.clone(),
            rect: draft.rect,
            a11y_node: draft.a11y_node,
            text_span: draft.text_span,
            pixel_hex: self.last_clear_color.to_hex_rgb(),
        };
        // Keep a brief confirmation highlight on the pinned rect so the user sees it landed!
        self.highlights.push(ActiveHighlight {
            overlay: HighlightOverlay {
                rect: draft.rect,
                label: format!("PINNED FOR AI: {note}"),
                tone: Some("success".into()),
            },
            expires_at: Some(Instant::now() + Duration::from_secs(4)),
        });
        self.push_event(|seq, ts| DevEvent::HumanPin {
            seq,
            timestamp_ms: ts,
            pin: Box::new(pin),
        });
    }

    fn hit_a11y(&self, x: f32, y: f32) -> Option<&A11yNode> {
        self.last_a11y_nodes
            .iter()
            .rev()
            .find(|n| n.bounds.contains(x, y))
    }

    fn hit_text(&self, x: f32, y: f32) -> Option<&CapturedTextSpan> {
        self.last_captured_text
            .iter()
            .rev()
            .find(|t| t.bounds.contains(x, y))
    }

    /// Renders AI highlight overlays, hover X-ray reticle, inline pin-note composer, and the
    /// compact floating DevTools HUD pill onto `draw` using 100% `&Theme` tokens.
    pub fn draw_overlay(
        &mut self,
        draw: &mut DrawList,
        text: &mut TextEngine,
        atlas: &mut TextureAtlas,
        theme: &Theme,
        viewport: Size,
        pointer: Point,
    ) {
        self.prune_expired_highlights();
        if !self.has_visual_overlay() {
            return;
        }
        // Temporarily disable text capture while drawing DevTools chrome itself!
        let prev_cap = text.is_capture_enabled();
        text.set_capture_enabled(false);

        // 1. AI-driven highlight overlays.
        for active in &self.highlights {
            let accent = match active.overlay.tone.as_deref() {
                Some("danger" | "error") => theme.palette.danger,
                Some("warning" | "amber") => theme.palette.warning,
                Some("success" | "ok") => theme.palette.success,
                Some("info" | "cyan") => theme.palette.info,
                _ => theme.palette.primary,
            };
            draw_hud_callout_box(draw, text, atlas, theme, active.overlay.rect, &active.overlay.label, accent, viewport);
        }

        // 2. Live Inspect/Pick Mode hover X-ray box.
        if self.inspect_mode && viewport.width > 10.0 && viewport.height > 10.0 {
            let hovered_a11y = self.hit_a11y(pointer.x, pointer.y).cloned();
            let hovered_text = self.hit_text(pointer.x, pointer.y).cloned();
            if let Some(node) = hovered_a11y {
                let label = format!(
                    "{:?} {:?} ({:.0}×{:.0} @ {:.0},{:.0}) — click to pin",
                    node.role, node.label, node.bounds.w, node.bounds.h, node.bounds.x, node.bounds.y
                );
                draw_hud_callout_box(draw, text, atlas, theme, node.bounds, &label, theme.palette.info, viewport);
            } else if let Some(span) = hovered_text {
                let label = format!(
                    "Text {:?} ({:.0}dp {} @ {:.0},{:.0}) — click to pin",
                    span.text, span.font_size, span.family, span.bounds.x, span.bounds.y
                );
                draw_hud_callout_box(draw, text, atlas, theme, span.bounds, &label, theme.palette.warning, viewport);
            }
        }

        // 3. Inline Pin-Note composer card when user clicked an element in Pick mode.
        if let Some(ref draft) = self.pin_draft {
            draw_hud_callout_box(draw, text, atlas, theme, draft.rect, "PINNING TARGET", theme.palette.primary, viewport);
            let card_w = 340.0f32.min((viewport.width - 24.0).max(160.0));
            let card_h = 84.0f32;
            let cx = draft.rect.x.clamp(12.0, (viewport.width - card_w - 12.0).max(12.0));
            let cy = if draft.rect.bottom() + card_h + 12.0 <= viewport.height {
                draft.rect.bottom() + 8.0
            } else {
                (draft.rect.y - card_h - 8.0).max(12.0)
            };
            let card = Rect::new(cx, cy, card_w, card_h);
            draw.rect_bordered(
                card,
                8.0,
                theme.palette.elevated.with_alpha(0.96),
                1.5,
                theme.palette.primary,
            );
            let hdr = TextStyle::mono(11.0, theme.palette.primary);
            text.draw(draw, atlas, "PIN FOR AI — type note + Enter (Esc cancels)", cx + 10.0, cy + 8.0, Some(card_w - 20.0), hdr);
            let box_r = Rect::new(cx + 10.0, cy + 30.0, card_w - 20.0, 32.0);
            draw.rect_bordered(box_r, 5.0, theme.palette.well, 1.0, theme.palette.focus_ring);
            let shown = if draft.note.is_empty() {
                "Add note or press Enter to pin..."
            } else {
                draft.note.as_str()
            };
            let input_col = if draft.note.is_empty() {
                theme.palette.ink_muted
            } else {
                theme.palette.ink
            };
            text.draw_truncated(
                draw,
                atlas,
                shown,
                box_r.x + 8.0,
                box_r.y + 8.0,
                (box_r.w - 16.0).max(20.0),
                "…",
                TextStyle::sans(12.0, input_col),
            );
        }

        // 4. Compact floating bottom-right DevTools HUD bar (when toggled via F12 / AI).
        if self.overlay_visible {
            let bar_w = 296.0f32.min((viewport.width - 16.0).max(180.0));
            let bar_h = 34.0f32;
            let bx = (viewport.width - bar_w - 12.0).max(8.0);
            let by = (viewport.height - bar_h - 12.0).max(8.0);
            let bar = Rect::new(bx, by, bar_w, bar_h);
            draw.rect_bordered(
                bar,
                8.0,
                theme.palette.elevated.with_alpha(0.94),
                1.25,
                theme.palette.primary.with_alpha(0.85),
            );
            let title_style = TextStyle::mono(10.5, theme.palette.primary);
            text.draw(draw, atlas, "VELLUM DEV", bx + 10.0, by + 10.0, None, title_style);

            let pick_r = Rect::new(bx + 92.0, by + 5.0, 62.0, 24.0);
            let rec_r = Rect::new(bx + 160.0, by + 5.0, 72.0, 24.0);
            let close_r = Rect::new(bx + 238.0, by + 5.0, 48.0, 24.0);
            self.pill_pick_rect = pick_r;
            self.pill_rec_rect = rec_r;
            self.pill_close_rect = close_r;

            let pick_bg = if self.inspect_mode {
                theme.palette.info
            } else {
                theme.palette.card
            };
            let pick_fg = if self.inspect_mode {
                theme.palette.ink_on_primary
            } else {
                theme.palette.ink
            };
            draw.rect_bordered(pick_r, 5.0, pick_bg, 1.0, theme.palette.info.with_alpha(0.7));
            text.draw(draw, atlas, "PICK", pick_r.x + 15.0, pick_r.y + 5.0, None, TextStyle::mono(10.5, pick_fg));

            let rec_bg = if self.recording {
                theme.palette.danger
            } else {
                theme.palette.card
            };
            let rec_fg = if self.recording {
                theme.palette.ink_on_primary
            } else {
                theme.palette.ink
            };
            let rec_label = if self.recording {
                format!("REC {}", self.recorded_events.len())
            } else {
                String::from("REC")
            };
            draw.rect_bordered(rec_r, 5.0, rec_bg, 1.0, theme.palette.danger.with_alpha(0.7));
            text.draw(draw, atlas, &rec_label, rec_r.x + 10.0, rec_r.y + 5.0, None, TextStyle::mono(10.5, rec_fg));

            draw.rect_bordered(close_r, 5.0, theme.palette.card, 1.0, theme.palette.ink_muted.with_alpha(0.4));
            text.draw(draw, atlas, "F12", close_r.x + 12.0, close_r.y + 5.0, None, TextStyle::mono(10.5, theme.palette.ink_muted));
        }

        text.set_capture_enabled(prev_cap);
    }

    // -----------------------------------------------------------------------
    // Unified Command Execution (Live Runner + HeadlessRunner)
    // -----------------------------------------------------------------------

    /// Processes all queued requests from the live TCP bridge against `rt`.
    /// Returns `true` if any command mutated app/theme/highlight state and needs a live repaint.
    pub fn process_pending<A: VellumApp>(&mut self, rt: &mut DevtoolsRuntimeView<'_, A>) -> bool {
        let requests = self.drain_pending_requests();
        if requests.is_empty() {
            return false;
        }
        let mut mutated = false;
        for req in requests {
            let (req_id, command, responder) = req.into_parts();
            let needs_repaint = matches!(
                command,
                DevCommand::Act { .. }
                    | DevCommand::SetThemePreset { .. }
                    | DevCommand::PatchTheme { .. }
                    | DevCommand::SetHighlights { .. }
                    | DevCommand::ClearHighlights
                    | DevCommand::ToggleOverlay { .. }
                    | DevCommand::AppCommand { .. }
            );
            let resp = match self.execute_command(command, rt) {
                Ok(result) => WireResponse::ok(req_id, result),
                Err(error) => WireResponse::err(req_id, error),
            };
            if needs_repaint {
                mutated = true;
            }
            responder.respond(resp);
        }
        mutated
    }

    /// Executes a single [`DevCommand`] directly against `rt` (usable from both live TCP bridge
    /// and headless `HeadlessRunner` / `vellum-mcp` sandboxes).
    pub fn execute_command<A: VellumApp>(
        &mut self,
        cmd: DevCommand,
        rt: &mut DevtoolsRuntimeView<'_, A>,
    ) -> Result<DevResult, DevError> {
        match cmd {
            DevCommand::Ping => {
                let summary = self
                    .bridge
                    .as_ref()
                    .map(DevtoolsBridge::summary)
                    .unwrap_or_else(|| vellum_devtools::SessionSummary {
                        session_id: format!("headless-{}", std::process::id()),
                        pid: std::process::id(),
                        app_title: self.app_title.clone(),
                        addr: "in-process".into(),
                        protocol_version: vellum_devtools::PROTOCOL_VERSION,
                        started_at_unix_ms: vellum_devtools::session::now_unix_ms(),
                        workspace_hint: std::env::current_dir()
                            .ok()
                            .map(|p| p.display().to_string()),
                        capabilities: vec![
                            "inspect".into(),
                            "screenshot".into(),
                            "annotate_som".into(),
                            "pick_xray".into(),
                            "act_diff".into(),
                            "audit".into(),
                            "theme_live".into(),
                            "viewport_matrix".into(),
                            "record_test".into(),
                            "telemetry".into(),
                            "app_commands".into(),
                        ],
                        kind: vellum_devtools::protocol::SessionKind::HeadlessSandbox,
                    });
                Ok(DevResult::Pong(summary))
            }

            DevCommand::Inspect {
                include_draw_ops,
                include_text,
                include_a11y,
                include_app_state,
                max_draw_ops,
            } => {
                let _ = self.render_captured_frame(rt, false)?;
                let inspection = self.build_inspection(
                    rt,
                    include_draw_ops,
                    include_text,
                    include_a11y,
                    include_app_state,
                    max_draw_ops.unwrap_or(200),
                );
                Ok(DevResult::Inspection(Box::new(inspection)))
            }

            DevCommand::Screenshot {
                annotate,
                region,
                max_dim,
            } => {
                let shot = self.capture_screenshot(rt, annotate, region, max_dim)?;
                Ok(DevResult::Screenshot(Box::new(shot)))
            }

            DevCommand::Pick { x, y } => {
                let (phys_w, phys_h, rgba) = self
                    .render_captured_frame(rt, true)?
                    .ok_or_else(|| DevError::internal("Offscreen pixel readback unavailable"))?;
                let s = (*rt.scale_factor).max(0.1);
                let px = (x * s).round().clamp(0.0, phys_w.saturating_sub(1) as f32) as u32;
                let py = (y * s).round().clamp(0.0, phys_h.saturating_sub(1) as f32) as u32;
                let pixel_rgba = sample_pixel_rgba(&rgba, phys_w, phys_h, px, py);
                let pixel_hex = format!(
                    "#{:02X}{:02X}{:02X}{:02X}",
                    pixel_rgba[0], pixel_rgba[1], pixel_rgba[2], pixel_rgba[3]
                );

                let a11y_hits: Vec<A11yNode> = self
                    .last_a11y_nodes
                    .iter()
                    .rev()
                    .filter(|n| n.bounds.contains(x, y))
                    .cloned()
                    .collect();
                let text_hits: Vec<CapturedTextSpan> = self
                    .last_captured_text
                    .iter()
                    .rev()
                    .filter(|t| t.bounds.contains(x, y))
                    .cloned()
                    .collect();
                let draw_hits = collect_draw_ops(rt.draw_list, Some((x, y)), 64);

                Ok(DevResult::Pick(Box::new(PickResult {
                    logical_x: x,
                    logical_y: y,
                    physical_x: px,
                    physical_y: py,
                    pixel_rgba,
                    pixel_hex,
                    a11y_hits,
                    text_hits,
                    draw_hits,
                })))
            }

            DevCommand::Act {
                steps,
                settle_frames,
                capture_diff,
            } => {
                let diff = self.execute_action_steps(rt, &steps, settle_frames, capture_diff)?;
                Ok(DevResult::Act(Box::new(diff)))
            }

            DevCommand::Audit {
                check_contrast,
                check_layout,
                check_tofu,
                check_touch_targets,
                check_a11y,
                check_perf,
            } => {
                let rgba_frame = self.render_captured_frame(rt, check_contrast)?;
                let report = self.run_frame_audit(
                    rt,
                    rgba_frame.as_ref().map(|(w, h, b)| (b.as_slice(), *w, *h)),
                    AuditOptions {
                        check_contrast,
                        check_layout,
                        check_tofu,
                        check_touch_targets,
                        check_a11y,
                        check_perf,
                    },
                );
                Ok(DevResult::Audit(Box::new(report)))
            }

            DevCommand::GetTheme => Ok(DevResult::Theme(Box::new(ThemePatchResult {
                summary: ThemeSummary::from_theme(rt.theme),
                theme: rt.theme.clone(),
                rust_snippet: vellum_devtools::protocol::theme_to_rust_snippet(rt.theme),
            }))),

            DevCommand::SetThemePreset { preset } => {
                let next = apply_theme_preset(&preset)
                    .map_err(|m| DevError::invalid_argument(m, None))?;
                let next_name = next.name.clone();
                *rt.theme = next;
                self.push_event(|seq, ts| DevEvent::ThemeChanged {
                    seq,
                    timestamp_ms: ts,
                    theme_name: next_name,
                });
                let _ = self.render_captured_frame(rt, false)?;
                Ok(DevResult::Theme(Box::new(ThemePatchResult {
                    summary: ThemeSummary::from_theme(rt.theme),
                    theme: rt.theme.clone(),
                    rust_snippet: vellum_devtools::protocol::theme_to_rust_snippet(rt.theme),
                })))
            }

            DevCommand::PatchTheme { patch } => {
                let patched = apply_theme_patch(rt.theme, &patch)
                    .map_err(|m| DevError::invalid_argument(m, None))?;
                *rt.theme = patched;
                let _ = self.render_captured_frame(rt, false)?;
                Ok(DevResult::Theme(Box::new(ThemePatchResult {
                    summary: ThemeSummary::from_theme(rt.theme),
                    theme: rt.theme.clone(),
                    rust_snippet: vellum_devtools::protocol::theme_to_rust_snippet(rt.theme),
                })))
            }

            DevCommand::SetHighlights {
                highlights,
                ttl_secs,
            } => {
                let expires_at = ttl_secs
                    .filter(|t| t.is_finite() && *t > 0.0)
                    .map(|t| Instant::now() + Duration::from_secs_f32(t.clamp(0.25, 300.0)));
                self.highlights = highlights
                    .into_iter()
                    .take(32)
                    .map(|overlay| ActiveHighlight {
                        overlay,
                        expires_at,
                    })
                    .collect();
                Ok(DevResult::HighlightsAck {
                    active_count: self.highlights.len(),
                })
            }

            DevCommand::ClearHighlights => {
                self.highlights.clear();
                Ok(DevResult::HighlightsAck { active_count: 0 })
            }

            DevCommand::ToggleOverlay {
                visible,
                inspect_mode,
            } => {
                if let Some(v) = visible {
                    self.overlay_visible = v;
                    if !v {
                        self.inspect_mode = false;
                        self.pin_draft = None;
                    }
                }
                if let Some(im) = inspect_mode {
                    self.inspect_mode = im;
                    if im {
                        self.overlay_visible = true;
                    }
                }
                Ok(DevResult::OverlayAck {
                    visible: self.overlay_visible,
                    inspect_mode: self.inspect_mode,
                })
            }

            DevCommand::ViewportMatrix {
                viewports,
                audit,
                capture_screenshots,
                annotate,
            } => {
                let specs = if viewports.is_empty() {
                    ViewportSpec::standard_responsive_set()
                } else {
                    viewports
                };
                let orig_vp = *rt.viewport;
                let orig_scale = *rt.scale_factor;
                let orig_insets = *rt.insets;
                let mut entries = Vec::with_capacity(specs.len());

                for spec in specs {
                    let w = spec.width.clamp(120.0, 4096.0);
                    let h = spec.height.clamp(120.0, 4096.0);
                    let sc = if spec.scale_factor.is_finite() && spec.scale_factor > 0.0 {
                        spec.scale_factor.clamp(0.5, 4.0)
                    } else {
                        1.0
                    };
                    *rt.viewport = Size::new(w, h);
                    *rt.scale_factor = sc;
                    if let Some(ins) = spec.insets {
                        *rt.insets = ins;
                    }
                    self.dispatch_single_event(
                        rt,
                        UiEvent::Resized {
                            width: w,
                            height: h,
                            scale_factor: sc,
                        },
                    );
                    let need_pixels = audit || capture_screenshots;
                    let rgba_frame = self.render_captured_frame(rt, need_pixels)?;
                    let audit_res = if audit {
                        Some(self.run_frame_audit(
                            rt,
                            rgba_frame.as_ref().map(|(pw, ph, b)| (b.as_slice(), *pw, *ph)),
                            AuditOptions::default(),
                        ))
                    } else {
                        None
                    };
                    let screenshot = if capture_screenshots {
                        if let Some((pw, ph, ref pixels)) = rgba_frame {
                            Some(self.encode_screenshot_from_rgba(
                                pixels,
                                pw,
                                ph,
                                *rt.viewport,
                                *rt.scale_factor,
                                annotate,
                                None,
                                Some(1280),
                            )?)
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    entries.push(ViewportMatrixEntry {
                        spec,
                        viewport_class: ViewportClass::from_width(w),
                        a11y_count: self.last_a11y_nodes.len(),
                        text_count: self.last_captured_text.len(),
                        draw_ops: rt.draw_list.len(),
                        audit: audit_res,
                        screenshot,
                    });
                }

                // Restore original viewport cleanly.
                *rt.viewport = orig_vp;
                *rt.scale_factor = orig_scale;
                *rt.insets = orig_insets;
                self.dispatch_single_event(
                    rt,
                    UiEvent::Resized {
                        width: orig_vp.width,
                        height: orig_vp.height,
                        scale_factor: orig_scale,
                    },
                );
                let _ = self.render_captured_frame(rt, false)?;

                Ok(DevResult::ViewportMatrix(Box::new(ViewportMatrixResult {
                    entries,
                    restored_viewport: orig_vp,
                    restored_scale_factor: orig_scale,
                })))
            }

            DevCommand::RecordControl { action, test_name } => match action {
                RecordAction::Start => {
                    self.recording = true;
                    self.record_started_at = Some(Instant::now());
                    self.recorded_events.clear();
                    Ok(DevResult::Record(Box::new(RecordResult {
                        recording: true,
                        event_count: 0,
                        viewport: *rt.viewport,
                        scale_factor: *rt.scale_factor,
                        events: Vec::new(),
                        generated_rust_test: None,
                    })))
                }
                RecordAction::Stop => {
                    self.recording = false;
                    let name = test_name.as_deref().unwrap_or("recorded_ui_flow");
                    let code = generate_rust_repro_test(
                        name,
                        "MyApp::new() /* replace with your VellumApp constructor */",
                        *rt.viewport,
                        *rt.scale_factor,
                        &self.recorded_events,
                    );
                    Ok(DevResult::Record(Box::new(RecordResult {
                        recording: false,
                        event_count: self.recorded_events.len(),
                        viewport: *rt.viewport,
                        scale_factor: *rt.scale_factor,
                        events: self.recorded_events.clone(),
                        generated_rust_test: Some(code),
                    })))
                }
                RecordAction::Status => Ok(DevResult::Record(Box::new(RecordResult {
                    recording: self.recording,
                    event_count: self.recorded_events.len(),
                    viewport: *rt.viewport,
                    scale_factor: *rt.scale_factor,
                    events: Vec::new(),
                    generated_rust_test: None,
                }))),
                RecordAction::Clear => {
                    self.recorded_events.clear();
                    Ok(DevResult::Record(Box::new(RecordResult {
                        recording: self.recording,
                        event_count: 0,
                        viewport: *rt.viewport,
                        scale_factor: *rt.scale_factor,
                        events: Vec::new(),
                        generated_rust_test: None,
                    })))
                }
            },

            DevCommand::DrainEvents { since_seq, limit } => {
                let cap = limit.unwrap_or(100).clamp(1, MAX_INBOX_EVENTS);
                let min_seq = since_seq.unwrap_or(0);
                let events: Vec<DevEvent> = self
                    .inbox
                    .iter()
                    .filter(|e| e.seq() > min_seq)
                    .take(cap)
                    .cloned()
                    .collect();
                let latest_seq = self
                    .inbox
                    .back()
                    .map(DevEvent::seq)
                    .unwrap_or_else(|| self.next_event_seq.saturating_sub(1));
                Ok(DevResult::Events { events, latest_seq })
            }

            DevCommand::Telemetry => {
                let _ = self.render_captured_frame(rt, false)?;
                let perf = self.last_perf_snapshot.unwrap_or_default();
                let report = TelemetryReport {
                    app_title: self.app_title.clone(),
                    frame_count: self.frame_number,
                    uptime_secs: self.started_at.elapsed().as_secs_f64(),
                    viewport: *rt.viewport,
                    scale_factor: *rt.scale_factor,
                    batch: build_batch_summary(rt.renderer),
                    draw: build_draw_summary(rt.draw_list),
                    atlas: build_atlas_summary(rt.atlas),
                    text_cache: build_text_cache_summary(rt.text),
                    gpu_adapter: self.last_gpu_info.as_ref().map(|g| g.adapter_name.clone()),
                    gpu_backend: self.last_gpu_info.as_ref().map(|g| g.backend.clone()),
                    present_mode: self.last_gpu_info.as_ref().map(|g| g.present_mode.clone()),
                    cpu_p50_ms: perf.cpu_p50_ms,
                    cpu_p95_ms: perf.cpu_p95_ms,
                    cpu_max_ms: perf.cpu_max_ms,
                    gpu_p50_ms: perf.gpu_p50_ms,
                    gpu_p95_ms: perf.gpu_p95_ms,
                    gpu_max_ms: perf.gpu_max_ms,
                    jank_16ms: perf.jank_16ms,
                    jank_33ms: perf.jank_33ms,
                };
                Ok(DevResult::Telemetry(Box::new(report)))
            }

            DevCommand::AppCommand { name, args } => {
                let val = rt
                    .app
                    .on_devtools_command(&name, args)
                    .map_err(|e| DevError::invalid_argument(e, None))?;
                let _ = self.render_captured_frame(rt, false)?;
                Ok(DevResult::AppCommandResult { value: val })
            }
        }
    }

    /// Captures a rendered RGBA8 frame with text-span capture enabled for this single pass.
    pub fn render_captured_frame<A: VellumApp>(
        &mut self,
        rt: &mut DevtoolsRuntimeView<'_, A>,
        readback_rgba: bool,
    ) -> Result<Option<(u32, u32, Vec<u8>)>, DevError> {
        let prev_cap = rt.text.is_capture_enabled();
        rt.text.set_capture_enabled(true);
        rt.text.clear_captured_spans();

        rt.a11y.clear();
        rt.focus.begin_frame();
        rt.draw_list
            .reset(rt.viewport.width, rt.viewport.height, *rt.scale_factor);
        rt.draw_list.set_time(*rt.time_s as f32);

        let output = {
            let mut ctx = FrameCtx::new(
                WindowId::PRIMARY,
                *rt.viewport,
                *rt.scale_factor,
                *rt.insets,
                *rt.time_s,
                rt.dt,
                rt.focused,
                rt.system_color_scheme,
                rt.reduced_motion,
                rt.draw_list,
                rt.atlas,
                rt.text,
                rt.icons,
                rt.theme,
                rt.input,
                rt.focus,
                rt.a11y,
                rt.anim,
                rt.wake_proxy,
                rt.actions,
            )
            .with_monitor_size(rt.monitor_size);
            rt.app.render(&mut ctx);
            if ctx.atlas.overflowed {
                ctx.atlas.clear();
                rt.app.on_atlas_reset(ctx.atlas);
                ctx.text.clear_captured_spans();
                ctx.a11y.clear();
                ctx.draw
                    .reset(rt.viewport.width, rt.viewport.height, *rt.scale_factor);
                ctx.draw.set_time(*rt.time_s as f32);
                rt.app.render(&mut ctx);
            }
            let logs = ctx.take_devtools_logs();
            self.push_console_logs(logs);
            ctx.output()
        };

        *rt.last_cursor = output.cursor;
        let spans = rt.text.take_captured_spans();
        rt.text.set_capture_enabled(prev_cap);
        self.note_frame_rendered(rt.a11y, Some(spans), output.clear_color);

        if !readback_rgba {
            return Ok(None);
        }

        let phys_w = (rt.viewport.width * *rt.scale_factor).round().max(1.0) as u32;
        let phys_h = (rt.viewport.height * *rt.scale_factor).round().max(1.0) as u32;
        let rgba = rt
            .renderer
            .render_headless_rgba(
                phys_w,
                phys_h,
                *rt.scale_factor,
                output.clear_color,
                rt.draw_list,
                rt.atlas,
                *rt.time_s as f32,
            )
            .map_err(DevError::internal)?;
        Ok(Some((phys_w, phys_h, rgba)))
    }

    fn capture_screenshot<A: VellumApp>(
        &mut self,
        rt: &mut DevtoolsRuntimeView<'_, A>,
        annotate: bool,
        region: Option<Rect>,
        max_dim: Option<u32>,
    ) -> Result<ScreenshotResult, DevError> {
        let (phys_w, phys_h, rgba) = self
            .render_captured_frame(rt, true)?
            .ok_or_else(|| DevError::internal("Screenshot readback returned empty frame"))?;
        self.encode_screenshot_from_rgba(
            &rgba,
            phys_w,
            phys_h,
            *rt.viewport,
            *rt.scale_factor,
            annotate,
            region,
            max_dim,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn encode_screenshot_from_rgba(
        &mut self,
        rgba: &[u8],
        phys_w: u32,
        phys_h: u32,
        logical_size: Size,
        scale_factor: f32,
        annotate: bool,
        region: Option<Rect>,
        max_dim: Option<u32>,
    ) -> Result<ScreenshotResult, DevError> {
        let (base_rgba, annotations) = if annotate {
            let targets =
                AnnotationTarget::collect(&self.last_a11y_nodes, &self.last_captured_text);
            let (annotated, marks) =
                annotate_rgba_with_marks(rgba, phys_w, phys_h, scale_factor, &targets);
            self.last_annotations = marks.clone();
            (annotated, marks)
        } else {
            (rgba.to_vec(), Vec::new())
        };

        let (cw, ch, cropped) = if let Some(reg) = region {
            crop_rgba(&base_rgba, phys_w, phys_h, reg, scale_factor)
                .map_err(|e| DevError::invalid_argument(e, None))?
        } else {
            (phys_w, phys_h, base_rgba)
        };

        let (fw, fh, final_rgba) =
            vellum_devtools::annotate::downscale_rgba_if_needed(&cropped, cw, ch, max_dim)
                .map_err(DevError::internal)?;
        let mean_rgb = vellum_devtools::annotate::mean_rgb(&final_rgba, fw, fh);
        let png_base64 = encode_png_base64(fw, fh, &final_rgba).map_err(DevError::internal)?;

        Ok(ScreenshotResult {
            width: fw,
            height: fh,
            logical_size,
            scale_factor,
            png_base64,
            mean_rgb,
            annotations,
        })
    }

    fn execute_action_steps<A: VellumApp>(
        &mut self,
        rt: &mut DevtoolsRuntimeView<'_, A>,
        steps: &[ActionStep],
        settle_frames: u32,
        capture_diff: bool,
    ) -> Result<ActionDiff, DevError> {
        // Ensure we have a fresh baseline frame before resolving semantic targets or diffing!
        let before_rgba = self.render_captured_frame(rt, capture_diff)?;
        let focus_before = rt.focus.focused();
        let before_texts: BTreeSet<String> = self
            .last_captured_text
            .iter()
            .map(|s| s.text.clone())
            .collect();
        let before_a11y_count = self.last_a11y_nodes.len();
        let before_a11y_map: HashMap<FocusId, (String, Option<String>, Option<bool>, bool)> = self
            .last_a11y_nodes
            .iter()
            .map(|n| (n.id, (n.label.clone(), n.value.clone(), n.checked, n.focused)))
            .collect();

        let mut resolved_targets = Vec::new();
        let mut app_command_results = Vec::new();
        let mut executed = 0usize;

        for step in steps {
            match step {
                ActionStep::Click { x, y } => {
                    self.dispatch_click(rt, *x, *y, MouseButton::Left);
                }
                ActionStep::ClickTarget { query } => {
                    let (cx, cy, desc) = self.resolve_target_point(query)?;
                    resolved_targets.push(desc);
                    self.dispatch_click(rt, cx, cy, MouseButton::Left);
                    // Re-render after semantic click so subsequent steps in the same macro see updated layout!
                    let _ = self.render_captured_frame(rt, false)?;
                }
                ActionStep::RightClick { x, y } => {
                    self.dispatch_click(rt, *x, *y, MouseButton::Right);
                }
                ActionStep::DoubleClick { x, y } => {
                    self.dispatch_click(rt, *x, *y, MouseButton::Left);
                    self.dispatch_click(rt, *x, *y, MouseButton::Left);
                }
                ActionStep::Hover { x, y } => {
                    self.dispatch_single_event(rt, UiEvent::PointerMove { x: *x, y: *y });
                }
                ActionStep::Drag {
                    from_x,
                    from_y,
                    to_x,
                    to_y,
                    steps: drag_steps,
                } => {
                    let n = (*drag_steps).clamp(1, 64);
                    self.dispatch_single_event(rt, UiEvent::PointerMove { x: *from_x, y: *from_y });
                    self.dispatch_single_event(
                        rt,
                        UiEvent::PointerDown {
                            x: *from_x,
                            y: *from_y,
                            button: MouseButton::Left,
                        },
                    );
                    for i in 1..=n {
                        let t = i as f32 / n as f32;
                        let px = from_x + (to_x - from_x) * t;
                        let py = from_y + (to_y - from_y) * t;
                        self.dispatch_single_event(rt, UiEvent::PointerMove { x: px, y: py });
                    }
                    self.dispatch_single_event(
                        rt,
                        UiEvent::PointerUp {
                            x: *to_x,
                            y: *to_y,
                            button: MouseButton::Left,
                        },
                    );
                }
                ActionStep::Scroll { x, y, dx, dy } => {
                    if let (Some(px), Some(py)) = (x, y) {
                        self.dispatch_single_event(rt, UiEvent::PointerMove { x: *px, y: *py });
                    }
                    self.dispatch_single_event(rt, UiEvent::Scroll { dx: *dx, dy: *dy });
                }
                ActionStep::TypeText { text } => {
                    if !text.is_empty() {
                        self.dispatch_single_event(
                            rt,
                            UiEvent::TextInput { text: text.clone() },
                        );
                    }
                }
                ActionStep::PressKey { key, mods } => {
                    let k = Key::from_name(key);
                    if mods.any() {
                        self.dispatch_single_event(rt, UiEvent::ModifiersChanged(*mods));
                    }
                    self.dispatch_single_event(
                        rt,
                        UiEvent::KeyDown {
                            key: k.clone(),
                            mods: *mods,
                        },
                    );
                    self.dispatch_single_event(rt, UiEvent::KeyUp { key: k, mods: *mods });
                    if mods.any() {
                        self.dispatch_single_event(rt, UiEvent::ModifiersChanged(Modifiers::NONE));
                    }
                }
                ActionStep::Focus { query } => {
                    let (id, desc) = self.resolve_focus_id(query)?;
                    resolved_targets.push(desc);
                    rt.focus.focus_keyboard(id);
                }
                ActionStep::Resize {
                    width,
                    height,
                    scale_factor,
                } => {
                    let w = width.clamp(120.0, 4096.0);
                    let h = height.clamp(120.0, 4096.0);
                    let sc = scale_factor
                        .filter(|s| s.is_finite() && *s > 0.0)
                        .unwrap_or(*rt.scale_factor)
                        .clamp(0.5, 4.0);
                    *rt.viewport = Size::new(w, h);
                    *rt.scale_factor = sc;
                    self.dispatch_single_event(
                        rt,
                        UiEvent::Resized {
                            width: w,
                            height: h,
                            scale_factor: sc,
                        },
                    );
                }
                ActionStep::SetInsets {
                    top,
                    right,
                    bottom,
                    left,
                } => {
                    *rt.insets = Edges::new(
                        top.max(0.0),
                        right.max(0.0),
                        bottom.max(0.0),
                        left.max(0.0),
                    );
                }
                ActionStep::WaitFrames { count } => {
                    for _ in 0..(*count).min(60) {
                        *rt.time_s += f64::from(rt.dt.max(1.0 / 60.0));
                        let _ = rt.anim.step_all(rt.dt.max(1.0 / 60.0), rt.reduced_motion);
                        let _ = self.render_captured_frame(rt, false)?;
                    }
                }
                ActionStep::AdvanceTime { dt_s } => {
                    let dt = if dt_s.is_finite() {
                        dt_s.clamp(0.0, 10.0)
                    } else {
                        0.0
                    };
                    *rt.time_s += f64::from(dt);
                    let _ = rt.anim.step_all(dt, rt.reduced_motion);
                }
                ActionStep::AppCommand { name, args } => {
                    let val = rt
                        .app
                        .on_devtools_command(name, args.clone())
                        .map_err(|e| DevError::invalid_argument(e, None))?;
                    app_command_results.push(val);
                }
            }
            executed += 1;
        }

        // Step settle frames so animations / layout react cleanly before diffing.
        let settle = settle_frames.clamp(1, 30);
        for _ in 0..settle.saturating_sub(1) {
            *rt.time_s += f64::from(rt.dt.max(1.0 / 60.0));
            let _ = rt.anim.step_all(rt.dt.max(1.0 / 60.0), rt.reduced_motion);
            let _ = self.render_captured_frame(rt, false)?;
        }
        let after_rgba = self.render_captured_frame(rt, capture_diff)?;

        let after_texts: BTreeSet<String> = self
            .last_captured_text
            .iter()
            .map(|s| s.text.clone())
            .collect();
        let added_text: Vec<String> = after_texts.difference(&before_texts).take(40).cloned().collect();
        let removed_text: Vec<String> = before_texts.difference(&after_texts).take(40).cloned().collect();

        let mut changed_a11y_labels = Vec::new();
        for node in &self.last_a11y_nodes {
            let cur = (
                node.label.clone(),
                node.value.clone(),
                node.checked,
                node.focused,
            );
            if before_a11y_map.get(&node.id) != Some(&cur) {
                changed_a11y_labels.push(format!("{:?}:{}", node.role, node.label));
            }
        }
        changed_a11y_labels.truncate(40);

        let pixel_changed_ratio = match (before_rgba, after_rgba) {
            (Some((bw, bh, b_px)), Some((aw, ah, a_px))) if bw == aw && bh == ah => {
                let total = (bw as usize).saturating_mul(bh as usize).max(1);
                let changed = b_px
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(a_px.as_chunks::<4>().0.iter())
                    .filter(|(a, b)| {
                        a[0].abs_diff(b[0]) > 2
                            || a[1].abs_diff(b[1]) > 2
                            || a[2].abs_diff(b[2]) > 2
                            || a[3].abs_diff(b[3]) > 2
                    })
                    .count();
                Some((changed as f64 / total as f64 * 10_000.0).round() / 10_000.0)
            }
            _ => None,
        };

        Ok(ActionDiff {
            executed_steps: executed,
            resolved_targets,
            focus_before,
            focus_after: rt.focus.focused(),
            cursor_after: *rt.last_cursor,
            added_text,
            removed_text,
            a11y_count_before: before_a11y_count,
            a11y_count_after: self.last_a11y_nodes.len(),
            changed_a11y_labels,
            pixel_changed_ratio,
            theme_name_after: rt.theme.name.clone(),
            viewport_after: *rt.viewport,
            app_command_results,
        })
    }

    fn dispatch_click<A: VellumApp>(
        &mut self,
        rt: &mut DevtoolsRuntimeView<'_, A>,
        x: f32,
        y: f32,
        button: MouseButton,
    ) {
        self.dispatch_single_event(rt, UiEvent::PointerMove { x, y });
        self.dispatch_single_event(rt, UiEvent::PointerDown { x, y, button });
        self.dispatch_single_event(rt, UiEvent::PointerUp { x, y, button });
    }

    fn dispatch_single_event<A: VellumApp>(
        &mut self,
        rt: &mut DevtoolsRuntimeView<'_, A>,
        ev: UiEvent,
    ) {
        if let UiEvent::ThemeChanged(scheme) = ev {
            rt.app.on_theme_changed(scheme);
        }
        rt.input.push(ev.clone());
        let mut ctx = EventCtx::new(
            WindowId::PRIMARY,
            rt.input,
            rt.focus,
            rt.theme,
            rt.wake_proxy,
            rt.actions,
        )
        .with_monitor_size(rt.monitor_size);
        let _ = rt.app.on_event(ev, &mut ctx);
    }

    fn resolve_target_point(&self, query: &str) -> Result<(f32, f32, String), DevError> {
        let trimmed = query.trim();
        // 1. #N Set-of-Marks annotation number.
        if let Some(num_str) = trimmed.strip_prefix('#')
            && let Ok(mark_num) = num_str.parse::<usize>()
            && let Some(m) = self.last_annotations.iter().find(|m| m.mark == mark_num)
        {
            let c = m.bounds.center();
            return Ok((c.x, c.y, format!("#{} {} ({:?})", m.mark, m.kind, m.label)));
        }

        // 2. Exact FocusId hash (from string or raw u64).
        let hash_id = FocusId::from_str(trimmed);
        let raw_id = trimmed.parse::<u64>().ok().map(FocusId::new);
        if let Some(node) = self
            .last_a11y_nodes
            .iter()
            .find(|n| n.id == hash_id || raw_id == Some(n.id))
        {
            let c = node.bounds.center();
            return Ok((c.x, c.y, format!("a11y:{:?}({:?})", node.role, node.label)));
        }

        // 3. Exact or case-insensitive substring match on A11yNode label.
        let lower = trimmed.to_ascii_lowercase();
        if let Some(node) = self
            .last_a11y_nodes
            .iter()
            .find(|n| n.label.eq_ignore_ascii_case(trimmed))
            .or_else(|| {
                self.last_a11y_nodes
                    .iter()
                    .find(|n| n.label.to_ascii_lowercase().contains(&lower))
            })
        {
            let c = node.bounds.center();
            return Ok((c.x, c.y, format!("a11y:{:?}({:?})", node.role, node.label)));
        }

        // 4. Exact or case-insensitive substring match on captured rendered text!
        if let Some(span) = self
            .last_captured_text
            .iter()
            .find(|s| s.text.trim().eq_ignore_ascii_case(trimmed))
            .or_else(|| {
                self.last_captured_text
                    .iter()
                    .find(|s| s.text.to_ascii_lowercase().contains(&lower))
            })
        {
            let c = span.bounds.center();
            return Ok((c.x, c.y, format!("text:{:?}", span.text)));
        }

        let sample_targets: Vec<String> = self
            .last_a11y_nodes
            .iter()
            .map(|n| n.label.clone())
            .chain(self.last_captured_text.iter().map(|t| t.text.clone()))
            .filter(|s| !s.trim().is_empty())
            .take(8)
            .collect();
        Err(DevError::invalid_argument(
            format!("Could not locate UI target matching {query:?}"),
            Some(format!(
                "Call vellum_inspect or vellum_screenshot(annotate=true) first. Visible targets include: {:?}",
                sample_targets
            )),
        ))
    }

    fn resolve_focus_id(&self, query: &str) -> Result<(FocusId, String), DevError> {
        let trimmed = query.trim();
        let hash_id = FocusId::from_str(trimmed);
        let raw_id = trimmed.parse::<u64>().ok().map(FocusId::new);
        let lower = trimmed.to_ascii_lowercase();
        if let Some(node) = self.last_a11y_nodes.iter().find(|n| {
            n.id == hash_id
                || raw_id == Some(n.id)
                || n.label.eq_ignore_ascii_case(trimmed)
                || n.label.to_ascii_lowercase().contains(&lower)
        }) {
            return Ok((node.id, format!("{:?}:{:?}", node.role, node.label)));
        }
        Ok((hash_id, format!("FocusId::from_str({trimmed:?})")))
    }

    fn build_inspection<A: VellumApp>(
        &self,
        rt: &DevtoolsRuntimeView<'_, A>,
        include_draw_ops: bool,
        include_text: bool,
        include_a11y: bool,
        include_app_state: bool,
        max_draw_ops: usize,
    ) -> FrameInspection {
        let focused = rt.focus.focused();
        let focused_label = focused.and_then(|fid| {
            self.last_a11y_nodes
                .iter()
                .find(|n| n.id == fid)
                .map(|n| n.label.clone())
        });
        let pending_human_pins = self
            .inbox
            .iter()
            .filter(|e| matches!(e, DevEvent::HumanPin { .. }))
            .count();

        FrameInspection {
            app_title: self.app_title.clone(),
            frame_number: self.frame_number,
            time_s: *rt.time_s,
            viewport: *rt.viewport,
            scale_factor: *rt.scale_factor,
            viewport_class: ViewportClass::from_width(rt.viewport.width),
            insets: *rt.insets,
            focused_window: rt.focused,
            system_color_scheme: rt.system_color_scheme,
            reduced_motion: rt.reduced_motion,
            cursor: *rt.last_cursor,
            theme: ThemeSummary::from_theme(rt.theme),
            focus: FocusSummary {
                focused,
                focused_label,
                focus_visible: rt.focus.focus_visible(),
                focusable_count: rt.focus.focusable_order().len(),
                focusable_order: rt.focus.focusable_order().to_vec(),
            },
            a11y_nodes: if include_a11y {
                self.last_a11y_nodes.clone()
            } else {
                Vec::new()
            },
            a11y_roots: if include_a11y {
                self.last_a11y_roots.clone()
            } else {
                Vec::new()
            },
            captured_text: if include_text {
                self.last_captured_text.clone()
            } else {
                Vec::new()
            },
            draw_summary: build_draw_summary(rt.draw_list),
            draw_ops: if include_draw_ops {
                collect_draw_ops(rt.draw_list, None, max_draw_ops.min(500))
            } else {
                Vec::new()
            },
            batch: build_batch_summary(rt.renderer),
            atlas: build_atlas_summary(rt.atlas),
            text_cache: build_text_cache_summary(rt.text),
            app_state: if include_app_state {
                rt.app.devtools_state()
            } else {
                None
            },
            pending_human_pins,
            overlay_visible: self.overlay_visible,
            inspect_mode: self.inspect_mode,
            recording: self.recording,
        }
    }

    fn run_frame_audit<A: VellumApp>(
        &self,
        rt: &DevtoolsRuntimeView<'_, A>,
        rgba: Option<(&[u8], u32, u32)>,
        opts: AuditOptions,
    ) -> vellum_devtools::AuditReport {
        let batch = build_batch_summary(rt.renderer);
        let atlas = build_atlas_summary(rt.atlas);
        let text_cache = build_text_cache_summary(rt.text);
        let jank_33ms = self.last_perf_snapshot.map(|p| p.jank_33ms).unwrap_or(0);
        run_audit(
            &AuditInput {
                viewport: *rt.viewport,
                scale_factor: *rt.scale_factor,
                insets: *rt.insets,
                a11y_nodes: &self.last_a11y_nodes,
                captured_text: &self.last_captured_text,
                rgba,
                batch: &batch,
                atlas: &atlas,
                text_cache: &text_cache,
                jank_33ms,
            },
            opts,
        )
    }
}

// ---------------------------------------------------------------------------
// DrawList / Atlas / Batch / Overlay helpers
// ---------------------------------------------------------------------------

fn linear_channel_to_srgb(v: f32) -> f32 {
    let c = v.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

fn linear_rgba_to_hex(lin: [f32; 4]) -> String {
    let c = Color::rgba(
        linear_channel_to_srgb(lin[0]),
        linear_channel_to_srgb(lin[1]),
        linear_channel_to_srgb(lin[2]),
        lin[3].clamp(0.0, 1.0),
    );
    c.to_hex_rgba()
}

fn px_arr_to_logical_rect(raw: [f32; 4], scale: f32) -> Rect {
    let inv = 1.0 / scale.max(0.1);
    Rect::new(raw[0] * inv, raw[1] * inv, raw[2] * inv, raw[3] * inv)
}

fn build_draw_summary(list: &DrawList) -> DrawSummary {
    let mut fx_modes: BTreeSet<u32> = BTreeSet::new();
    for fx in &list.fx_cmds {
        fx_modes.insert(fx.params[0].round().max(0.0) as u32);
    }
    DrawSummary {
        total_ops: list.len(),
        sdf_count: list.sdf_cmds.len(),
        tex_count: list.tex_cmds.len(),
        fx_count: list.fx_cmds.len(),
        custom_count: list.custom_cmds.len(),
        draw_list_bytes: list.memory_bytes(),
        allocated_bytes: list.allocated_bytes(),
        fx_modes_used: fx_modes.into_iter().collect(),
    }
}

fn collect_draw_ops(
    list: &DrawList,
    hit_point: Option<(f32, f32)>,
    limit: usize,
) -> Vec<DrawOpSummary> {
    let scale = list.scale_factor.max(0.1);
    let mut out = Vec::new();
    for (op_index, op) in list.ops.iter().enumerate() {
        let summary = match op.kind {
            DrawOpKind::Sdf => {
                let Some(cmd) = list.sdf_cmds.get(op.index as usize) else {
                    continue;
                };
                let rect = px_arr_to_logical_rect(cmd.rect, scale);
                let clip_rect = px_arr_to_logical_rect(cmd.clip_rect, scale);
                if let Some((hx, hy)) = hit_point
                    && (!rect.contains(hx, hy) || !clip_rect.contains(hx, hy))
                {
                    continue;
                }
                let mode = cmd.sheen_params[3].round().max(0.0) as u32;
                let border_w = cmd.sheen_params[2] / scale;
                DrawOpSummary {
                    op_index,
                    kind: "sdf".into(),
                    rect,
                    clip_rect,
                    color_hex: Some(linear_rgba_to_hex(cmd.color_top)),
                    border_hex: (border_w > 0.01).then(|| linear_rgba_to_hex(cmd.border_color)),
                    mode: Some(mode),
                    detail: Some(format!(
                        "radii=[{:.1},{:.1},{:.1},{:.1}] border={:.1}dp",
                        cmd.radii[0] / scale,
                        cmd.radii[1] / scale,
                        cmd.radii[2] / scale,
                        cmd.radii[3] / scale,
                        border_w
                    )),
                }
            }
            DrawOpKind::AtlasTex | DrawOpKind::ExternalTex => {
                let Some(cmd) = list.tex_cmds.get(op.index as usize) else {
                    continue;
                };
                let rect = px_arr_to_logical_rect(cmd.rect, scale);
                let clip_rect = px_arr_to_logical_rect(cmd.clip_rect, scale);
                if let Some((hx, hy)) = hit_point
                    && (!rect.contains(hx, hy) || !clip_rect.contains(hx, hy))
                {
                    continue;
                }
                let is_mask = cmd.params[1] > 0.5;
                DrawOpSummary {
                    op_index,
                    kind: if op.kind == DrawOpKind::ExternalTex {
                        "external_tex".into()
                    } else if is_mask {
                        "atlas_glyph_mask".into()
                    } else {
                        "atlas_rgba".into()
                    },
                    rect,
                    clip_rect,
                    color_hex: Some(linear_rgba_to_hex(cmd.tint)),
                    border_hex: None,
                    mode: Some(if is_mask { 1 } else { 0 }),
                    detail: (op.kind == DrawOpKind::ExternalTex)
                        .then(|| format!("external_tex_id={}", op.aux)),
                }
            }
            DrawOpKind::Fx => {
                let Some(cmd) = list.fx_cmds.get(op.index as usize) else {
                    continue;
                };
                let rect = px_arr_to_logical_rect(cmd.rect, scale);
                let clip_rect = px_arr_to_logical_rect(cmd.clip_rect, scale);
                if let Some((hx, hy)) = hit_point
                    && (!rect.contains(hx, hy) || !clip_rect.contains(hx, hy))
                {
                    continue;
                }
                let mode = cmd.params[0].round().max(0.0) as u32;
                DrawOpSummary {
                    op_index,
                    kind: "fx".into(),
                    rect,
                    clip_rect,
                    color_hex: Some(linear_rgba_to_hex(cmd.color_a)),
                    border_hex: Some(linear_rgba_to_hex(cmd.color_b)),
                    mode: Some(mode),
                    detail: Some(format!(
                        "p=[{:.2}, {:.2}, {:.2}]",
                        cmd.params[1], cmd.params[2], cmd.params[3]
                    )),
                }
            }
            DrawOpKind::Custom => {
                let Some(cmd) = list.custom_cmds.get(op.index as usize) else {
                    continue;
                };
                let rect = px_arr_to_logical_rect(cmd.rect, scale);
                let clip_rect = px_arr_to_logical_rect(cmd.clip_rect, scale);
                if let Some((hx, hy)) = hit_point
                    && (!rect.contains(hx, hy) || !clip_rect.contains(hx, hy))
                {
                    continue;
                }
                DrawOpSummary {
                    op_index,
                    kind: "custom_wgsl".into(),
                    rect,
                    clip_rect,
                    color_hex: None,
                    border_hex: None,
                    mode: Some(cmd.pipeline.0),
                    detail: Some(format!(
                        "pipeline_id={} payload_bytes={}",
                        cmd.pipeline.0, cmd.payload_len
                    )),
                }
            }
        };
        out.push(summary);
        if out.len() >= limit {
            break;
        }
    }
    out
}

fn build_batch_summary(renderer: &Renderer) -> BatchSummary {
    let s = renderer.last_batch_stats();
    let ratio = if s.draw_runs == 0 {
        0.0
    } else {
        (s.total_ops as f32 / s.draw_runs as f32 * 100.0).round() / 100.0
    };
    BatchSummary {
        total_ops: s.total_ops,
        draw_runs: s.draw_runs,
        sdf_instances: s.sdf_instances,
        tex_instances: s.tex_instances,
        fx_instances: s.fx_instances,
        custom_draws: s.custom_draws,
        batch_ratio: ratio,
    }
}

fn build_atlas_summary(atlas: &TextureAtlas) -> AtlasSummary {
    AtlasSummary {
        width: atlas.width,
        height: atlas.height,
        used_height: atlas.used_height(),
        usage_pct: atlas.usage_pct(),
        external_count: atlas.external_count(),
        external_bytes: atlas.external_bytes(),
    }
}

fn build_text_cache_summary(text: &TextEngine) -> TextCacheSummary {
    let s = text.cache_stats();
    TextCacheSummary {
        shape_hits: s.shape_hits,
        shape_misses: s.shape_misses,
        glyph_hits: s.glyph_hits,
        glyph_misses: s.glyph_misses,
        culled_draws: s.culled_draws,
        evictions: s.evictions,
        hit_rate: s.shape_hit_rate(),
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_hud_callout_box(
    draw: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    theme: &Theme,
    rect: Rect,
    label: &str,
    accent: Color,
    viewport: Size,
) {
    draw.rect_bordered(rect, 4.0, accent.with_alpha(0.14), 2.0, accent);
    // Corner target ticks (holo-bracket feel using pure theme accent).
    let arm = 8.0f32.min(rect.w * 0.35).min(rect.h * 0.35).max(3.0);
    let t = 2.0f32;
    draw.rect(Rect::new(rect.x - 1.0, rect.y - 1.0, arm, t), accent);
    draw.rect(Rect::new(rect.x - 1.0, rect.y - 1.0, t, arm), accent);
    draw.rect(Rect::new(rect.right() - arm + 1.0, rect.y - 1.0, arm, t), accent);
    draw.rect(Rect::new(rect.right() - 1.0, rect.y - 1.0, t, arm), accent);
    draw.rect(Rect::new(rect.x - 1.0, rect.bottom() - 1.0, arm, t), accent);
    draw.rect(Rect::new(rect.x - 1.0, rect.bottom() - arm + 1.0, t, arm), accent);
    draw.rect(Rect::new(rect.right() - arm + 1.0, rect.bottom() - 1.0, arm, t), accent);
    draw.rect(Rect::new(rect.right() - 1.0, rect.bottom() - arm + 1.0, t, arm), accent);

    if label.is_empty() {
        return;
    }
    let style = TextStyle::mono(10.5, theme.palette.ink_strong);
    let (tw, th) = text.measure(label, style, None);
    let pill_w = (tw + 12.0).min((viewport.width - 12.0).max(40.0));
    let pill_h = (th + 6.0).max(18.0);
    let px = rect.x.clamp(4.0, (viewport.width - pill_w - 4.0).max(4.0));
    let py = if rect.y >= pill_h + 4.0 {
        rect.y - pill_h - 4.0
    } else {
        (rect.bottom() + 4.0).min((viewport.height - pill_h - 4.0).max(4.0))
    };
    let pill = Rect::new(px, py, pill_w, pill_h);
    draw.rect_bordered(pill, 4.0, theme.palette.elevated.with_alpha(0.94), 1.0, accent);
    text.draw_truncated(
        draw,
        atlas,
        label,
        px + 6.0,
        py + 3.0,
        (pill_w - 12.0).max(12.0),
        "…",
        style,
    );
}
