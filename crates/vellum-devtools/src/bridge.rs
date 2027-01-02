//! Hardened, 100% safe-Rust authenticated loopback TCP bridge server embedded in live
//! Vellum apps.
//!
//! Security invariants:
//! - Binds strictly to `127.0.0.1:0` (ephemeral port).
//! - Requires a 256-bit OS-random bearer token checked in constant time on every request.
//! - Rejects HTTP verb prefixes immediately (defense against browser CSRF / DNS rebinding).
//! - Enforces hard frame byte caps and socket read/write timeouts.
//! - Removes its discovery manifest automatically on clean `Drop`.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::protocol::{
    DevCommand, DevError, MAX_WIRE_LINE_BYTES, PROTOCOL_VERSION, SessionManifest, SessionSummary,
    WireRequest, WireResponse,
};
use crate::session::{
    constant_time_eq, devtools_runtime_dir, generate_session_id, generate_session_token,
    now_unix_ms, remove_session_manifest, write_session_manifest_in,
};

/// One-shot reply handle for an authenticated [`PendingDevRequest`].
pub struct DevResponder {
    reply_tx: SyncSender<WireResponse>,
}

impl DevResponder {
    /// Sends the response back to the waiting TCP client handler thread.
    pub fn respond(self, response: WireResponse) {
        let _ = self.reply_tx.send(response);
    }
}

/// Single authenticated command waiting to be executed on the UI thread.
pub struct PendingDevRequest {
    pub id: u64,
    pub command: DevCommand,
    reply_tx: SyncSender<WireResponse>,
}

impl PendingDevRequest {
    /// Splits this request into `(id, command, responder)` so `command` can be moved cleanly.
    pub fn into_parts(self) -> (u64, DevCommand, DevResponder) {
        (
            self.id,
            self.command,
            DevResponder {
                reply_tx: self.reply_tx,
            },
        )
    }

    /// Sends the response back to the waiting TCP client handler thread.
    pub fn respond(self, response: WireResponse) {
        let _ = self.reply_tx.send(response);
    }
}

/// Live authenticated loopback bridge hosted by `vellum-app` (or any custom Vellum host).
pub struct DevtoolsBridge {
    manifest: SessionManifest,
    manifest_path: PathBuf,
    queue: Arc<Mutex<VecDeque<PendingDevRequest>>>,
    shutdown: Arc<AtomicBool>,
    listener_addr: SocketAddr,
    thread: Option<JoinHandle<()>>,
}

impl DevtoolsBridge {
    /// Starts a hardened loopback bridge on `127.0.0.1:0`, writes its owner-only discovery
    /// manifest into [`devtools_runtime_dir`], and calls `wake_cb` whenever a request arrives.
    pub fn start(
        app_title: impl Into<String>,
        session_name_hint: Option<String>,
        wake_cb: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<Self, String> {
        Self::start_in_dir(app_title, session_name_hint, wake_cb, devtools_runtime_dir())
    }

    /// Starts a bridge writing its discovery manifest into an explicit `manifest_dir`
    /// (ideal for isolated tests).
    pub fn start_in_dir(
        app_title: impl Into<String>,
        session_name_hint: Option<String>,
        wake_cb: Arc<dyn Fn() + Send + Sync>,
        manifest_dir: PathBuf,
    ) -> Result<Self, String> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .map_err(|e| format!("Failed binding Vellum DevTools loopback socket: {e}"))?;
        let listener_addr = listener
            .local_addr()
            .map_err(|e| format!("Failed reading DevTools local address: {e}"))?;
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("Failed setting nonblocking on DevTools listener: {e}"))?;

        let app_title = app_title.into();
        let token = generate_session_token()?;
        let session_id = session_name_hint
            .as_deref()
            .map(generate_session_id)
            .unwrap_or_else(|| generate_session_id(&app_title));
        let workspace_hint = std::env::current_dir()
            .ok()
            .map(|p| p.display().to_string());

        let manifest = SessionManifest {
            session_id,
            pid: std::process::id(),
            app_title,
            addr: listener_addr.to_string(),
            token: token.clone(),
            protocol_version: PROTOCOL_VERSION,
            started_at_unix_ms: now_unix_ms(),
            workspace_hint,
            capabilities: vec![
                "inspect".into(),
                "screenshot".into(),
                "annotate_som".into(),
                "pick_xray".into(),
                "act_diff".into(),
                "audit".into(),
                "theme_live".into(),
                "highlights".into(),
                "human_pins".into(),
                "viewport_matrix".into(),
                "record_test".into(),
                "telemetry".into(),
                "app_commands".into(),
            ],
        };
        let manifest_path = write_session_manifest_in(&manifest_dir, &manifest)?;

        let queue = Arc::new(Mutex::new(VecDeque::new()));
        let shutdown = Arc::new(AtomicBool::new(false));

        let q_clone = Arc::clone(&queue);
        let shut_clone = Arc::clone(&shutdown);
        let token_bytes = Arc::new(token.into_bytes());

        let handle = thread::Builder::new()
            .name("vellum-devtools-bridge".into())
            .spawn(move || {
                accept_loop(listener, q_clone, shut_clone, token_bytes, wake_cb);
            })
            .map_err(|e| {
                remove_session_manifest(&manifest_path);
                format!("Failed spawning Vellum DevTools listener thread: {e}")
            })?;

        Ok(Self {
            manifest,
            manifest_path,
            queue,
            shutdown,
            listener_addr,
            thread: Some(handle),
        })
    }

    /// Returns a redaction-safe public summary (omits bearer token).
    pub fn summary(&self) -> SessionSummary {
        self.manifest.to_summary()
    }

    /// Returns the full manifest (including token — for local tests or explicit owner tooling).
    pub fn manifest(&self) -> &SessionManifest {
        &self.manifest
    }

    /// Returns the bound loopback socket address (`127.0.0.1:<port>`).
    pub fn addr(&self) -> SocketAddr {
        self.listener_addr
    }

    /// Returns `true` if at least one authenticated request is queued for the UI thread.
    pub fn has_pending(&self) -> bool {
        self.queue.lock().map(|q| !q.is_empty()).unwrap_or(false)
    }

    /// Drains all queued requests for execution on the UI thread.
    pub fn drain_pending(&self) -> Vec<PendingDevRequest> {
        self.queue
            .lock()
            .map(|mut q| q.drain(..).collect())
            .unwrap_or_default()
    }
}

impl Drop for DevtoolsBridge {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
        // Poke listener to unblock promptly if needed.
        let _ = TcpStream::connect_timeout(&self.listener_addr, Duration::from_millis(50));
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
        remove_session_manifest(&self.manifest_path);
    }
}

fn accept_loop(
    listener: TcpListener,
    queue: Arc<Mutex<VecDeque<PendingDevRequest>>>,
    shutdown: Arc<AtomicBool>,
    expected_token: Arc<Vec<u8>>,
    wake_cb: Arc<dyn Fn() + Send + Sync>,
) {
    while !shutdown.load(Ordering::Acquire) {
        match listener.accept() {
            Ok((stream, peer)) => {
                if shutdown.load(Ordering::Acquire) {
                    break;
                }
                if !peer.ip().is_loopback() {
                    continue;
                }
                let q = Arc::clone(&queue);
                let tok = Arc::clone(&expected_token);
                let wake = Arc::clone(&wake_cb);
                let shut = Arc::clone(&shutdown);
                let _ = thread::Builder::new()
                    .name("vellum-devtools-conn".into())
                    .spawn(move || handle_connection(stream, q, tok, wake, shut));
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(12));
            }
            Err(_) => {
                thread::sleep(Duration::from_millis(25));
            }
        }
    }
}

fn looks_like_http_request(line: &str) -> bool {
    const HTTP_VERBS: &[&str] = &[
        "GET ", "POST ", "PUT ", "DELETE ", "PATCH ", "OPTIONS ", "HEAD ", "CONNECT ", "TRACE ",
    ];
    HTTP_VERBS.iter().any(|v| line.starts_with(v))
}

fn handle_connection(
    stream: TcpStream,
    queue: Arc<Mutex<VecDeque<PendingDevRequest>>>,
    expected_token: Arc<Vec<u8>>,
    wake_cb: Arc<dyn Fn() + Send + Sync>,
    shutdown: Arc<AtomicBool>,
) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(15)));

    let Ok(mut writer) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(stream);

    while !shutdown.load(Ordering::Acquire) {
        let mut line = String::new();
        let read_res = read_bounded_line(&mut reader, &mut line, MAX_WIRE_LINE_BYTES);
        match read_res {
            Ok(0) => break, // clean EOF
            Ok(_) => {}
            Err(_) => break,
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        // Anti-CSRF / anti-DNS-rebinding defense: drop immediately on HTTP verbs.
        if looks_like_http_request(trimmed) {
            break;
        }

        let req: WireRequest = match serde_json::from_str(trimmed) {
            Ok(r) => r,
            Err(e) => {
                let resp = WireResponse::err(
                    0,
                    DevError::invalid_argument(
                        format!("Malformed DevTools JSON request: {e}"),
                        Some("Send newline-delimited JSON matching WireRequest.".into()),
                    ),
                );
                if write_response(&mut writer, &resp).is_err() {
                    break;
                }
                continue;
            }
        };

        if !constant_time_eq(req.token.as_bytes(), &expected_token) {
            let resp = WireResponse::err(req.id, DevError::unauthorized());
            let _ = write_response(&mut writer, &resp);
            break;
        }

        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        let pending = PendingDevRequest {
            id: req.id,
            command: req.command,
            reply_tx,
        };
        if let Ok(mut guard) = queue.lock() {
            guard.push_back(pending);
        } else {
            let resp = WireResponse::err(req.id, DevError::internal("DevTools queue poisoned"));
            let _ = write_response(&mut writer, &resp);
            break;
        }
        wake_cb();

        let response = match reply_rx.recv_timeout(Duration::from_secs(15)) {
            Ok(resp) => resp,
            Err(_) => WireResponse::err(
                req.id,
                DevError::unavailable(
                    "Timed out waiting for Vellum UI thread to process DevTools command",
                    Some("Ensure the Vellum window event loop is running and not deadlocked.".into()),
                ),
            ),
        };
        if write_response(&mut writer, &response).is_err() {
            break;
        }
    }
}

/// Reads a single `\n`-terminated UTF-8 line capped at `max_bytes`.
pub(crate) fn read_bounded_line<R: BufRead>(
    reader: &mut R,
    out: &mut String,
    max_bytes: usize,
) -> std::io::Result<usize> {
    let mut limited = reader.take((max_bytes as u64).saturating_add(1));
    let n = limited.read_line(out)?;
    if n > max_bytes {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "wire message exceeds maximum byte limit",
        ));
    }
    Ok(n)
}

fn write_response(writer: &mut TcpStream, resp: &WireResponse) -> std::io::Result<()> {
    let mut encoded = serde_json::to_vec(resp).map_err(std::io::Error::other)?;
    encoded.push(b'\n');
    writer.write_all(&encoded)?;
    writer.flush()
}
