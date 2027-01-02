//! Unified session manager routing DevTools commands across:
//! 1. Live authenticated native Vellum apps (`VELLUM_DEVTOOLS=1`)
//! 2. Instant built-in headless GPU showcase sandboxes (`gallery`, `dashboard`, `studio_mixer`)
//! 3. Supervised `cargo run` app launches (with stripped safe env allowlist & automatic cleanup)
//! 4. In-memory named pixel baselines for `vellum_diff` visual regression heatmaps.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use base64::Engine as _;
use vellum::prelude::*;
use vellum::showcase::{DashboardApp, GalleryApp, StudioMixerApp};
use vellum_devtools::{
    DevCommand, DevResult, DevtoolsClient, PixelDiffSummary, SessionManifest, SessionSummary,
    compare_rgba_and_encode, discover_live_sessions, generate_session_id,
};

/// Curated cross-platform environment allowlist forwarded to supervised `cargo run` launches
/// (prevents leaking unrelated cloud tokens or personal credentials into child processes).
const SAFE_ENV_ALLOWLIST: &[&str] = &[
    "PATH",
    "HOME",
    "USER",
    "USERNAME",
    "USERPROFILE",
    "DISPLAY",
    "WAYLAND_DISPLAY",
    "XDG_RUNTIME_DIR",
    "XDG_SESSION_TYPE",
    "XDG_CONFIG_HOME",
    "XDG_CACHE_HOME",
    "CARGO_HOME",
    "RUSTUP_HOME",
    "CARGO_TARGET_DIR",
    "WGPU_BACKEND",
    "RUST_LOG",
    "RUST_BACKTRACE",
    "LANG",
    "LC_ALL",
    "TMPDIR",
    "TEMP",
    "TMP",
    "SYSTEMROOT",
    "SYSTEMDRIVE",
    "APPDATA",
    "LOCALAPPDATA",
    "VELLUM_DEVTOOLS_DIR",
];

enum SandboxApp {
    Gallery(Box<HeadlessRunner<GalleryApp>>),
    Dashboard(Box<HeadlessRunner<DashboardApp>>),
    StudioMixer(Box<HeadlessRunner<StudioMixerApp>>),
}

impl SandboxApp {
    fn handle(&mut self, cmd: DevCommand) -> Result<DevResult, String> {
        let res = match self {
            Self::Gallery(r) => r.handle_devtools_command(cmd),
            Self::Dashboard(r) => r.handle_devtools_command(cmd),
            Self::StudioMixer(r) => r.handle_devtools_command(cmd),
        };
        res.map_err(|e| e.to_string())
    }
}

struct SandboxEntry {
    summary: SessionSummary,
    runner: SandboxApp,
}

struct LaunchedChild {
    session_id: String,
    target: String,
    child: Child,
}

/// Stored decoded RGBA8 baseline used by `vellum_diff`.
#[derive(Debug, Clone)]
pub struct StoredBaseline {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Central stateful manager backing both the MCP server and CLI commands.
pub struct SessionManager {
    sandboxes: HashMap<String, SandboxEntry>,
    default_sandbox_id: Option<String>,
    launched: HashMap<String, LaunchedChild>,
    baselines: HashMap<String, StoredBaseline>,
}

impl Default for SessionManager {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionManager {
    pub fn new() -> Self {
        Self {
            sandboxes: HashMap::new(),
            default_sandbox_id: None,
            launched: HashMap::new(),
            baselines: HashMap::new(),
        }
    }

    /// Lists all reachable live Vellum apps AND active in-process headless sandboxes.
    pub fn list_sessions(&mut self) -> Vec<SessionSummary> {
        self.reap_exited_children();
        let mut out: Vec<SessionSummary> = discover_live_sessions()
            .into_iter()
            .map(|m| m.to_summary())
            .collect();
        for sb in self.sandboxes.values() {
            out.push(sb.summary.clone());
        }
        out
    }

    /// Starts an instant offscreen GPU headless showcase sandbox (`gallery`, `dashboard`, or
    /// `studio_mixer`) at optional `(width, height)` and sets it as the default active session.
    pub fn start_sandbox(
        &mut self,
        showcase: &str,
        width: Option<f32>,
        height: Option<f32>,
    ) -> Result<SessionSummary, String> {
        let w = width.unwrap_or(1280.0).clamp(240.0, 3840.0);
        let h = height.unwrap_or(800.0).clamp(240.0, 2160.0);
        let norm = showcase.trim().to_ascii_lowercase().replace('-', "_");
        let (title, runner) = match norm.as_str() {
            "gallery" | "" => {
                let cfg = AppConfig::new("Vellum Sandbox — Gallery")
                    .with_initial_size(Size::new(w, h))
                    .with_atlas_size(1024);
                let mut r = HeadlessRunner::new(cfg, GalleryApp::new(), WakeProxy::noop())
                    .map_err(|e| e.to_string())?;
                let _ = r.step_frame(WindowId::PRIMARY, 0.016, Instant::now(), false);
                ("Vellum Sandbox — Gallery".to_string(), SandboxApp::Gallery(Box::new(r)))
            }
            "dashboard" => {
                let cfg = AppConfig::new("Vellum Sandbox — Dashboard")
                    .with_initial_size(Size::new(w, h))
                    .with_atlas_size(1024);
                let mut r = HeadlessRunner::new(cfg, DashboardApp::new(), WakeProxy::noop())
                    .map_err(|e| e.to_string())?;
                let _ = r.step_frame(WindowId::PRIMARY, 0.016, Instant::now(), false);
                ("Vellum Sandbox — Dashboard".to_string(), SandboxApp::Dashboard(Box::new(r)))
            }
            "studio_mixer" | "mixer" | "studio" => {
                let cfg = AppConfig::new("Vellum Sandbox — Studio Mixer")
                    .with_initial_size(Size::new(w, h))
                    .with_atlas_size(1024);
                let mut r = HeadlessRunner::new(cfg, StudioMixerApp::new(), WakeProxy::noop())
                    .map_err(|e| e.to_string())?;
                let _ = r.step_frame(WindowId::PRIMARY, 0.016, Instant::now(), false);
                (
                    "Vellum Sandbox — Studio Mixer".to_string(),
                    SandboxApp::StudioMixer(Box::new(r)),
                )
            }
            other => {
                return Err(format!(
                    "Unknown showcase '{other}'. Valid built-in sandboxes: gallery, dashboard, studio_mixer"
                ));
            }
        };

        let session_id = generate_session_id(&format!("sandbox-{norm}"));
        let summary = SessionSummary {
            session_id: session_id.clone(),
            pid: std::process::id(),
            app_title: title,
            addr: "in-process-headless".into(),
            protocol_version: vellum_devtools::PROTOCOL_VERSION,
            started_at_unix_ms: vellum_devtools::session::now_unix_ms(),
            workspace_hint: std::env::current_dir().ok().map(|p| p.display().to_string()),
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
        };
        self.sandboxes.insert(
            session_id.clone(),
            SandboxEntry {
                summary: summary.clone(),
                runner,
            },
        );
        self.default_sandbox_id = Some(session_id);
        Ok(summary)
    }

    /// Stops and drops a running in-process headless sandbox.
    pub fn stop_sandbox(&mut self, session_id: &str) -> Result<bool, String> {
        let removed = self.sandboxes.remove(session_id).is_some();
        if self.default_sandbox_id.as_deref() == Some(session_id) {
            self.default_sandbox_id = self.sandboxes.keys().next().cloned();
        }
        Ok(removed)
    }

    /// Launches a Vellum Cargo example or binary under a stripped safe environment with
    /// `VELLUM_DEVTOOLS=1` and waits for its authenticated loopback bridge to register.
    pub fn launch_cargo_app(
        &mut self,
        target: &str,
        package: Option<&str>,
        working_dir: Option<&str>,
        extra_args: &[String],
        wait_secs: u64,
    ) -> Result<SessionSummary, String> {
        let cwd: PathBuf = match working_dir {
            Some(dir) if !dir.trim().is_empty() => std::fs::canonicalize(dir)
                .map_err(|e| format!("Invalid working_dir '{dir}': {e}"))?,
            _ => std::env::current_dir().map_err(|e| format!("Cannot read cwd: {e}"))?,
        };
        if !cwd.join("Cargo.toml").exists() {
            return Err(format!(
                "No Cargo.toml found in '{}'. Pass working_dir pointing to a Cargo workspace/crate.",
                cwd.display()
            ));
        }

        let (flag, target_name) = if let Some(ex) = target.strip_prefix("example:") {
            ("--example", ex.trim())
        } else if let Some(bin) = target.strip_prefix("bin:") {
            ("--bin", bin.trim())
        } else {
            ("--example", target.trim())
        };
        if target_name.is_empty()
            || !target_name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return Err(format!(
                "Invalid cargo target '{target}'. Use 'example:<name>' or 'bin:<name>' with alphanumeric/underscore/hyphen characters."
            ));
        }

        let session_hint = format!("launch-{target_name}");
        let mut cmd = Command::new("cargo");
        cmd.current_dir(&cwd);
        cmd.env_clear();
        for key in SAFE_ENV_ALLOWLIST {
            if let Ok(val) = std::env::var(key) {
                cmd.env(key, val);
            }
        }
        cmd.env("VELLUM_DEVTOOLS", "1");
        cmd.env("VELLUM_DEVTOOLS_SESSION", &session_hint);
        cmd.arg("run");
        if let Some(pkg) = package.filter(|p| !p.trim().is_empty()) {
            cmd.arg("-p").arg(pkg.trim());
        }
        cmd.arg(flag).arg(target_name);
        if !extra_args.is_empty() {
            cmd.arg("--");
            for a in extra_args {
                cmd.arg(a);
            }
        }
        cmd.stdin(Stdio::null());
        cmd.stdout(Stdio::null());
        cmd.stderr(Stdio::null());

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Failed spawning `cargo run {flag} {target_name}`: {e}"))?;

        let deadline = Instant::now() + Duration::from_secs(wait_secs.clamp(5, 120));
        let prefix = format!("{}-", session_hint.to_ascii_lowercase());
        let mut discovered: Option<SessionManifest> = None;

        while Instant::now() < deadline {
            if let Ok(Some(status)) = child.try_wait() {
                return Err(format!(
                    "Launched app `{flag} {target_name}` exited early with status {status}. \
                     Verify it compiles (`cargo build {flag} {target_name}`) and has display/GPU access."
                ));
            }
            let sessions = discover_live_sessions();
            if let Some(found) = sessions
                .into_iter()
                .find(|s| s.session_id.starts_with(&prefix))
            {
                discovered = Some(found);
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }

        let Some(manifest) = discovered else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!(
                "Timed out waiting {wait_secs}s for `{flag} {target_name}` to register a Vellum DevTools session."
            ));
        };

        let summary = manifest.to_summary();
        self.launched.insert(
            summary.session_id.clone(),
            LaunchedChild {
                session_id: summary.session_id.clone(),
                target: target.to_string(),
                child,
            },
        );
        Ok(summary)
    }

    /// Stops a previously launched child app cleanly.
    pub fn stop_launched(&mut self, session_id: &str) -> Result<bool, String> {
        if let Some(mut entry) = self.launched.remove(session_id) {
            let _ = entry.child.kill();
            let _ = entry.child.wait();
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Sends a [`DevCommand`] to the targeted session (or the best active default session).
    pub fn execute(
        &mut self,
        session_id: Option<&str>,
        cmd: DevCommand,
    ) -> Result<(String, DevResult), String> {
        self.reap_exited_children();

        // 1. Explicit session ID lookup: check sandboxes first, then live discovered manifests.
        if let Some(id) = session_id.filter(|s| !s.trim().is_empty()) {
            if let Some(sb) = self.sandboxes.get_mut(id) {
                let res = sb.runner.handle(cmd)?;
                return Ok((id.to_string(), res));
            }
            let live = discover_live_sessions();
            if let Some(manifest) = live.iter().find(|m| {
                m.session_id == id
                    || m.session_id.contains(id)
                    || m.app_title.eq_ignore_ascii_case(id)
            }) {
                let client = DevtoolsClient::from_manifest(manifest).map_err(|e| e.to_string())?;
                let res = client.send(cmd).map_err(|e| e.to_string())?;
                return Ok((manifest.session_id.clone(), res));
            }
            let known: Vec<String> = live
                .iter()
                .map(|m| m.session_id.clone())
                .chain(self.sandboxes.keys().cloned())
                .collect();
            return Err(format!(
                "No Vellum session matching '{id}'. Active sessions: {known:?}. \
                 Call vellum_sessions(action='list') or start a sandbox/launch an app first."
            ));
        }

        // 2. Auto-select: prefer the newest live native app if one is running, else default sandbox.
        let live = discover_live_sessions();
        if let Some(manifest) = live.first() {
            let client = DevtoolsClient::from_manifest(manifest).map_err(|e| e.to_string())?;
            let res = client.send(cmd).map_err(|e| e.to_string())?;
            return Ok((manifest.session_id.clone(), res));
        }
        if let Some(sb_id) = self.default_sandbox_id.clone()
            && let Some(sb) = self.sandboxes.get_mut(&sb_id)
        {
            let res = sb.runner.handle(cmd)?;
            return Ok((sb_id, res));
        }

        Err(
            "No active Vellum session found. Launch any Vellum app with VELLUM_DEVTOOLS=1, \
             or call vellum_sessions(action='start_sandbox', showcase='gallery'|'dashboard'|'studio_mixer'), \
             or call vellum_sessions(action='launch', target='example:tactical_hud')."
                .into(),
        )
    }

    /// Captures the current screen and stores it as a named RGBA8 baseline for [`Self::compare_baseline`].
    pub fn save_baseline(
        &mut self,
        session_id: Option<&str>,
        name: &str,
    ) -> Result<(String, u32, u32), String> {
        let key = sanitize_baseline_name(name)?;
        let (sid, res) = self.execute(
            session_id,
            DevCommand::Screenshot {
                annotate: false,
                region: None,
                max_dim: None,
            },
        )?;
        let DevResult::Screenshot(shot) = res else {
            return Err("Unexpected response when capturing baseline screenshot".into());
        };
        let (w, h, rgba) = decode_png_base64(&shot.png_base64)?;
        self.baselines
            .insert(key, StoredBaseline { width: w, height: h, rgba });
        Ok((sid, w, h))
    }

    /// Compares the current frame against a saved named baseline and produces a visual diff heatmap.
    pub fn compare_baseline(
        &mut self,
        session_id: Option<&str>,
        name: &str,
        channel_tolerance: u8,
        max_mismatched_ratio: f64,
    ) -> Result<(String, PixelDiffSummary), String> {
        let key = sanitize_baseline_name(name)?;
        let baseline = self.baselines.get(&key).cloned().ok_or_else(|| {
            let names: Vec<&String> = self.baselines.keys().collect();
            format!(
                "No saved baseline named '{key}'. Saved baselines: {names:?}. \
                 Call vellum_diff(action='save', name='{key}') first."
            )
        })?;
        let (sid, res) = self.execute(
            session_id,
            DevCommand::Screenshot {
                annotate: false,
                region: None,
                max_dim: None,
            },
        )?;
        let DevResult::Screenshot(shot) = res else {
            return Err("Unexpected response when capturing comparison screenshot".into());
        };
        let (w, h, actual_rgba) = decode_png_base64(&shot.png_base64)?;
        if w != baseline.width || h != baseline.height {
            return Err(format!(
                "Viewport dimension mismatch vs baseline '{key}': baseline is {}x{}, current frame is {}x{}.",
                baseline.width, baseline.height, w, h
            ));
        }

        let cmp = compare_rgba_and_encode(w, h, &baseline.rgba, &actual_rgba, channel_tolerance)?;
        let passed = if max_mismatched_ratio <= 0.0 {
            cmp.mismatched_pixels == 0
        } else {
            cmp.mismatch_ratio <= max_mismatched_ratio
        };
        Ok((
            sid,
            PixelDiffSummary {
                baseline_name: key,
                width: cmp.width,
                height: cmp.height,
                total_pixels: cmp.total_pixels,
                mismatched_pixels: cmp.mismatched_pixels,
                mismatch_ratio: cmp.mismatch_ratio,
                max_channel_delta: cmp.max_channel_delta,
                mean_abs_error: cmp.mean_abs_error,
                psnr_db: cmp.psnr_db,
                passed,
                diff_png_base64: Some(cmp.diff_png_base64),
            },
        ))
    }

    pub fn baseline_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.baselines.keys().cloned().collect();
        names.sort();
        names
    }

    /// Writes base64-encoded PNG bytes safely to `save_path`.
    pub fn write_png_base64(path: &Path, png_b64: &str) -> Result<PathBuf, String> {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(png_b64)
            .map_err(|e| format!("Invalid PNG base64: {e}"))?;
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed creating directory {}: {e}", parent.display()))?;
        }
        std::fs::write(path, &bytes)
            .map_err(|e| format!("Failed writing PNG {}: {e}", path.display()))?;
        Ok(path.to_path_buf())
    }

    fn reap_exited_children(&mut self) {
        self.launched.retain(|_, entry| {
            let _ = (&entry.session_id, &entry.target);
            matches!(entry.child.try_wait(), Ok(None))
        });
    }
}

impl Drop for SessionManager {
    fn drop(&mut self) {
        for (_, mut entry) in self.launched.drain() {
            let _ = entry.child.kill();
            let _ = entry.child.wait();
        }
    }
}

fn sanitize_baseline_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return Err("Baseline name must be 1..=64 characters.".into());
    }
    Ok(trimmed.to_string())
}

fn decode_png_base64(b64: &str) -> Result<(u32, u32, Vec<u8>), String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|e| format!("Failed decoding PNG base64: {e}"))?;
    let img = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
        .map_err(|e| format!("Failed decoding PNG image: {e}"))?
        .to_rgba8();
    Ok((img.width(), img.height(), img.into_raw()))
}
