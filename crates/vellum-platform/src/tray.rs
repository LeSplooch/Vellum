//! Cross-platform system tray icon and context menu (`ksni` D-Bus on Linux, `tray-icon` on Windows/macOS).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::PlatformError;

/// Raw RGBA8 icon bitmap for a system tray icon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayIconRgba {
    /// Icon width in pixels.
    pub width: u32,
    /// Icon height in pixels.
    pub height: u32,
    /// Packed RGBA8 pixels (`width * height * 4` bytes).
    pub rgba: Vec<u8>,
}

impl TrayIconRgba {
    /// Constructs a validated RGBA8 tray icon bitmap.
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Result<Self, PlatformError> {
        let expected = Self::expected_byte_len(width, height)?;
        if rgba.len() != expected {
            return Err(PlatformError::InvalidInput(format!(
                "tray icon buffer length mismatch: expected {expected} bytes for {width}x{height}, got {}",
                rgba.len()
            )));
        }
        Ok(Self {
            width,
            height,
            rgba,
        })
    }

    /// Returns the expected RGBA8 byte length for `(width, height)`.
    pub fn expected_byte_len(width: u32, height: u32) -> Result<usize, PlatformError> {
        if width == 0 || height == 0 {
            return Err(PlatformError::InvalidInput(
                "tray icon dimensions must be non-zero".into(),
            ));
        }
        (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or_else(|| PlatformError::InvalidInput("tray icon dimensions overflow".into()))
    }

    /// Returns `true` when `width > 0`, `height > 0`, and `rgba.len() == width * height * 4`.
    pub fn is_valid(&self) -> bool {
        Self::expected_byte_len(self.width, self.height)
            .map(|expected| self.rgba.len() == expected)
            .unwrap_or(false)
    }

    /// Converts RGBA8 pixels to network-byte-order ARGB32 as required by StatusNotifierItem (`ksni`).
    pub fn to_argb32(&self) -> Vec<u8> {
        let mut argb = self.rgba.clone();
        for px in argb.as_chunks_mut::<4>().0 {
            px.rotate_right(1);
        }
        argb
    }
}

/// Entry in a system tray context menu.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TrayMenuItem {
    /// Stable application-defined menu item ID emitted in [`TrayEvent::MenuItem`].
    pub id: String,
    /// Visible label displayed in the native tray menu.
    pub label: String,
    /// Whether the menu item is interactive (`true`) or disabled/greyed out (`false`).
    pub enabled: bool,
    /// When `true`, inserts a visual separator immediately before this item.
    pub separator_before: bool,
}

impl TrayMenuItem {
    /// Creates an enabled menu item without a preceding separator.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            enabled: true,
            separator_before: false,
        }
    }

    /// Sets whether this menu item is enabled.
    pub fn with_enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Controls whether a visual separator is inserted before this item.
    pub fn with_separator_before(mut self, separator_before: bool) -> Self {
        self.separator_before = separator_before;
        self
    }
}

/// Event dispatched by the OS system tray to the application callback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayEvent {
    /// Primary tray icon activation (e.g. left-click / double-click).
    Activate,
    /// Context menu item clicked, carrying its configured [`TrayMenuItem::id`].
    MenuItem(String),
}

/// Configuration for spawning a native system tray icon.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TrayConfig {
    /// Stable tray identifier (used as StatusNotifierItem ID on Linux / TrayIconId on desktop).
    pub id: String,
    /// Short application title.
    pub title: String,
    /// Hover tooltip text.
    pub tooltip: String,
    /// Optional RGBA8 bitmap icon.
    pub icon: Option<TrayIconRgba>,
    /// Context menu items displayed in order.
    pub menu: Vec<TrayMenuItem>,
}

impl TrayConfig {
    /// Creates a new [`TrayConfig`] with `id`, `title`, and default tooltip matching `title`.
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        let title_str = title.into();
        Self {
            id: id.into(),
            tooltip: title_str.clone(),
            title: title_str,
            icon: None,
            menu: Vec::new(),
        }
    }

    /// Validates configuration invariants before talking to the OS backend.
    pub fn validate(&self) -> Result<(), PlatformError> {
        if self.id.trim().is_empty() {
            return Err(PlatformError::InvalidInput(
                "tray config id must not be empty".into(),
            ));
        }
        if let Some(icon) = &self.icon {
            let expected = TrayIconRgba::expected_byte_len(icon.width, icon.height)?;
            if icon.rgba.len() != expected {
                return Err(PlatformError::InvalidInput(format!(
                    "tray icon buffer length mismatch: expected {expected}, got {}",
                    icon.rgba.len()
                )));
            }
        }
        Ok(())
    }
}

/// Live handle to a spawned system tray icon. Dropping the handle tears down the tray icon cleanly.
pub struct TrayHandle {
    active: Arc<AtomicBool>,
    #[cfg(all(feature = "tray", target_os = "linux"))]
    cmd_tx: Option<tokio::sync::mpsc::UnboundedSender<linux_tray::TrayCommand>>,
    #[cfg(all(feature = "tray", any(target_os = "windows", target_os = "macos")))]
    inner: Option<desktop_tray::DesktopTrayInner>,
}

impl std::fmt::Debug for TrayHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TrayHandle")
            .field("active", &self.is_active())
            .finish()
    }
}

impl TrayHandle {
    /// Returns `true` while the tray service is still active.
    pub fn is_active(&self) -> bool {
        self.active.load(Ordering::Acquire)
    }

    /// Updates the hover tooltip displayed by the tray icon.
    pub fn update_tooltip(&self, tooltip: impl Into<String>) -> Result<(), PlatformError> {
        let tooltip = tooltip.into();
        if !self.is_active() {
            return Err(PlatformError::Backend("tray handle is already closed".into()));
        }
        #[cfg(all(feature = "tray", target_os = "linux"))]
        {
            if let Some(tx) = &self.cmd_tx {
                tx.send(linux_tray::TrayCommand::UpdateTooltip(tooltip))
                    .map_err(|_| PlatformError::Backend("tray worker disconnected".into()))?;
                return Ok(());
            }
            Err(PlatformError::Backend("tray handle is already closed".into()))
        }
        #[cfg(all(feature = "tray", any(target_os = "windows", target_os = "macos")))]
        {
            if let Some(inner) = &self.inner {
                inner
                    .icon
                    .set_tooltip(Some(tooltip))
                    .map_err(|e| PlatformError::Backend(format!("tray tooltip update failed: {e}")))?;
                return Ok(());
            }
            Err(PlatformError::Backend("tray handle is already closed".into()))
        }
        #[cfg(not(all(
            feature = "tray",
            any(target_os = "linux", target_os = "windows", target_os = "macos")
        )))]
        {
            let _ = tooltip;
            Err(PlatformError::Unsupported(
                "system tray is unsupported on this target or feature set",
            ))
        }
    }

    /// Explicitly shuts down and removes the system tray icon.
    pub fn shutdown(mut self) {
        self.shutdown_in_place();
    }

    fn shutdown_in_place(&mut self) {
        self.active.store(false, Ordering::Release);
        #[cfg(all(feature = "tray", target_os = "linux"))]
        if let Some(tx) = self.cmd_tx.take() {
            let _ = tx.send(linux_tray::TrayCommand::Shutdown);
        }
        #[cfg(all(feature = "tray", any(target_os = "windows", target_os = "macos")))]
        if let Some(inner) = self.inner.take() {
            drop(inner);
        }
    }
}

impl Drop for TrayHandle {
    fn drop(&mut self) {
        self.shutdown_in_place();
    }
}

/// Spawns a native system tray icon and forwards activation and menu clicks to `on_event`.
///
/// - **Linux**: pure D-Bus StatusNotifierItem via `ksni` (runs on a dedicated background thread).
/// - **Windows / macOS**: native system tray via `tray-icon`.
/// - **Mobile / WASM / `tray` feature disabled**: returns [`PlatformError::Unsupported`].
pub fn spawn_tray(
    config: TrayConfig,
    on_event: Arc<dyn Fn(TrayEvent) + Send + Sync>,
) -> Result<TrayHandle, PlatformError> {
    config.validate()?;

    #[cfg(all(feature = "tray", target_os = "linux"))]
    {
        linux_tray::spawn(config, on_event)
    }
    #[cfg(all(feature = "tray", any(target_os = "windows", target_os = "macos")))]
    {
        desktop_tray::spawn(config, on_event)
    }
    #[cfg(not(all(
        feature = "tray",
        any(target_os = "linux", target_os = "windows", target_os = "macos")
    )))]
    {
        let _ = on_event;
        Err(PlatformError::Unsupported(
            "system tray is unsupported on this target or feature set",
        ))
    }
}

#[cfg(all(feature = "tray", target_os = "linux"))]
mod linux_tray {
    use super::*;
    use ksni::TrayMethods;

    pub(super) enum TrayCommand {
        UpdateTooltip(String),
        Shutdown,
    }

    struct VellumKsniTray {
        config: TrayConfig,
        icon_pixmap: Vec<ksni::Icon>,
        on_event: Arc<dyn Fn(TrayEvent) + Send + Sync>,
    }

    impl ksni::Tray for VellumKsniTray {
        fn id(&self) -> String {
            self.config.id.clone()
        }

        fn title(&self) -> String {
            self.config.title.clone()
        }

        fn icon_name(&self) -> String {
            if self.icon_pixmap.is_empty() {
                self.config.id.clone()
            } else {
                String::new()
            }
        }

        fn icon_pixmap(&self) -> Vec<ksni::Icon> {
            self.icon_pixmap.clone()
        }

        fn tool_tip(&self) -> ksni::ToolTip {
            ksni::ToolTip {
                title: self.config.title.clone(),
                description: self.config.tooltip.clone(),
                ..Default::default()
            }
        }

        fn activate(&mut self, _x: i32, _y: i32) {
            (self.on_event)(TrayEvent::Activate);
        }

        fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
            let mut items = Vec::with_capacity(self.config.menu.len() * 2);
            for entry in &self.config.menu {
                if entry.separator_before {
                    items.push(ksni::MenuItem::Separator);
                }
                let item_id = entry.id.clone();
                items.push(ksni::MenuItem::Standard(ksni::menu::StandardItem {
                    label: entry.label.clone(),
                    enabled: entry.enabled,
                    activate: Box::new(move |tray: &mut Self| {
                        (tray.on_event)(TrayEvent::MenuItem(item_id.clone()));
                    }),
                    ..Default::default()
                }));
            }
            items
        }
    }

    pub(super) fn spawn(
        config: TrayConfig,
        on_event: Arc<dyn Fn(TrayEvent) + Send + Sync>,
    ) -> Result<TrayHandle, PlatformError> {
        let icon_pixmap = config
            .icon
            .as_ref()
            .map(|ic| {
                vec![ksni::Icon {
                    width: ic.width as i32,
                    height: ic.height as i32,
                    data: ic.to_argb32(),
                }]
            })
            .unwrap_or_default();

        let tray = VellumKsniTray {
            config,
            icon_pixmap,
            on_event,
        };

        let active = Arc::new(AtomicBool::new(false));
        let active_worker = Arc::clone(&active);
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::unbounded_channel::<TrayCommand>();
        let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);

        std::thread::Builder::new()
            .name("vellum-tray-dbus".into())
            .spawn(move || {
                let rt = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt,
                    Err(e) => {
                        let _ = ready_tx.send(Err(format!("tray runtime init failed: {e}")));
                        return;
                    }
                };
                rt.block_on(async move {
                    let handle = match tray.spawn().await {
                        Ok(h) => {
                            active_worker.store(true, Ordering::Release);
                            let _ = ready_tx.send(Ok(()));
                            h
                        }
                        Err(e) => {
                            let _ = ready_tx.send(Err(format!("ksni spawn failed: {e}")));
                            return;
                        }
                    };
                    while let Some(cmd) = cmd_rx.recv().await {
                        match cmd {
                            TrayCommand::UpdateTooltip(next_tooltip) => {
                                let _ = handle
                                    .update(move |t| {
                                        t.config.tooltip = next_tooltip;
                                    })
                                    .await;
                            }
                            TrayCommand::Shutdown => {
                                handle.shutdown().await;
                                break;
                            }
                        }
                    }
                    active_worker.store(false, Ordering::Release);
                });
            })
            .map_err(|e| PlatformError::Io(format!("failed spawning tray thread: {e}")))?;

        match ready_rx.recv() {
            Ok(Ok(())) => Ok(TrayHandle {
                active,
                cmd_tx: Some(cmd_tx),
            }),
            Ok(Err(msg)) => Err(PlatformError::Backend(msg)),
            Err(_) => Err(PlatformError::Backend(
                "tray worker exited before initialization completed".into(),
            )),
        }
    }
}

#[cfg(all(feature = "tray", any(target_os = "windows", target_os = "macos")))]
mod desktop_tray {
    use super::*;
    use std::collections::HashSet;
    use std::time::Duration;
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

    pub(super) struct DesktopTrayInner {
        pub(super) icon: TrayIcon,
        _menu: Menu,
        stop: Arc<AtomicBool>,
    }

    impl Drop for DesktopTrayInner {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Release);
        }
    }

    pub(super) fn spawn(
        config: TrayConfig,
        on_event: Arc<dyn Fn(TrayEvent) + Send + Sync>,
    ) -> Result<TrayHandle, PlatformError> {
        let menu = Menu::new();
        let mut owned_menu_ids = HashSet::with_capacity(config.menu.len());
        for entry in &config.menu {
            if entry.separator_before {
                let sep = PredefinedMenuItem::separator();
                menu.append(&sep)
                    .map_err(|e| PlatformError::Backend(format!("tray separator error: {e}")))?;
            }
            let item = MenuItem::with_id(&entry.id, &entry.label, entry.enabled, None);
            menu.append(&item)
                .map_err(|e| PlatformError::Backend(format!("tray menu item error: {e}")))?;
            owned_menu_ids.insert(entry.id.clone());
        }

        let mut builder = TrayIconBuilder::new()
            .with_id(&config.id)
            .with_title(&config.title)
            .with_tooltip(&config.tooltip)
            .with_menu(Box::new(menu.clone()));

        if let Some(ic) = config.icon {
            let native_icon = Icon::from_rgba(ic.rgba, ic.width, ic.height)
                .map_err(|e| PlatformError::InvalidInput(format!("invalid tray icon RGBA: {e}")))?;
            builder = builder.with_icon(native_icon);
        }

        let tray_icon = builder
            .build()
            .map_err(|e| PlatformError::Backend(format!("tray icon creation failed: {e}")))?;

        let active = Arc::new(AtomicBool::new(true));
        let stop = Arc::new(AtomicBool::new(false));
        let stop_worker = Arc::clone(&stop);
        let active_worker = Arc::clone(&active);
        let tray_id = config.id;

        std::thread::Builder::new()
            .name("vellum-tray-events".into())
            .spawn(move || {
                let tray_rx = TrayIconEvent::receiver();
                let menu_rx = MenuEvent::receiver();
                while !stop_worker.load(Ordering::Acquire) {
                    while let Ok(ev) = tray_rx.try_recv() {
                        match ev {
                            TrayIconEvent::Click {
                                id,
                                button: MouseButton::Left,
                                button_state: MouseButtonState::Up,
                                ..
                            } if id.as_ref() == tray_id => {
                                (on_event)(TrayEvent::Activate);
                            }
                            TrayIconEvent::DoubleClick {
                                id,
                                button: MouseButton::Left,
                                ..
                            } if id.as_ref() == tray_id => {
                                (on_event)(TrayEvent::Activate);
                            }
                            _ => {}
                        }
                    }
                    while let Ok(ev) = menu_rx.try_recv() {
                        let id_str = ev.id.as_ref().to_string();
                        if owned_menu_ids.contains(&id_str) {
                            (on_event)(TrayEvent::MenuItem(id_str));
                        }
                    }
                    std::thread::sleep(Duration::from_millis(25));
                }
                active_worker.store(false, Ordering::Release);
            })
            .map_err(|e| PlatformError::Io(format!("failed spawning tray event loop: {e}")))?;

        Ok(TrayHandle {
            active,
            inner: Some(DesktopTrayInner {
                icon: tray_icon,
                _menu: menu,
                stop,
            }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_icon_rgba_validates_and_converts_to_argb32() {
        assert!(TrayIconRgba::new(0, 1, vec![]).is_err());
        assert!(TrayIconRgba::new(2, 2, vec![0; 12]).is_err());

        let icon = TrayIconRgba::new(1, 2, vec![10, 20, 30, 40, 1, 2, 3, 255]).unwrap();
        assert!(icon.is_valid());
        assert_eq!(icon.to_argb32(), vec![40, 10, 20, 30, 255, 1, 2, 3]);
    }

    #[test]
    fn tray_config_validation_and_menu_builder() {
        let bad_id = TrayConfig::new("   ", "App");
        assert!(matches!(bad_id.validate(), Err(PlatformError::InvalidInput(_))));

        let mut bad_icon = TrayConfig::new("vellum-test", "Vellum");
        bad_icon.icon = Some(TrayIconRgba {
            width: 2,
            height: 2,
            rgba: vec![0; 4],
        });
        assert!(matches!(
            bad_icon.validate(),
            Err(PlatformError::InvalidInput(_))
        ));

        let mut good = TrayConfig::new("vellum-test", "Vellum");
        good.tooltip = "Vellum Background Agent".into();
        good.menu = vec![
            TrayMenuItem::new("open", "Open Window"),
            TrayMenuItem::new("pause", "Pause Sync").with_enabled(false),
            TrayMenuItem::new("quit", "Quit").with_separator_before(true),
        ];
        assert!(good.validate().is_ok());
        assert!(good.menu[0].enabled);
        assert!(!good.menu[1].enabled);
        assert!(good.menu[2].separator_before);
    }

    #[test]
    fn spawn_tray_rejects_empty_id_before_os_call() {
        let cfg = TrayConfig::default();
        let res = spawn_tray(cfg, Arc::new(|_| {}));
        assert!(matches!(res, Err(PlatformError::InvalidInput(_))));
    }
}
