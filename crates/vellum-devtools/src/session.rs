//! Cross-platform, user-private session discovery and cryptographic token helpers
//! (100% safe Rust — works identically on Linux, macOS, and Windows).

use std::fs;
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::protocol::{SessionManifest, SessionSummary};

/// Environment variable overriding the DevTools discovery directory (useful in tests and sandboxes).
pub const DEVTOOLS_DIR_ENV: &str = "VELLUM_DEVTOOLS_DIR";

/// Returns the current UNIX timestamp in milliseconds.
pub fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Generates a 256-bit cryptographically random hex-encoded session token using OS CSPRNG.
pub fn generate_session_token() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes)
        .map_err(|e| format!("Failed reading OS randomness for DevTools token: {e}"))?;
    Ok(hex::encode(bytes))
}

/// Generates a compact human-legible unique session ID (e.g. `"tactical-hud-1842-a9f3"`).
pub fn generate_session_id(label: &str) -> String {
    let slug: String = label
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .take(3)
        .collect::<Vec<_>>()
        .join("-");
    let prefix = if slug.is_empty() {
        String::from("vellum")
    } else {
        slug
    };
    let mut rnd = [0u8; 3];
    let _ = getrandom::fill(&mut rnd);
    format!("{prefix}-{}-{}", std::process::id(), hex::encode(rnd))
}

/// Constant-time byte-slice comparison preventing timing side-channels on bearer token checks.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Resolves the user-private directory where Vellum DevTools session manifests live.
pub fn devtools_runtime_dir() -> PathBuf {
    if let Ok(override_dir) = std::env::var(DEVTOOLS_DIR_ENV) {
        let trimmed = override_dir.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    if let Some(rt) = dirs::runtime_dir() {
        return rt.join("vellum").join("devtools");
    }
    if let Some(cache) = dirs::cache_dir() {
        return cache.join("vellum").join("devtools");
    }
    std::env::temp_dir().join("vellum-devtools")
}

/// Ensures `dir` exists with owner-only permissions (`0o700` on Unix).
fn ensure_private_dir(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir)
        .map_err(|e| format!("Failed creating DevTools dir {}: {e}", dir.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
    }
    Ok(())
}

/// Returns the manifest file path for `session_id` inside `dir`, rejecting path separators.
pub fn manifest_path_in(dir: &Path, session_id: &str) -> Result<PathBuf, String> {
    if session_id.is_empty()
        || session_id.contains('/')
        || session_id.contains('\\')
        || session_id.contains("..")
    {
        return Err(format!("Invalid DevTools session_id '{session_id}'"));
    }
    Ok(dir.join(format!("{session_id}.json")))
}

/// Atomically writes `manifest` with owner-only permissions (`0o600` on Unix).
pub fn write_session_manifest(manifest: &SessionManifest) -> Result<PathBuf, String> {
    let dir = devtools_runtime_dir();
    write_session_manifest_in(&dir, manifest)
}

/// Atomically writes `manifest` into a specific directory (used by tests and default writer).
pub fn write_session_manifest_in(
    dir: &Path,
    manifest: &SessionManifest,
) -> Result<PathBuf, String> {
    ensure_private_dir(dir)?;
    let final_path = manifest_path_in(dir, &manifest.session_id)?;
    let tmp_path = dir.join(format!(".{}.tmp", manifest.session_id));
    let json = serde_json::to_string_pretty(manifest)
        .map_err(|e| format!("Failed serializing DevTools manifest: {e}"))?;

    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = fs::OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .mode(0o600)
            .open(&tmp_path)
            .map_err(|e| format!("Failed creating manifest temp file {}: {e}", tmp_path.display()))?;
        f.write_all(json.as_bytes())
            .map_err(|e| format!("Failed writing manifest temp file {}: {e}", tmp_path.display()))?;
        f.sync_all().ok();
    }
    #[cfg(not(unix))]
    {
        fs::write(&tmp_path, json.as_bytes())
            .map_err(|e| format!("Failed writing manifest temp file {}: {e}", tmp_path.display()))?;
    }

    fs::rename(&tmp_path, &final_path).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        format!("Failed publishing DevTools manifest {}: {e}", final_path.display())
    })?;
    Ok(final_path)
}

/// Removes the session manifest file quietly on shutdown.
pub fn remove_session_manifest(path: &Path) {
    let _ = fs::remove_file(path);
}

/// Reads all live session manifests in [`devtools_runtime_dir`], pruning dead/stale entries
/// whose loopback TCP port refuses connections.
pub fn discover_live_sessions() -> Vec<SessionManifest> {
    discover_live_sessions_in(&devtools_runtime_dir())
}

/// Reads all live session manifests in `dir`, pruning dead entries whose loopback port is unreachable.
pub fn discover_live_sessions_in(dir: &Path) -> Vec<SessionManifest> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut live = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(manifest) = serde_json::from_str::<SessionManifest>(&raw) else {
            continue;
        };
        let reachable = manifest
            .addr
            .parse::<SocketAddr>()
            .ok()
            .filter(|a| a.ip().is_loopback())
            .is_some_and(|addr| TcpStream::connect_timeout(&addr, Duration::from_millis(120)).is_ok());
        if reachable {
            live.push(manifest);
        } else {
            // Stale manifest left behind after a crash / SIGKILL: prune quietly.
            let _ = fs::remove_file(&path);
        }
    }
    live.sort_by(|a, b| {
        b.started_at_unix_ms
            .cmp(&a.started_at_unix_ms)
            .then_with(|| a.session_id.cmp(&b.session_id))
    });
    live
}

/// Convenience helper returning redaction-safe summaries of all live sessions.
pub fn discover_live_summaries() -> Vec<SessionSummary> {
    discover_live_sessions()
        .into_iter()
        .map(|m| m.to_summary())
        .collect()
}
