//! Optional isolated native WebView host (`tao` + `wry`) gated behind the `webview` feature.

use std::fmt;
use std::sync::Arc;

use crate::PlatformError;

/// Configuration for an isolated native WebView window.
#[derive(Clone)]
pub struct WebViewHostConfig {
    /// Window title.
    pub title: String,
    /// Initial URL loaded into the WebView (`https://`, loopback `http://`, or `about:blank`).
    pub url: String,
    /// Initial logical window width in pixels.
    pub width: u32,
    /// Initial logical window height in pixels.
    pub height: u32,
    /// Optional custom HTTP `User-Agent` string.
    pub user_agent: Option<String>,
    /// Enables browser developer tools when supported by the host WebView engine.
    pub devtools: bool,
    /// Optional IPC callback receiving messages sent from JS via `window.ipc.postMessage(...)`.
    pub ipc_handler: Option<Arc<dyn Fn(String) + Send + Sync>>,
}

impl Default for WebViewHostConfig {
    fn default() -> Self {
        Self {
            title: "Vellum WebView".into(),
            url: "about:blank".into(),
            width: 1024,
            height: 720,
            user_agent: None,
            devtools: false,
            ipc_handler: None,
        }
    }
}

impl fmt::Debug for WebViewHostConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WebViewHostConfig")
            .field("title", &self.title)
            .field("url", &self.url)
            .field("width", &self.width)
            .field("height", &self.height)
            .field("user_agent", &self.user_agent)
            .field("devtools", &self.devtools)
            .field(
                "ipc_handler",
                &self.ipc_handler.as_ref().map(|_| "<callback>"),
            )
            .finish()
    }
}

impl WebViewHostConfig {
    /// Creates a new [`WebViewHostConfig`] with `title` and `url`.
    pub fn new(title: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            url: url.into(),
            ..Self::default()
        }
    }

    /// Sets the initial logical window size.
    pub fn with_size(mut self, width: u32, height: u32) -> Self {
        self.width = width;
        self.height = height;
        self
    }

    /// Sets a custom HTTP `User-Agent` header.
    pub fn with_user_agent(mut self, user_agent: impl Into<String>) -> Self {
        self.user_agent = Some(user_agent.into());
        self
    }

    /// Enables or disables WebView developer tools.
    pub fn with_devtools(mut self, devtools: bool) -> Self {
        self.devtools = devtools;
        self
    }

    /// Installs an IPC callback invoked when the hosted page calls `window.ipc.postMessage(...)`.
    pub fn with_ipc_handler(mut self, handler: Arc<dyn Fn(String) + Send + Sync>) -> Self {
        self.ipc_handler = Some(handler);
        self
    }
}

/// Validates a URL before loading it into [`run_webview_host`].
///
/// Permits `https://`, loopback `http://localhost` / `http://127.0.0.1` / `http://[::1]`, and `about:blank`.
pub fn validate_webview_url(raw: &str) -> Result<String, PlatformError> {
    let clean = raw.trim();
    if clean.is_empty() || clean.len() > 8192 {
        return Err(PlatformError::InvalidInput(
            "webview URL must be between 1 and 8192 bytes".into(),
        ));
    }
    if clean.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(PlatformError::InvalidInput(
            "webview URL must not contain whitespace or control characters".into(),
        ));
    }
    if clean.eq_ignore_ascii_case("about:blank") {
        return Ok("about:blank".into());
    }
    let lower = clean.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("https://")
        && !rest.is_empty()
        && !rest.starts_with('/')
    {
        return Ok(clean.to_string());
    }
    if lower.starts_with("http://127.0.0.1")
        || lower.starts_with("http://localhost")
        || lower.starts_with("http://[::1]")
    {
        return Ok(clean.to_string());
    }
    Err(PlatformError::InvalidInput(
        "webview URL must use https://, loopback http://, or about:blank".into(),
    ))
}

/// Launches an isolated native WebView window and runs its event loop until the window closes.
///
/// Requires the `webview` Cargo feature on desktop platforms (`linux`, `windows`, `macos`).
pub fn run_webview_host(config: WebViewHostConfig) -> Result<(), PlatformError> {
    let safe_url = validate_webview_url(&config.url)?;
    let width = config.width.clamp(200, 4096);
    let height = config.height.clamp(200, 4096);

    #[cfg(all(
        feature = "webview",
        any(target_os = "linux", target_os = "windows", target_os = "macos")
    ))]
    {
        use tao::dpi::LogicalSize;
        use tao::event::{Event, WindowEvent};
        use tao::event_loop::{ControlFlow, EventLoop};
        use tao::platform::run_return::EventLoopExtRunReturn;
        use tao::window::WindowBuilder;
        use wry::WebViewBuilder;

        let mut event_loop = EventLoop::new();
        let window = WindowBuilder::new()
            .with_title(&config.title)
            .with_inner_size(LogicalSize::new(f64::from(width), f64::from(height)))
            .with_min_inner_size(LogicalSize::new(200.0, 200.0))
            .build(&event_loop)
            .map_err(|e| PlatformError::Backend(format!("webview window creation failed: {e}")))?;

        let mut builder = WebViewBuilder::new()
            .with_url(&safe_url)
            .with_devtools(config.devtools)
            .with_clipboard(true)
            .with_new_window_req_handler(|target| {
                let _ = crate::shell::open_url(&target);
                false
            });

        if let Some(ua) = config.user_agent.as_deref().filter(|s| !s.is_empty()) {
            builder = builder.with_user_agent(ua);
        }
        if let Some(ipc) = config.ipc_handler {
            builder = builder.with_ipc_handler(move |req| {
                ipc(req.body().clone());
            });
        }

        #[cfg(target_os = "linux")]
        let _webview = {
            use tao::platform::unix::WindowExtUnix;
            use wry::WebViewBuilderExtUnix;

            let vbox = window.default_vbox().ok_or_else(|| {
                PlatformError::Backend("GTK window missing default vbox container".into())
            })?;
            builder
                .build_gtk(vbox)
                .map_err(|e| PlatformError::Backend(format!("GTK webview build failed: {e}")))?
        };

        #[cfg(not(target_os = "linux"))]
        let _webview = builder
            .build(&window)
            .map_err(|e| PlatformError::Backend(format!("webview build failed: {e}")))?;

        let _exit_code = event_loop.run_return(move |event, _, control_flow| {
            *control_flow = ControlFlow::Wait;
            if let Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } = event
            {
                *control_flow = ControlFlow::Exit;
            }
        });
        Ok(())
    }

    #[cfg(not(all(
        feature = "webview",
        any(target_os = "linux", target_os = "windows", target_os = "macos")
    )))]
    {
        let _ = (safe_url, width, height, config);
        Err(PlatformError::Unsupported(
            "run_webview_host requires desktop target and `webview` feature",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webview_url_validation_accepts_https_loopback_and_blank() {
        assert_eq!(
            validate_webview_url("https://example.org/app").unwrap(),
            "https://example.org/app"
        );
        assert_eq!(
            validate_webview_url("http://127.0.0.1:3000/ui").unwrap(),
            "http://127.0.0.1:3000/ui"
        );
        assert_eq!(
            validate_webview_url("http://localhost:8080").unwrap(),
            "http://localhost:8080"
        );
        assert_eq!(
            validate_webview_url("about:blank").unwrap(),
            "about:blank"
        );
        assert!(validate_webview_url("http://example.org").is_err());
        assert!(validate_webview_url("file:///etc/passwd").is_err());
        assert!(validate_webview_url("javascript:alert(1)").is_err());
        assert!(validate_webview_url("https://example.org/a b").is_err());
        assert!(validate_webview_url("").is_err());
    }

    #[test]
    fn webview_config_builders_and_debug_format() {
        let cfg = WebViewHostConfig::new("Docs", "https://example.org")
            .with_size(1280, 800)
            .with_user_agent("Vellum/0.1")
            .with_devtools(true)
            .with_ipc_handler(Arc::new(|_| {}));
        assert_eq!(cfg.title, "Docs");
        assert_eq!(cfg.width, 1280);
        assert_eq!(cfg.height, 800);
        assert_eq!(cfg.user_agent.as_deref(), Some("Vellum/0.1"));
        assert!(cfg.devtools);
        let dbg = format!("{cfg:?}");
        assert!(dbg.contains("<callback>"));
    }

    #[test]
    fn run_webview_host_rejects_invalid_url_before_spawning_window() {
        let cfg = WebViewHostConfig::new("Bad", "javascript:void(0)");
        assert!(matches!(
            run_webview_host(cfg),
            Err(PlatformError::InvalidInput(_))
        ));
    }
}
