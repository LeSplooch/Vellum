//! Pure-safe-Rust code generator turning recorded live [`vellum_core::UiEvent`] sessions
//! into clean, deterministic `vellum-test` (`HeadlessHarness` + `InputScript`) regression tests.

use vellum_core::{Key, Modifiers, MouseButton, Size, UiEvent};

use crate::protocol::RecordedEvent;

/// Sanitizes an arbitrary label into a valid snake_case Rust test function identifier.
pub fn sanitize_test_ident(name: &str) -> String {
    let mut out = String::new();
    let mut prev_underscore = true;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_underscore = false;
        } else if !prev_underscore {
            out.push('_');
            prev_underscore = true;
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        String::from("recorded_ui_repro")
    } else if trimmed.starts_with(|c: char| c.is_ascii_digit()) {
        format!("_{trimmed}")
    } else {
        trimmed.to_string()
    }
}

/// Converts a slice of [`RecordedEvent`]s into a ready-to-compile Rust regression test using
/// `vellum_test::{HeadlessHarness, InputScript}`.
///
/// Coalesces consecutive noisy `PointerMove` events while preserving clicks, keys, typing,
/// scrolls, and resizes faithfully.
pub fn generate_rust_repro_test(
    test_name: &str,
    app_type: &str,
    viewport: Size,
    scale_factor: f32,
    events: &[RecordedEvent],
) -> String {
    let fn_name = sanitize_test_ident(test_name);
    let w = viewport.width.round().max(1.0) as u32;
    let h = viewport.height.round().max(1.0) as u32;

    let mut lines: Vec<String> = Vec::new();
    lines.push("#[test]".into());
    lines.push(format!("fn {fn_name}() {{"));
    lines.push("    use vellum::prelude::*;".into());
    lines.push("    use vellum_test::{HeadlessHarness, InputScript};".into());
    lines.push(String::new());
    lines.push(format!(
        "    let mut harness = HeadlessHarness::with_config({w}, {h}, {scale_factor:.2}, Theme::default(), FontConfig::default());"
    ));
    lines.push(format!("    let mut app = {app_type};"));
    lines.push("    let _initial = harness.render_app(&mut app, &[]);".into());
    lines.push(String::new());
    lines.push("    let script = InputScript::new()".into());

    // Coalesce consecutive pointer moves so generated scripts stay clean and readable.
    let mut i = 0usize;
    while i < events.len() {
        let rec = &events[i];
        if matches!(rec.event, UiEvent::PointerMove { .. }) {
            let mut j = i;
            while j + 1 < events.len() && matches!(events[j + 1].event, UiEvent::PointerMove { .. })
            {
                j += 1;
            }
            // Skip redundant move right before a click at the exact same spot.
            if j + 1 < events.len() && matches!(events[j + 1].event, UiEvent::PointerDown { .. }) {
                i = j + 1;
                continue;
            }
            if let UiEvent::PointerMove { x, y } = events[j].event {
                lines.push(format!("        .move_to({x:.1}, {y:.1})"));
            }
            i = j + 1;
            continue;
        }

        // Collapse PointerDown + PointerUp at ~same position into `.click(x, y)` / `.right_click(x, y)`.
        if let UiEvent::PointerDown { x, y, button } = rec.event
            && i + 1 < events.len()
            && let UiEvent::PointerUp {
                x: ux,
                y: uy,
                button: ub,
            } = events[i + 1].event
            && button == ub
            && (x - ux).abs() <= 4.0
            && (y - uy).abs() <= 4.0
        {
            let comment = rec
                .target_hint
                .as_deref()
                .map(|h| format!(" // target: {h}"))
                .unwrap_or_default();
            match button {
                MouseButton::Left => lines.push(format!("        .click({x:.1}, {y:.1}){comment}")),
                MouseButton::Right => {
                    lines.push(format!("        .right_click({x:.1}, {y:.1}){comment}"))
                }
                _ => {
                    lines.push(format!(
                        "        .push(UiEvent::PointerDown {{ x: {x:.1}, y: {y:.1}, button: MouseButton::{button:?} }})"
                    ));
                    lines.push(format!(
                        "        .push(UiEvent::PointerUp {{ x: {ux:.1}, y: {uy:.1}, button: MouseButton::{ub:?} }})"
                    ));
                }
            }
            i += 2;
            continue;
        }

        match &rec.event {
            UiEvent::Scroll { dx, dy } => {
                lines.push(format!("        .scroll({dx:.1}, {dy:.1})"));
            }
            UiEvent::TextInput { text } => {
                lines.push(format!("        .type_text({text:?})"));
            }
            UiEvent::KeyDown { key, mods } => {
                // Skip matching KeyUp immediately after if present.
                let next_is_up = i + 1 < events.len()
                    && matches!(&events[i + 1].event, UiEvent::KeyUp { key: uk, .. } if uk == key);
                lines.push(format!(
                    "        .press_key({}, {})",
                    format_key_expr(key),
                    format_mods_expr(*mods)
                ));
                if next_is_up {
                    i += 2;
                    continue;
                }
            }
            UiEvent::Resized {
                width,
                height,
                scale_factor,
            } => {
                lines.push(format!(
                    "        .resize_event_scaled({width:.1}, {height:.1}, {scale_factor:.2})"
                ));
            }
            UiEvent::ThemeChanged(scheme) => {
                lines.push(format!("        .change_theme(ColorScheme::{scheme:?})"));
            }
            UiEvent::KeyUp { .. } | UiEvent::ModifiersChanged(_) => {}
            other => {
                lines.push(format!("        // Skipped raw event: {other:?}"));
            }
        }
        i += 1;
    }

    lines.push("        .build();".into());
    lines.push(String::new());
    lines.push("    let frame = harness.render_app(&mut app, &script);".into());
    lines.push("    assert!(frame.draw_ops > 0, \"expected non-empty rendered frame\");".into());
    lines.push("}".into());
    lines.join("\n")
}

fn format_key_expr(key: &Key) -> String {
    match key {
        Key::Named(n) => format!("NamedKey::{n:?}"),
        Key::Character(c) => format!("{c:?}"),
        Key::Unidentified(u) => format!("Key::Unidentified({u:?}.into())"),
    }
}

fn format_mods_expr(m: Modifiers) -> String {
    if m.none() {
        String::from("Modifiers::NONE")
    } else {
        format!(
            "Modifiers {{ ctrl: {}, shift: {}, alt: {}, logo: {} }}",
            m.ctrl, m.shift, m.alt, m.logo
        )
    }
}
