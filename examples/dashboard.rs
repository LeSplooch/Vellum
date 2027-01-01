//! Vellum light-mode responsive analytics dashboard showcase (`Daylight Paper`)
//! with FX radial gauges, resizable split pane, and a 10,000-row sortable/filterable
//! virtualized telemetry table.
//!
//! Run with:
//! `cargo run -p vellum --example dashboard`

use vellum::prelude::*;
use vellum::showcase::DashboardApp;

fn main() -> Result<(), AppError> {
    run_desktop(DashboardApp::default_config(), DashboardApp::new())
}
