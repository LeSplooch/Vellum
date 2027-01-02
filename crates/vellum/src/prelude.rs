//! Curated, ergonomic imports for Vellum applications.
//!
//! ```no_run
//! use vellum::prelude::*;
//! ```

pub use vellum_core::{
    A11yNode, A11yRole, A11yTree, Color, ColorParseError, ColorScheme, CornerRadii, CursorKind,
    Edges, FocusId, FocusManager, InputState, Key, Modifiers, MouseButton, NamedKey, Point, Rect,
    Size, UiEvent, ViewportBreakpoints, ViewportClass,
};

pub use vellum_theme::{
    Density, Elevation, MotionIntensity, MotionTokens, RadiiTokens, SemanticPalette,
    SpacingTokens, SpringParams, SurfaceStyle, SurfaceTokens, Theme, TypographyTokens,
};

pub use vellum_anim::{
    AnimBank, AnimTelemetry, AnimatedPresence, DEFAULT_STAGGER_ITEM_DURATION, Ease, FloatingBurst,
    FrameScheduler, GestureKind, GestureTracker, ImpulseSpring, MomentumScroll, MotionPreset,
    Particle, ParticlePool, ParticleShape, PresencePhase, ScrollLean, ScrollParallax,
    SmoothScrollAnim, SpringColor, SpringF32, SpringMotionState, SpringVec2, SquashSpring,
    StaggerConfig, stagger_progress, stagger_progress_with_duration,
};

pub use vellum_layout::{
    FlexTree, ShellConfig, ShellRects, col_style, compute_shell_rects,
    compute_shell_rects_configured, compute_shell_rects_with_rail, grid_style, row_style,
};

pub use vellum_render::{
    AtlasEntry, BatchStats, CoreIcon, CustomDrawCmd, CustomDrawContext, CustomDrawItem,
    CustomDrawPass, CustomPipelineId, CustomPipelineRegistry, CustomPrepareContext, DrawList,
    DrawOp, DrawOpKind, FxInstance, IconId, IconRegistry, Renderer, SdfInstance, SpatialBatcher,
    TexInstance, TextureAtlas,
};

pub use vellum_text::{
    FontConfig, FontFaceBytes, FontFamily, FontRegistry, FontSlot, FontSlotOverrides, TextEngine,
    TextHighlight, TextStyle,
};

pub use vellum_widgets::{
    AreaLineChartConfig, AreaLineChartHit, AvatarPresence, AvatarRingConfig, BarChartItem,
    ButtonMotion, ButtonState, ButtonStyle, ChamferMask, ChartSeries, CheckboxState,
    ColorPickerConfig, ColorPickerDrag, ColorPickerLayout, ColorPickerState, ColumnAlign,
    CommandPaletteItem, CommandPaletteLayout, CommandPaletteState,
    ComposerAction, ComposerPillConfig, ComposerPillRects, ContextMenuItem, DeviceKind,
    DEFAULT_TOUCH_SLOP, DialogAction, DialogConfig, DialogRects, DropdownOption, DropdownState,
    EmptyStateConfig, ErrorStateConfig, FreshnessState,
    HorizontalBarChartConfig, HoverPillTracker, HUD_INSPECTOR_ROW_PAD_X, HudAccordionLayout,
    HudButtonConfig, HudCalloutLayout, HudChecklistConfig,
    HudChecklistItem, HudChecklistLayout, HudChecklistStatus, HudChipItem, HudChipStripConfig,
    HudChipStripLayout, HudDiffLine, HudDiffLineKind, HudDiffLineOwned, HudDiffViewerConfig,
    HudDiffViewerLayout, HudDrawerConfig, HudDrawerLayout, HudInspectorRowConfig,
    HudInspectorRowCustomConfig, HudInspectorRowLayout, HudKvGridConfig,
    HudKvItem, HudMeterConfig, HudPanelConfig, HudPanelSpan, HudPipelineConfig, HudPipelineLayout,
    HudPipelineStageState, HudPipelineStep, HudPortalConfig, HudPortalPhase,
    HudPreviewBannerConfig, HudPreviewBannerLayout, HudReactorConfig, HudTabBarConfig,
    HudTabBarLayout, HudTabItem, InlineHighlightSpan, KpiItem, PROSE_MAX_MEASURE_DP,
    PopoverConfig, PopoverPlacement,
    ProgressRingConfig, RadarBlip, RadialGaugeConfig, ScrollAlign, ScrollArea, ScrollAreaConfig,
    ScrollAreaLayout, ScrollAreaState, SeverityTone, SliderConfig, SliderState, SortDirection,
    SparklineConfig, SplitDirection, SplitPane, SplitPaneConfig, SplitPaneRects, SplitPaneState,
    TabBarLayout, TabBarState, TabItem, TableCell, TableColumn, TableRowStyle, TextInputAction,
    TextInputDrawOptions, TextInputHitMap, TextInputState, TextInputStyle, Toast, ToastKind,
    ToggleState, TooltipConfig, TouchScrollRouter, TouchTapResult, VirtualList, VirtualListState,
    VisibleRow,
    compute_table_column_rects, draw_area_line_chart, draw_atmospheric_backdrop, draw_avatar_ring,
    draw_avatar_stack, draw_avatar_with_devices, draw_badge, draw_badge_in_rect, draw_button,
    draw_button_anim, draw_button_playful, draw_card, draw_checkbox, draw_checkbox_box,
    draw_color_picker, draw_command_palette, draw_composer_pill, draw_composer_pill_with_actions,
    draw_context_menu, draw_context_menu_animated, draw_device_icon, draw_device_status_icons,
    draw_dialog, draw_dialog_animated, draw_divider, draw_dropdown_menu, draw_dropdown_trigger,
    draw_empty_state, draw_error_state, draw_focus_ring, draw_freshness_badge,
    draw_horizontal_bar_chart, draw_hud_accordion, draw_hud_accordion_custom,
    draw_hud_anchor_grid, draw_hud_badge, draw_hud_badge_fitted, draw_hud_brackets,
    draw_hud_button, draw_hud_button_anim, draw_hud_callout, draw_hud_callout_custom,
    draw_hud_checklist, draw_hud_chip_strip, draw_hud_completion_pulse, draw_hud_diff_viewer,
    draw_hud_drawer, draw_hud_inspector_row, draw_hud_inspector_row_custom, draw_hud_kbd,
    draw_hud_kv_grid, draw_hud_meter, draw_hud_panel,
    draw_hud_panel_begin, draw_hud_panel_end, draw_hud_pipeline_stepper, draw_hud_portal_overlay,
    draw_hud_preview_banner, draw_hud_reactor, draw_hud_scrollbar, draw_hud_sort_indicator,
    draw_hud_spotlight, draw_hud_spotlight_masked, draw_hud_tab_bar, draw_hud_top_rail,
    draw_hud_virtual_list,
    draw_hud_wrapped_text, draw_interactive_surface, draw_kpi_strip, draw_panel,
    draw_panel_with_radii, draw_particles, draw_pill, draw_popover, draw_popover_with_config,
    draw_progress_bar, draw_progress_bar_labeled, draw_progress_ring,
    draw_progress_ring_with_config, draw_prose, draw_radial_gauge, draw_radial_gauge_with_config,
    draw_radio, draw_radio_circle, draw_segmented, draw_segmented_animated, draw_segmented_liquid,
    draw_skeleton_lines, draw_skeleton_rect, draw_slider, draw_sparkline, draw_status_pill,
    draw_surface_style, draw_table_header, draw_table_row, draw_tabs, draw_text_input,
    draw_text_input_multiline, draw_toast, draw_toast_animated, draw_toggle, draw_tooltip,
    draw_tooltip_with_config, draw_virtual_list, draw_virtual_list_with_scrollbar, draw_well,
    fit_hud_single_line, handle_color_picker_event, handle_command_palette_event,
    handle_dropdown_event, handle_slider_event, handle_tabs_event, hit_test_table_header,
    hud_accordion_body_width, hud_callout_content_width, hud_inspector_row_body_width,
    layout_color_picker, layout_dialog, layout_dropdown_menu, layout_hud_chip_strip, layout_tabs,
    measure_badge, measure_composer_height, measure_hud_badge, measure_status_pill,
    measure_text_input_height, parse_unified_diff, style_body, style_body_sm, style_caption,
    style_display, style_h1,
    style_h2, style_h3, style_metric, style_micro, style_mono, style_overline,
};

#[cfg(feature = "platform")]
pub use vellum_platform::{
    AppDirs, ClipboardImage, DeviceFormFactor, FileFilter, HapticKind, Insets, NotificationRequest,
    PlatformError, SoftInputMode, TrayConfig, TrayEvent, TrayHandle, TrayIconRgba, TrayMenuItem,
};

#[cfg(feature = "app")]
pub use vellum_app::{
    AppConfig, AppError, AppUserEvent, BackgroundCtx, DevtoolsConfig, EventCtx, FrameCtx,
    FrameOutput, FrameTelemetrySnapshot, GpuErrorEvent, GpuInitInfo, HeadlessFrameResult,
    HeadlessRunner, InitCtx, OverlayAnchor, OverlayKeyboardMode, OverlayLayer, OverlayMargins,
    OverlaySurfaceConfig, ResumeTelemetryInfo, VellumApp, WakeProxy, WindowAction,
    WindowActionQueue, WindowId, WindowSpec, run_desktop, run_overlay,
};
