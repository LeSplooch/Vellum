//! 100% safe-Rust cross-platform authenticated TCP client for speaking to live
//! Vellum DevTools bridges.

use std::fmt;
use std::io::{BufReader, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use crate::bridge::read_bounded_line;
use crate::protocol::{
    DevCommand, DevError, DevResult, MAX_WIRE_LINE_BYTES, SessionManifest, WireRequest,
    WireResponse,
};

static NEXT_REQ_ID: AtomicU64 = AtomicU64::new(1);

/// Error returned by [`DevtoolsClient`].
#[derive(Debug)]
pub enum DevtoolsClientError {
    Io(String),
    Protocol(String),
    Remote(DevError),
}

impl fmt::Display for DevtoolsClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(m) => write!(f, "DevTools transport error: {m}"),
            Self::Protocol(m) => write!(f, "DevTools protocol error: {m}"),
            Self::Remote(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for DevtoolsClientError {}

/// Synchronous, cross-platform authenticated client for a single live Vellum DevTools session.
pub struct DevtoolsClient {
    addr: SocketAddr,
    token: String,
    timeout: Duration,
}

impl DevtoolsClient {
    /// Creates a client bound to a discovered [`SessionManifest`].
    pub fn from_manifest(manifest: &SessionManifest) -> Result<Self, DevtoolsClientError> {
        let addr: SocketAddr = manifest.addr.parse().map_err(|e| {
            DevtoolsClientError::Protocol(format!("Invalid session address '{}': {e}", manifest.addr))
        })?;
        if !addr.ip().is_loopback() {
            return Err(DevtoolsClientError::Protocol(format!(
                "Refusing to connect to non-loopback DevTools address {addr}"
            )));
        }
        Ok(Self {
            addr,
            token: manifest.token.clone(),
            timeout: Duration::from_secs(20),
        })
    }

    /// Overrides the per-request read/write timeout.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Sends one authenticated [`DevCommand`] and returns its decoded [`DevResult`].
    pub fn send(&self, command: DevCommand) -> Result<DevResult, DevtoolsClientError> {
        let mut stream = TcpStream::connect_timeout(&self.addr, Duration::from_secs(3))
            .map_err(|e| DevtoolsClientError::Io(format!("Connect to {} failed: {e}", self.addr)))?;
        let _ = stream.set_read_timeout(Some(self.timeout));
        let _ = stream.set_write_timeout(Some(self.timeout));

        let id = NEXT_REQ_ID.fetch_add(1, Ordering::Relaxed);
        let req = WireRequest {
            id,
            token: self.token.clone(),
            command,
        };
        let mut payload = serde_json::to_vec(&req)
            .map_err(|e| DevtoolsClientError::Protocol(format!("Failed serializing request: {e}")))?;
        payload.push(b'\n');
        stream
            .write_all(&payload)
            .map_err(|e| DevtoolsClientError::Io(format!("Write failed: {e}")))?;
        stream
            .flush()
            .map_err(|e| DevtoolsClientError::Io(format!("Flush failed: {e}")))?;

        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        let n = read_bounded_line(&mut reader, &mut line, MAX_WIRE_LINE_BYTES)
            .map_err(|e| DevtoolsClientError::Io(format!("Read failed: {e}")))?;
        if n == 0 {
            return Err(DevtoolsClientError::Io(
                "Connection closed before response arrived".into(),
            ));
        }

        let resp: WireResponse = serde_json::from_str(line.trim()).map_err(|e| {
            DevtoolsClientError::Protocol(format!("Malformed response JSON: {e}"))
        })?;
        if resp.id != id && resp.id != 0 {
            return Err(DevtoolsClientError::Protocol(format!(
                "Response ID mismatch: expected {id}, got {}",
                resp.id
            )));
        }
        if resp.ok {
            resp.result.ok_or_else(|| {
                DevtoolsClientError::Protocol("Response marked ok=true without result payload".into())
            })
        } else {
            Err(DevtoolsClientError::Remote(resp.error.unwrap_or_else(|| {
                DevError::internal("Remote session returned error without detail")
            })))
        }
    }
}
