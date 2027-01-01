//! Cross-platform OS notifications (`notify-rust` on desktop, native bridges on mobile).

use std::path::PathBuf;

use crate::PlatformError;

/// Parameters for posting a native operating system notification.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct NotificationRequest {
    /// Optional logical notification identifier (used to replace an existing notification).
    pub id: Option<String>,
    /// Notification title / summary.
    pub title: String,
    /// Notification body text.
    pub body: String,
    /// Optional application display name shown by the notification daemon.
    pub app_name: Option<String>,
    /// Optional path to an icon image file.
    pub icon_path: Option<PathBuf>,
    /// Optional grouping tag used by [`clear_notifications`].
    pub tag: Option<String>,
    /// When `true`, requests silent delivery with no OS alert sound.
    pub silent: bool,
}

impl NotificationRequest {
    /// Creates a new notification request with `title` and `body`.
    pub fn new(title: impl Into<String>, body: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            body: body.into(),
            ..Self::default()
        }
    }

    /// Sets the logical notification identifier.
    pub fn with_id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// Sets the application display name.
    pub fn with_app_name(mut self, app_name: impl Into<String>) -> Self {
        self.app_name = Some(app_name.into());
        self
    }

    /// Sets the notification icon path.
    pub fn with_icon_path(mut self, icon_path: impl Into<PathBuf>) -> Self {
        self.icon_path = Some(icon_path.into());
        self
    }

    /// Sets the grouping tag used for selective clearing.
    pub fn with_tag(mut self, tag: impl Into<String>) -> Self {
        self.tag = Some(tag.into());
        self
    }

    /// Configures whether the notification should be delivered silently.
    pub fn with_silent(mut self, silent: bool) -> Self {
        self.silent = silent;
        self
    }

    /// Validates that at least `title` or `body` contains non-whitespace content.
    pub fn validate(&self) -> Result<(), PlatformError> {
        if self.title.trim().is_empty() && self.body.trim().is_empty() {
            return Err(PlatformError::InvalidInput(
                "notification requires a non-empty title or body".into(),
            ));
        }
        Ok(())
    }
}

/// Computes a stable positive 32-bit FNV-1a notification ID from an arbitrary string key.
pub fn stable_notification_id(key: &str) -> u32 {
    let mut hash: u32 = 0x811C_9DC5;
    for &b in key.as_bytes() {
        hash ^= u32::from(b);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    (hash & 0x7FFF_FFFF).max(1)
}

#[cfg(all(feature = "notifications", target_os = "linux"))]
mod linux_handles {
    use std::sync::{Mutex, OnceLock};

    struct TrackedNotification {
        tag: Option<String>,
        handle: notify_rust::NotificationHandle,
    }

    fn store() -> &'static Mutex<Vec<TrackedNotification>> {
        static STORE: OnceLock<Mutex<Vec<TrackedNotification>>> = OnceLock::new();
        STORE.get_or_init(|| Mutex::new(Vec::new()))
    }

    pub fn track(tag: Option<String>, handle: notify_rust::NotificationHandle) {
        if let Ok(mut guard) = store().lock() {
            if guard.len() >= 128 {
                let overflow = guard.len() - 127;
                guard.drain(0..overflow);
            }
            guard.push(TrackedNotification { tag, handle });
        }
    }

    pub fn clear(tag: Option<&str>) {
        let to_close: Vec<notify_rust::NotificationHandle> = {
            let Ok(mut guard) = store().lock() else {
                return;
            };
            match tag {
                None => guard.drain(..).map(|t| t.handle).collect(),
                Some(wanted) => {
                    let mut closed = Vec::new();
                    let mut keep = Vec::with_capacity(guard.len());
                    for entry in guard.drain(..) {
                        if entry.tag.as_deref() == Some(wanted) {
                            closed.push(entry.handle);
                        } else {
                            keep.push(entry);
                        }
                    }
                    *guard = keep;
                    closed
                }
            }
        };
        for handle in to_close {
            handle.close();
        }
    }
}

/// Sends a native OS notification described by `req`.
pub fn send_notification(req: &NotificationRequest) -> Result<(), PlatformError> {
    req.validate()?;

    #[cfg(all(feature = "notifications", target_os = "linux"))]
    {
        let mut n = notify_rust::Notification::new();
        n.summary(&req.title).body(&req.body);
        if let Some(app_name) = req.app_name.as_deref().filter(|s| !s.trim().is_empty()) {
            n.appname(app_name);
        }
        if let Some(icon) = req.icon_path.as_deref() {
            n.icon(&icon.to_string_lossy());
        }
        if req.silent {
            n.hint(notify_rust::Hint::SuppressSound(true));
        }
        if let Some(key) = req.id.as_deref().or(req.tag.as_deref()) {
            n.id(stable_notification_id(key));
        }
        let handle = n
            .show()
            .map_err(|e| PlatformError::Backend(format!("notification failed: {e}")))?;
        linux_handles::track(req.tag.clone(), handle);
        Ok(())
    }
    #[cfg(all(
        feature = "notifications",
        any(target_os = "windows", target_os = "macos")
    ))]
    {
        let mut n = notify_rust::Notification::new();
        n.summary(&req.title).body(&req.body);
        if let Some(app_name) = req.app_name.as_deref().filter(|s| !s.trim().is_empty()) {
            n.appname(app_name);
        }
        if let Some(icon) = req.icon_path.as_deref() {
            n.icon(&icon.to_string_lossy());
        }
        n.show()
            .map_err(|e| PlatformError::Backend(format!("notification failed: {e}")))?;
        Ok(())
    }
    #[cfg(all(feature = "notifications", feature = "android", target_os = "android"))]
    {
        crate::android::send_notification(req)
    }
    #[cfg(all(feature = "notifications", feature = "ios", target_os = "ios"))]
    {
        crate::ios::send_notification(req)
    }
    #[cfg(not(any(
        all(
            feature = "notifications",
            any(target_os = "linux", target_os = "windows", target_os = "macos")
        ),
        all(feature = "notifications", feature = "android", target_os = "android"),
        all(feature = "notifications", feature = "ios", target_os = "ios")
    )))]
    {
        Err(PlatformError::Unsupported(
            "notifications are unsupported on this target or feature set",
        ))
    }
}

/// Clears previously posted notifications matching `tag`, or all notifications when `tag` is `None`.
pub fn clear_notifications(tag: Option<&str>) -> Result<(), PlatformError> {
    #[cfg(all(feature = "notifications", target_os = "linux"))]
    {
        linux_handles::clear(tag);
        Ok(())
    }
    #[cfg(all(
        feature = "notifications",
        any(target_os = "windows", target_os = "macos")
    ))]
    {
        let _ = tag;
        Ok(())
    }
    #[cfg(all(feature = "notifications", feature = "android", target_os = "android"))]
    {
        crate::android::clear_notifications(tag)
    }
    #[cfg(all(feature = "notifications", feature = "ios", target_os = "ios"))]
    {
        crate::ios::clear_notifications(tag)
    }
    #[cfg(not(any(
        all(
            feature = "notifications",
            any(target_os = "linux", target_os = "windows", target_os = "macos")
        ),
        all(feature = "notifications", feature = "android", target_os = "android"),
        all(feature = "notifications", feature = "ios", target_os = "ios")
    )))]
    {
        let _ = tag;
        Err(PlatformError::Unsupported(
            "clear_notifications is unsupported on this target or feature set",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notification_request_builder_and_validation() {
        let empty = NotificationRequest::new("   ", "");
        assert!(matches!(
            send_notification(&empty),
            Err(PlatformError::InvalidInput(_))
        ));

        let req = NotificationRequest::new("Build Ready", "Compilation finished cleanly")
            .with_id("build-42")
            .with_app_name("Vellum Demo")
            .with_icon_path("/tmp/icon.png")
            .with_tag("builds")
            .with_silent(true);

        assert!(req.validate().is_ok());
        assert_eq!(req.id.as_deref(), Some("build-42"));
        assert_eq!(req.app_name.as_deref(), Some("Vellum Demo"));
        assert_eq!(req.icon_path, Some(PathBuf::from("/tmp/icon.png")));
        assert_eq!(req.tag.as_deref(), Some("builds"));
        assert!(req.silent);
    }

    #[test]
    fn stable_notification_id_is_deterministic_and_positive() {
        let a = stable_notification_id("room:general");
        let b = stable_notification_id("room:general");
        let c = stable_notification_id("room:alerts");
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert!(a >= 1);
        assert!(stable_notification_id("") >= 1);
    }

    #[test]
    fn clear_notifications_is_safe_when_empty() {
        let res = clear_notifications(Some("nonexistent-tag"));
        #[cfg(all(
            feature = "notifications",
            any(target_os = "linux", target_os = "windows", target_os = "macos")
        ))]
        assert!(res.is_ok());
        #[cfg(not(feature = "notifications"))]
        assert!(matches!(res, Err(PlatformError::Unsupported(_))));
    }
}
