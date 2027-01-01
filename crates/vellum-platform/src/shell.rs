//! OS shell utilities (`open_url`, `open_folder`) and standard application directories (`app_dirs`).

use std::path::{Path, PathBuf};

use crate::PlatformError;

/// Standard per-application OS directories.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AppDirs {
    /// Persistent application data directory (databases, state, user assets).
    pub data_dir: PathBuf,
    /// User configuration directory (settings, themes, profiles).
    pub config_dir: PathBuf,
    /// Non-essential cache directory safe to evict.
    pub cache_dir: PathBuf,
    /// User downloads directory if available on the current OS.
    pub downloads_dir: Option<PathBuf>,
}

/// Resolves standard application directories for `app_id` without external crate dependencies.
///
/// - **Linux**: respects `XDG_DATA_HOME`, `XDG_CONFIG_HOME`, `XDG_CACHE_HOME`, `XDG_DOWNLOAD_DIR`
///   with `$HOME/.local/share`, `$HOME/.config`, `$HOME/.cache`, `$HOME/Downloads` fallbacks.
/// - **Windows**: respects `%APPDATA%`, `%LOCALAPPDATA%`, and `%USERPROFILE%\Downloads`.
/// - **macOS**: `~/Library/Application Support/<app>`, `~/Library/Caches/<app>`, `~/Downloads`.
/// - **Android**: uses the sandbox paths registered with [`crate::android`].
/// - **iOS**: `~/Library/Application Support/<app>`, `~/Library/Caches/<app>`, `~/Documents/Downloads`.
/// - **WASM / other**: clean relative virtual directories scoped to `<app>`.
pub fn app_dirs(app_id: &str) -> AppDirs {
    let clean_id = sanitize_app_id(app_id);

    #[cfg(target_os = "linux")]
    {
        app_dirs_linux(&clean_id, |k| std::env::var_os(k).map(PathBuf::from))
    }
    #[cfg(target_os = "windows")]
    {
        app_dirs_windows(&clean_id, |k| std::env::var_os(k).map(PathBuf::from))
    }
    #[cfg(target_os = "macos")]
    {
        app_dirs_macos(&clean_id, |k| std::env::var_os(k).map(PathBuf::from))
    }
    #[cfg(target_os = "android")]
    {
        let (files_root, cache_root) = crate::android::sandbox_dirs();
        AppDirs {
            data_dir: files_root.join(&clean_id).join("data"),
            config_dir: files_root.join(&clean_id).join("config"),
            cache_dir: cache_root.join(&clean_id),
            downloads_dir: Some(files_root.join(&clean_id).join("downloads")),
        }
    }
    #[cfg(target_os = "ios")]
    {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        let app_support = home
            .join("Library")
            .join("Application Support")
            .join(&clean_id);
        AppDirs {
            data_dir: app_support.clone(),
            config_dir: app_support.join("config"),
            cache_dir: home.join("Library").join("Caches").join(&clean_id),
            downloads_dir: Some(home.join("Documents").join("Downloads")),
        }
    }
    #[cfg(not(any(
        target_os = "linux",
        target_os = "windows",
        target_os = "macos",
        target_os = "android",
        target_os = "ios"
    )))]
    {
        AppDirs {
            data_dir: PathBuf::from(&clean_id).join("data"),
            config_dir: PathBuf::from(&clean_id).join("config"),
            cache_dir: PathBuf::from(&clean_id).join("cache"),
            downloads_dir: None,
        }
    }
}

/// Sanitizes an application identifier so it is always a safe single directory component.
pub fn sanitize_app_id(raw: &str) -> String {
    let input = raw.trim();
    if input.is_empty() || input.contains("..") {
        return "vellum-app".to_string();
    }
    let cleaned: String = input
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches(|c| c == '.' || c == '-');
    if trimmed.is_empty() || trimmed.contains("..") {
        "vellum-app".to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(any(target_os = "linux", test))]
pub(crate) fn app_dirs_linux(
    app_id: &str,
    env: impl Fn(&str) -> Option<PathBuf>,
) -> AppDirs {
    let home = env("HOME")
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(std::env::temp_dir);

    let data_base = env("XDG_DATA_HOME")
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(".local").join("share"));
    let config_base = env("XDG_CONFIG_HOME")
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(".config"));
    let cache_base = env("XDG_CACHE_HOME")
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(".cache"));
    let downloads_dir = env("XDG_DOWNLOAD_DIR")
        .filter(|p| p.is_absolute())
        .or_else(|| Some(home.join("Downloads")));

    AppDirs {
        data_dir: data_base.join(app_id),
        config_dir: config_base.join(app_id),
        cache_dir: cache_base.join(app_id),
        downloads_dir,
    }
}

#[cfg(any(target_os = "windows", test))]
pub(crate) fn app_dirs_windows(
    app_id: &str,
    env: impl Fn(&str) -> Option<PathBuf>,
) -> AppDirs {
    let profile = env("USERPROFILE")
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(std::env::temp_dir);
    let roaming = env("APPDATA")
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| profile.join("AppData").join("Roaming"));
    let local = env("LOCALAPPDATA")
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| profile.join("AppData").join("Local"));

    AppDirs {
        data_dir: roaming.join(app_id).join("data"),
        config_dir: roaming.join(app_id).join("config"),
        cache_dir: local.join(app_id).join("cache"),
        downloads_dir: Some(profile.join("Downloads")),
    }
}

#[cfg(any(target_os = "macos", test))]
pub(crate) fn app_dirs_macos(
    app_id: &str,
    env: impl Fn(&str) -> Option<PathBuf>,
) -> AppDirs {
    let home = env("HOME")
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(std::env::temp_dir);
    let app_support = home.join("Library").join("Application Support").join(app_id);

    AppDirs {
        data_dir: app_support.clone(),
        config_dir: app_support.join("config"),
        cache_dir: home.join("Library").join("Caches").join(app_id),
        downloads_dir: Some(home.join("Downloads")),
    }
}

/// Validates a URL before passing it to an OS URL handler.
///
/// Allows `https://`, `http://`, and `mailto:` schemes while rejecting control characters,
/// whitespace, and empty strings.
pub fn validate_external_url(raw: &str) -> Result<String, PlatformError> {
    let clean = raw.trim();
    if clean.is_empty() || clean.len() > 8192 {
        return Err(PlatformError::InvalidInput(
            "URL must be between 1 and 8192 bytes".into(),
        ));
    }
    if clean.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(PlatformError::InvalidInput(
            "URL must not contain whitespace or control characters".into(),
        ));
    }
    let lower = clean.to_ascii_lowercase();
    let allowed = lower.starts_with("https://")
        || lower.starts_with("http://")
        || lower.starts_with("mailto:");
    if !allowed {
        return Err(PlatformError::InvalidInput(
            "URL scheme must be https://, http://, or mailto:".into(),
        ));
    }
    Ok(clean.to_string())
}

/// Opens an external URL in the system's default browser or handler.
pub fn open_url(url: &str) -> Result<(), PlatformError> {
    let clean = validate_external_url(url)?;

    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(&clean)
            .spawn()
            .map_err(|e| PlatformError::Io(format!("failed launching xdg-open: {e}")))?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&clean)
            .spawn()
            .map_err(|e| PlatformError::Io(format!("failed launching open: {e}")))?;
        Ok(())
    }
    #[cfg(target_os = "windows")]
    {
        shell_execute_open(&clean)
    }
    #[cfg(all(feature = "android", target_os = "android"))]
    {
        crate::android::open_url(&clean)
    }
    #[cfg(all(feature = "ios", target_os = "ios"))]
    {
        crate::ios::open_url(&clean)
    }
    #[cfg(not(any(
        target_os = "linux",
        target_os = "macos",
        target_os = "windows",
        all(feature = "android", target_os = "android"),
        all(feature = "ios", target_os = "ios")
    )))]
    {
        let _ = clean;
        Err(PlatformError::Unsupported(
            "open_url is unsupported on this target or feature set",
        ))
    }
}

/// Opens a local directory in the system's default file manager.
pub fn open_folder(path: &Path) -> Result<(), PlatformError> {
    if !path.exists() {
        return Err(PlatformError::Io(format!(
            "folder does not exist: {}",
            path.display()
        )));
    }
    if !path.is_dir() {
        return Err(PlatformError::InvalidInput(format!(
            "path is not a directory: {}",
            path.display()
        )));
    }

    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map_err(|e| PlatformError::Io(format!("failed launching xdg-open: {e}")))?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(path)
            .spawn()
            .map_err(|e| PlatformError::Io(format!("failed launching open: {e}")))?;
        Ok(())
    }
    #[cfg(target_os = "windows")]
    {
        let target = path.to_string_lossy();
        shell_execute_open(&target)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        Err(PlatformError::Unsupported(
            "open_folder is only supported on desktop platforms",
        ))
    }
}

#[cfg(target_os = "windows")]
fn shell_execute_open(target: &str) -> Result<(), PlatformError> {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::PCWSTR;

    let op: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
    let file: Vec<u16> = target.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: Both pointers reference valid NUL-terminated UTF-16 slices for the duration of the call.
    let rc = unsafe {
        ShellExecuteW(
            None,
            PCWSTR::from_raw(op.as_ptr()),
            PCWSTR::from_raw(file.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if (rc.0 as isize) <= 32 {
        return Err(PlatformError::Backend(format!(
            "ShellExecuteW failed with code {}",
            rc.0 as isize
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_app_id_strips_unsafe_characters() {
        assert_eq!(sanitize_app_id("vellum-notes"), "vellum-notes");
        assert_eq!(sanitize_app_id("com.acme.app"), "com.acme.app");
        assert_eq!(sanitize_app_id("My App / 2"), "My-App---2");
        assert_eq!(sanitize_app_id("../escape"), "vellum-app");
        assert_eq!(sanitize_app_id("   "), "vellum-app");
    }

    #[test]
    fn app_dirs_linux_respects_xdg_and_home_fallbacks() {
        let custom = app_dirs_linux("demo-app", |k| match k {
            "HOME" => Some(PathBuf::from("/home/alice")),
            "XDG_DATA_HOME" => Some(PathBuf::from("/srv/data")),
            "XDG_CONFIG_HOME" => Some(PathBuf::from("/srv/config")),
            "XDG_CACHE_HOME" => Some(PathBuf::from("/srv/cache")),
            "XDG_DOWNLOAD_DIR" => Some(PathBuf::from("/srv/dl")),
            _ => None,
        });
        assert_eq!(custom.data_dir, PathBuf::from("/srv/data/demo-app"));
        assert_eq!(custom.config_dir, PathBuf::from("/srv/config/demo-app"));
        assert_eq!(custom.cache_dir, PathBuf::from("/srv/cache/demo-app"));
        assert_eq!(custom.downloads_dir, Some(PathBuf::from("/srv/dl")));

        let fallback = app_dirs_linux("demo-app", |k| match k {
            "HOME" => Some(PathBuf::from("/home/alice")),
            "XDG_DATA_HOME" => Some(PathBuf::from("relative/ignored")),
            _ => None,
        });
        assert_eq!(
            fallback.data_dir,
            PathBuf::from("/home/alice/.local/share/demo-app")
        );
        assert_eq!(
            fallback.config_dir,
            PathBuf::from("/home/alice/.config/demo-app")
        );
        assert_eq!(
            fallback.cache_dir,
            PathBuf::from("/home/alice/.cache/demo-app")
        );
        assert_eq!(
            fallback.downloads_dir,
            Some(PathBuf::from("/home/alice/Downloads"))
        );
    }

    #[test]
    fn app_dirs_windows_and_macos_layouts() {
        let win = app_dirs_windows("demo-app", |k| match k {
            "USERPROFILE" => Some(PathBuf::from("C:/Users/Alice")),
            "APPDATA" => Some(PathBuf::from("C:/Users/Alice/AppData/Roaming")),
            "LOCALAPPDATA" => Some(PathBuf::from("C:/Users/Alice/AppData/Local")),
            _ => None,
        });
        assert_eq!(
            win.data_dir,
            PathBuf::from("C:/Users/Alice/AppData/Roaming/demo-app/data")
        );
        assert_eq!(
            win.config_dir,
            PathBuf::from("C:/Users/Alice/AppData/Roaming/demo-app/config")
        );
        assert_eq!(
            win.cache_dir,
            PathBuf::from("C:/Users/Alice/AppData/Local/demo-app/cache")
        );
        assert_eq!(
            win.downloads_dir,
            Some(PathBuf::from("C:/Users/Alice/Downloads"))
        );

        let mac = app_dirs_macos("demo-app", |k| match k {
            "HOME" => Some(PathBuf::from("/Users/alice")),
            _ => None,
        });
        assert_eq!(
            mac.data_dir,
            PathBuf::from("/Users/alice/Library/Application Support/demo-app")
        );
        assert_eq!(
            mac.config_dir,
            PathBuf::from("/Users/alice/Library/Application Support/demo-app/config")
        );
        assert_eq!(
            mac.cache_dir,
            PathBuf::from("/Users/alice/Library/Caches/demo-app")
        );
        assert_eq!(
            mac.downloads_dir,
            Some(PathBuf::from("/Users/alice/Downloads"))
        );
    }

    #[test]
    fn app_dirs_live_returns_scoped_paths() {
        let dirs = app_dirs("vellum-unit-test");
        assert!(dirs.data_dir.ends_with("vellum-unit-test") || dirs.data_dir.to_string_lossy().contains("vellum-unit-test"));
        assert!(dirs.config_dir.to_string_lossy().contains("vellum-unit-test"));
        assert!(dirs.cache_dir.to_string_lossy().contains("vellum-unit-test"));
    }

    #[test]
    fn validate_external_url_enforces_safe_schemes() {
        assert_eq!(
            validate_external_url("  https://example.com/docs?q=1  ").unwrap(),
            "https://example.com/docs?q=1"
        );
        assert!(validate_external_url("http://localhost:8080").is_ok());
        assert!(validate_external_url("mailto:hi@example.com").is_ok());
        assert!(validate_external_url("javascript:alert(1)").is_err());
        assert!(validate_external_url("file:///etc/passwd").is_err());
        assert!(validate_external_url("https://example.com/a\nb").is_err());
        assert!(validate_external_url("").is_err());
    }

    #[test]
    fn open_folder_rejects_missing_path() {
        let missing = PathBuf::from("/nonexistent-vellum-folder-path-987654");
        assert!(matches!(open_folder(&missing), Err(PlatformError::Io(_))));
    }
}
