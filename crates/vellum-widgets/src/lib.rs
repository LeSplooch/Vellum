//! `vellum-widgets`: complete theme-driven pure-Rust GPU widget library for Vellum.
//!
//! Includes core state machines, O(visible) virtualized list engine, scrollable areas,
//! resizable split panes, viewport-clamping overlay geometry, pure-SDF surfaces & badges,
//! full interactive controls (buttons, checkboxes, radios, toggles, sliders, segmented controls,
//! progress bars, 270° FX radial gauges, tabs, dropdowns), single-line/multi-line/composer text
//! input rendering, and rich overlays (dialogs, context menus, tooltips, toasts, popovers).
//!
//! Every visual primitive is driven 100% by [`vellum_theme::Theme`] with zero hardcoded theme hex colors.

pub mod badge;
pub mod charts;
pub mod color_picker;
pub mod command_palette;
pub mod control_state;
pub mod controls;
pub mod data_table;
pub mod hud;
pub mod hud_workbench;
pub mod overlay_geom;
pub mod overlays;
pub mod scroll;
pub mod split_pane;
pub mod states;
pub mod surface;
pub mod text_input;
pub mod text_input_state;
pub mod typography;
pub mod virtual_list;

pub use badge::{
    BADGE_MIN_HEIGHT, BADGE_MIN_WIDTH, BADGE_PAD_X, draw_badge, draw_badge_in_rect, measure_badge,
};
pub use charts::{
    AreaLineChartConfig, AreaLineChartHit, BarChartItem, ChartSeries, HorizontalBarChartConfig,
    SeverityTone, SparklineConfig, draw_area_line_chart, draw_horizontal_bar_chart,
    draw_sparkline, draw_status_pill, measure_status_pill,
};
pub use data_table::{
    ColumnAlign, KpiItem, SortDirection, TableCell, TableColumn, TableRowStyle,
    compute_table_column_rects, draw_kpi_strip, draw_table_header, draw_table_row,
    hit_test_table_header,
};
pub use color_picker::{
    ColorPickerConfig, ColorPickerDrag, ColorPickerLayout, ColorPickerState, draw_color_picker,
    handle_color_picker_event, layout_color_picker,
};
pub use command_palette::{
    CommandPaletteItem, CommandPaletteLayout, CommandPaletteState, draw_command_palette,
    handle_command_palette_event,
};
pub use hud::{
    ChamferMask, HUD_INSPECTOR_ROW_PAD_X, HudAccordionLayout, HudButtonConfig, HudCalloutLayout,
    HudChecklistConfig, HudChecklistItem, HudChecklistLayout, HudChecklistStatus, HudChipItem,
    HudChipStripConfig, HudChipStripLayout, HudDiffLine, HudDiffLineKind, HudDiffLineOwned,
    HudDiffViewerConfig, HudDiffViewerLayout, HudDrawerConfig, HudDrawerLayout,
    HudInspectorRowConfig, HudInspectorRowCustomConfig, HudInspectorRowLayout, HudKvGridConfig,
    HudKvItem, HudMeterConfig, HudPanelConfig, HudPanelSpan, HudPipelineConfig, HudPipelineLayout,
    HudPipelineStageState, HudPipelineStep, HudPortalConfig, HudPortalPhase,
    HudPreviewBannerConfig, HudPreviewBannerLayout, HudReactorConfig, HudTabBarConfig,
    HudTabBarLayout, HudTabItem, RadarBlip, draw_hud_accordion, draw_hud_accordion_custom,
    draw_hud_anchor_grid, draw_hud_badge, draw_hud_badge_fitted, draw_hud_brackets,
    draw_hud_button, draw_hud_button_anim, draw_hud_callout, draw_hud_callout_custom,
    draw_hud_checklist, draw_hud_chip_strip, draw_hud_completion_pulse, draw_hud_diff_viewer,
    draw_hud_drawer, draw_hud_inspector_row, draw_hud_inspector_row_custom, draw_hud_kbd,
    draw_hud_kv_grid, draw_hud_meter, draw_hud_panel, draw_hud_panel_begin, draw_hud_panel_end,
    draw_hud_pipeline_stepper, draw_hud_portal_overlay, draw_hud_preview_banner, draw_hud_reactor,
    draw_hud_scrollbar, draw_hud_sort_indicator, draw_hud_spotlight, draw_hud_spotlight_masked,
    draw_hud_tab_bar, draw_hud_top_rail, draw_hud_virtual_list, draw_hud_wrapped_text,
    fit_hud_single_line, hud_accordion_body_width, hud_callout_content_width,
    hud_inspector_row_body_width, layout_hud_chip_strip, measure_hud_badge, parse_unified_diff,
};
pub use control_state::{
    CheckboxState, SliderConfig, SliderState, ToggleState, draw_checkbox_box, draw_progress_bar,
    draw_radio_circle, draw_slider, draw_toggle, handle_slider_event,
};
pub use controls::{
    ButtonMotion, ButtonState, ButtonStyle, DropdownOption, DropdownState, HoverPillTracker,
    ProgressRingConfig, RadialGaugeConfig, TabBarLayout, TabBarState, TabItem, draw_button,
    draw_button_anim, draw_button_playful, draw_checkbox, draw_dropdown_menu,
    draw_dropdown_trigger, draw_particles, draw_progress_bar_labeled, draw_progress_ring,
    draw_progress_ring_with_config, draw_radial_gauge, draw_radial_gauge_with_config, draw_radio,
    draw_segmented, draw_segmented_animated, draw_segmented_liquid, draw_tabs,
    handle_dropdown_event, handle_tabs_event, layout_dropdown_menu, layout_tabs,
};
pub use overlay_geom::{
    CONTEXT_MENU_ITEM_HEIGHT, CONTEXT_MENU_PADDING, CONTEXT_MENU_RADIUS,
    CONTEXT_MENU_SEPARATOR_HEIGHT, CONTEXT_MENU_VIEWPORT_MARGIN, CONTEXT_MENU_WIDTH,
    ContextMenuItem, PopoverPlacement, clamp_popover_rect, clamp_popover_rect_with_offset,
    draw_context_menu_surface, draw_modal_backdrop, draw_modal_backdrop_alpha,
    layout_context_menu,
};
pub use overlays::{
    DialogAction, DialogConfig, DialogRects, PopoverConfig, Toast, ToastKind, TooltipConfig,
    draw_context_menu, draw_context_menu_animated, draw_dialog, draw_dialog_animated, draw_popover,
    draw_popover_with_config, draw_toast, draw_toast_animated, draw_tooltip,
    draw_tooltip_with_config, layout_dialog,
};
pub use scroll::{
    DEFAULT_JUMP_FAB_THRESHOLD, DEFAULT_TOUCH_SLOP, ScrollArea, ScrollAreaConfig,
    ScrollAreaLayout, ScrollAreaState, TouchScrollRouter, TouchTapResult,
};
pub use split_pane::{
    SplitDirection, SplitPane, SplitPaneConfig, SplitPaneRects, SplitPaneState,
};
pub use states::{
    EmptyStateConfig, ErrorStateConfig, FreshnessState, draw_empty_state, draw_error_state,
    draw_freshness_badge, draw_skeleton_lines, draw_skeleton_rect,
};
pub use surface::{
    AVATAR_STACK_STEP_RATIO, AvatarPresence, AvatarRingConfig, DeviceKind, MAX_AVATAR_STACK,
    avatar_stack_step, avatar_stack_visible_count, device_status_icons_width,
    draw_atmospheric_backdrop, draw_avatar_ring, draw_avatar_stack,
    draw_avatar_stack_with_fallback, draw_avatar_with_devices, draw_card, draw_device_icon,
    draw_device_status_icons, draw_divider, draw_focus_ring, draw_interactive_surface, draw_panel,
    draw_panel_with_radii, draw_pill, draw_surface_style, draw_well, measure_avatar_stack_width,
};
pub use typography::{
    PROSE_MAX_MEASURE_DP, draw_prose, style_body, style_body_sm, style_caption, style_display,
    style_h1, style_h2, style_h3, style_metric, style_micro, style_mono, style_overline,
};
pub use text_input::{
    ComposerAction, ComposerPillConfig, ComposerPillRects, TextInputDrawOptions, TextInputHitMap,
    TextInputStyle, draw_composer_pill, draw_composer_pill_with_actions, draw_text_input,
    draw_text_input_multiline, measure_composer_height, measure_text_input_height,
};
pub use text_input_state::{
    ClipboardShortcut, InlineHighlightSpan, TextInputAction, TextInputState, UNDO_CAPACITY,
    floor_char_boundary, grapheme_boundaries, grapheme_count, next_grapheme_boundary,
    prev_grapheme_boundary, utf8_to_utf16_units, utf16_to_utf8_byte,
};
pub use virtual_list::{
    DEFAULT_OVERSCAN, ScrollAlign, VirtualList, VirtualListState, VisibleRow, draw_virtual_list,
    draw_virtual_list_with_scrollbar,
};
