//! Operating system preferences and environment queries:
//! reduced motion, system color scheme, local IANA timezone, device form factor, and device label.

use std::path::Path;
use std::sync::atomic::{AtomicU8, Ordering};

use crate::ColorScheme;

/// Coarse hardware form factor reported by the host platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize)]
#[repr(u8)]
pub enum DeviceFormFactor {
    /// Desktop or laptop workstation.
    #[default]
    Desktop = 0,
    /// Tablet-sized mobile device (e.g. iPad or Android `smallestScreenWidthDp >= 600`).
    Tablet = 1,
    /// Handheld phone form factor.
    Phone = 2,
}

const FORM_FACTOR_UNSET: u8 = u8::MAX;
static DEVICE_FORM_FACTOR: AtomicU8 = AtomicU8::new(FORM_FACTOR_UNSET);

/// Overrides the reported [`DeviceFormFactor`] (typically invoked by mobile native bridges on startup).
pub fn set_device_form_factor(form_factor: DeviceFormFactor) {
    DEVICE_FORM_FACTOR.store(form_factor as u8, Ordering::Release);
}

/// Classifies an Android `smallestScreenWidthDp` value into [`DeviceFormFactor`].
pub const fn classify_smallest_width_dp(smallest_width_dp: Option<i32>) -> DeviceFormFactor {
    match smallest_width_dp {
        Some(sw) if sw >= 600 => DeviceFormFactor::Tablet,
        _ => DeviceFormFactor::Phone,
    }
}

/// Returns the detected [`DeviceFormFactor`] for the host device.
pub fn device_form_factor() -> DeviceFormFactor {
    match DEVICE_FORM_FACTOR.load(Ordering::Acquire) {
        0 => DeviceFormFactor::Desktop,
        1 => DeviceFormFactor::Tablet,
        2 => DeviceFormFactor::Phone,
        _ => {
            #[cfg(target_os = "android")]
            {
                DeviceFormFactor::Phone
            }
            #[cfg(target_os = "ios")]
            {
                #[cfg(feature = "ios")]
                {
                    if crate::ios::is_tablet() {
                        return DeviceFormFactor::Tablet;
                    }
                }
                DeviceFormFactor::Phone
            }
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            {
                DeviceFormFactor::Desktop
            }
        }
    }
}

/// Returns a clean, human-readable default label for the current device (without app branding).
pub fn default_device_label() -> String {
    #[cfg(target_os = "linux")]
    {
        std::fs::read_to_string("/etc/hostname")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                std::env::var("HOSTNAME")
                    .ok()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or_else(|| "Linux Desktop".into())
    }
    #[cfg(target_os = "windows")]
    {
        std::env::var("COMPUTERNAME")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Windows PC".into())
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("scutil")
            .args(["--get", "ComputerName"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                std::env::var("HOSTNAME")
                    .ok()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or_else(|| "Mac".into())
    }
    #[cfg(target_os = "android")]
    {
        #[cfg(feature = "android")]
        if let Some(label) = crate::android::device_label() {
            return label;
        }
        match device_form_factor() {
            DeviceFormFactor::Tablet => "Android Tablet".into(),
            _ => "Android Phone".into(),
        }
    }
    #[cfg(target_os = "ios")]
    {
        #[cfg(feature = "ios")]
        if let Some(label) = crate::ios::device_label() {
            return label;
        }
        match device_form_factor() {
            DeviceFormFactor::Tablet => "iPad".into(),
            _ => "iPhone".into(),
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        "Web Browser".into()
    }
    #[cfg(not(any(
        target_os = "linux",
        target_os = "windows",
        target_os = "macos",
        target_os = "android",
        target_os = "ios",
        target_arch = "wasm32"
    )))]
    {
        "Workstation".into()
    }
}

/// Returns `true` if the host operating system requests reduced motion / disabled UI animations.
pub fn is_system_reduced_motion() -> bool {
    #[cfg(target_os = "linux")]
    {
        detect_linux_reduced_motion()
    }
    #[cfg(target_os = "windows")]
    {
        detect_windows_reduced_motion()
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("defaults")
            .args(["read", "com.apple.universalaccess", "reduceMotion"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "1")
            .unwrap_or(false)
    }
    #[cfg(all(feature = "android", target_os = "android"))]
    {
        crate::android::is_reduced_motion()
    }
    #[cfg(all(feature = "ios", target_os = "ios"))]
    {
        crate::ios::is_reduced_motion()
    }
    #[cfg(not(any(
        target_os = "linux",
        target_os = "windows",
        target_os = "macos",
        all(feature = "android", target_os = "android"),
        all(feature = "ios", target_os = "ios")
    )))]
    {
        false
    }
}

/// Detects the operating system's preferred [`ColorScheme`] (`Dark`, `Light`, or `HighContrast`).
pub fn system_color_scheme() -> ColorScheme {
    #[cfg(target_os = "linux")]
    {
        detect_linux_color_scheme()
    }
    #[cfg(target_os = "windows")]
    {
        detect_windows_color_scheme()
    }
    #[cfg(target_os = "macos")]
    {
        detect_macos_color_scheme()
    }
    #[cfg(all(feature = "android", target_os = "android"))]
    {
        crate::android::system_color_scheme()
    }
    #[cfg(all(feature = "ios", target_os = "ios"))]
    {
        crate::ios::system_color_scheme()
    }
    #[cfg(not(any(
        target_os = "linux",
        target_os = "windows",
        target_os = "macos",
        all(feature = "android", target_os = "android"),
        all(feature = "ios", target_os = "ios")
    )))]
    {
        ColorScheme::Dark
    }
}

/// Returns the local host's IANA timezone identifier (e.g. `"Europe/Paris"`, `"America/New_York"`, or `"UTC"`).
pub fn local_iana_timezone() -> String {
    if let Ok(tz_env) = std::env::var("TZ")
        && let Some(parsed) = parse_tz_env(&tz_env)
    {
        return parsed;
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        if let Ok(link) = std::fs::read_link("/etc/localtime")
            && let Some(iana) = parse_zoneinfo_path(&link)
        {
            return iana;
        }
        #[cfg(target_os = "linux")]
        if let Ok(raw) = std::fs::read_to_string("/etc/timezone")
            && let Some(iana) = parse_iana_timezone_str(&raw)
        {
            return iana;
        }
        "UTC".into()
    }
    #[cfg(target_os = "windows")]
    {
        detect_windows_iana_timezone().unwrap_or_else(|| "UTC".into())
    }
    #[cfg(all(feature = "android", target_os = "android"))]
    {
        crate::android::local_iana_timezone().unwrap_or_else(|| "UTC".into())
    }
    #[cfg(all(feature = "ios", target_os = "ios"))]
    {
        crate::ios::local_iana_timezone().unwrap_or_else(|| "UTC".into())
    }
    #[cfg(not(any(
        target_os = "linux",
        target_os = "macos",
        target_os = "windows",
        all(feature = "android", target_os = "android"),
        all(feature = "ios", target_os = "ios")
    )))]
    {
        "UTC".into()
    }
}

/// Extracts an IANA timezone ID from a `TZ` environment variable value (e.g. `":Europe/Paris"`).
pub fn parse_tz_env(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let stripped = trimmed.strip_prefix(':').unwrap_or(trimmed).trim();
    if stripped.contains("zoneinfo") {
        return parse_zoneinfo_path(Path::new(stripped));
    }
    parse_iana_timezone_str(stripped)
}

/// Extracts an IANA timezone ID from a symlink path pointing into a `zoneinfo` tree.
pub fn parse_zoneinfo_path(path: &Path) -> Option<String> {
    let normalized = path.to_string_lossy().replace('\\', "/");
    let (_, after_zoneinfo) = normalized.split_once("zoneinfo/")?;
    let trimmed = after_zoneinfo
        .strip_prefix("posix/")
        .or_else(|| after_zoneinfo.strip_prefix("right/"))
        .unwrap_or(after_zoneinfo);
    parse_iana_timezone_str(trimmed)
}

/// Validates and normalizes an IANA timezone string such as `"Europe/Paris"`, `"America/Argentina/Buenos_Aires"`, or `"UTC"`.
pub fn parse_iana_timezone_str(raw: &str) -> Option<String> {
    let first_line = raw
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#'))?;
    if matches!(first_line, "UTC" | "Etc/UTC" | "GMT" | "Etc/GMT") {
        return Some(first_line.to_string());
    }
    if !first_line.contains('/') || first_line.starts_with('/') || first_line.ends_with('/') {
        return None;
    }
    if first_line.contains("..") {
        return None;
    }
    let valid_chars = first_line
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '-' | '+'));
    valid_chars.then(|| first_line.to_string())
}

/// Parses `gtk-enable-animations` from a GTK `settings.ini` file (`Some(true)` means reduced motion).
pub fn parse_gtk_reduced_motion(ini: &str) -> Option<bool> {
    for line in ini.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('[') {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=')
            && k.trim().eq_ignore_ascii_case("gtk-enable-animations")
        {
            let val = v.trim().to_ascii_lowercase();
            return match val.as_str() {
                "0" | "false" | "no" | "off" => Some(true),
                "1" | "true" | "yes" | "on" => Some(false),
                _ => None,
            };
        }
    }
    None
}

/// Parses `AnimationDurationFactor` from KDE `kdeglobals` (`0` means reduced motion).
pub fn parse_kde_reduced_motion(ini: &str) -> Option<bool> {
    for line in ini.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('[') {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=')
            && k.trim().eq_ignore_ascii_case("AnimationDurationFactor")
            && let Ok(factor) = v.trim().parse::<f32>()
        {
            return Some(factor <= 0.001);
        }
    }
    None
}

/// Parses a `gdbus` response from `org.freedesktop.portal.Settings.Read` for `color-scheme`.
///
/// Portal spec: `0` = no preference, `1` = prefer dark, `2` = prefer light.
pub fn parse_portal_color_scheme(output: &str) -> Option<ColorScheme> {
    if output.contains("uint32 1") {
        Some(ColorScheme::Dark)
    } else if output.contains("uint32 2") {
        Some(ColorScheme::Light)
    } else {
        None
    }
}

/// Parses `gsettings get org.gnome.desktop.interface color-scheme` output.
pub fn parse_gsettings_color_scheme(output: &str) -> Option<ColorScheme> {
    let lower = output.trim().trim_matches('\'').to_ascii_lowercase();
    if lower.contains("high-contrast") || lower.contains("highcontrast") {
        Some(ColorScheme::HighContrast)
    } else if lower.contains("dark") {
        Some(ColorScheme::Dark)
    } else if lower.contains("light") {
        Some(ColorScheme::Light)
    } else {
        None
    }
}

/// Parses a `GTK_THEME` or theme-name string into a [`ColorScheme`] if an explicit variant is indicated.
pub fn parse_theme_name_color_scheme(theme: &str) -> Option<ColorScheme> {
    let lower = theme.trim().trim_matches('\'').to_ascii_lowercase();
    if lower.is_empty() {
        return None;
    }
    if lower.contains("highcontrast") || lower.contains("high-contrast") || lower.contains("high_contrast") {
        Some(ColorScheme::HighContrast)
    } else if lower.ends_with(":dark") || lower.ends_with("-dark") || lower.contains("dark") {
        Some(ColorScheme::Dark)
    } else if lower.ends_with(":light") || lower.ends_with("-light") || lower.contains("light") {
        Some(ColorScheme::Light)
    } else {
        None
    }
}

/// Parses GTK `settings.ini` for `gtk-application-prefer-dark-theme` or `gtk-theme-name`.
pub fn parse_gtk_settings_color_scheme(ini: &str) -> Option<ColorScheme> {
    let mut theme_hint = None;
    for line in ini.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('[') {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        if key.eq_ignore_ascii_case("gtk-theme-name") {
            let parsed = parse_theme_name_color_scheme(val);
            if parsed == Some(ColorScheme::HighContrast) {
                return Some(ColorScheme::HighContrast);
            }
            if parsed.is_some() {
                theme_hint = parsed;
            }
        } else if key.eq_ignore_ascii_case("gtk-application-prefer-dark-theme") {
            match val.to_ascii_lowercase().as_str() {
                "1" | "true" | "yes" => return Some(ColorScheme::Dark),
                "0" | "false" | "no" if theme_hint.is_none() => {
                    theme_hint = Some(ColorScheme::Light);
                }
                _ => {}
            }
        }
    }
    theme_hint
}

#[cfg(target_os = "linux")]
fn linux_config_roots() -> Vec<std::path::PathBuf> {
    let mut roots = Vec::new();
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME")
        && !xdg.is_empty()
    {
        roots.push(std::path::PathBuf::from(xdg));
    }
    if let Some(home) = std::env::var_os("HOME")
        && !home.is_empty()
    {
        let cfg = std::path::PathBuf::from(home).join(".config");
        if !roots.contains(&cfg) {
            roots.push(cfg);
        }
    }
    roots
}

#[cfg(target_os = "linux")]
fn detect_linux_reduced_motion() -> bool {
    if let Ok(out) = std::process::Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "enable-animations"])
        .output()
        && out.status.success()
    {
        let txt = String::from_utf8_lossy(&out.stdout).trim().to_ascii_lowercase();
        if txt == "false" {
            return true;
        }
        if txt == "true" {
            return false;
        }
    }

    for root in linux_config_roots() {
        for rel in ["gtk-4.0/settings.ini", "gtk-3.0/settings.ini"] {
            if let Ok(content) = std::fs::read_to_string(root.join(rel))
                && let Some(reduced) = parse_gtk_reduced_motion(&content)
            {
                return reduced;
            }
        }
        if let Ok(content) = std::fs::read_to_string(root.join("kdeglobals"))
            && let Some(reduced) = parse_kde_reduced_motion(&content)
        {
            return reduced;
        }
    }

    false
}

#[cfg(target_os = "linux")]
fn read_portal_setting(namespace: &str, key: &str) -> Option<String> {
    let out = std::process::Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            "org.freedesktop.portal.Desktop",
            "--object-path",
            "/org/freedesktop/portal/desktop",
            "--method",
            "org.freedesktop.portal.Settings.Read",
            namespace,
            key,
        ])
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(target_os = "linux")]
fn detect_linux_color_scheme() -> ColorScheme {
    // 1. High-contrast accessibility takes priority.
    if let Some(contrast) = read_portal_setting("org.freedesktop.appearance", "contrast")
        && contrast.contains("uint32 1")
    {
        return ColorScheme::HighContrast;
    }
    if let Ok(out) = std::process::Command::new("gsettings")
        .args(["get", "org.gnome.desktop.a11y.interface", "high-contrast"])
        .output()
        && out.status.success()
        && String::from_utf8_lossy(&out.stdout).trim() == "true"
    {
        return ColorScheme::HighContrast;
    }

    // 2. XDG Desktop Portal `org.freedesktop.appearance` `color-scheme`.
    if let Some(raw) = read_portal_setting("org.freedesktop.appearance", "color-scheme")
        && let Some(scheme) = parse_portal_color_scheme(&raw)
    {
        return scheme;
    }

    // 3. GNOME / GTK gsettings `color-scheme` and `gtk-theme`.
    if let Ok(out) = std::process::Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "color-scheme"])
        .output()
        && out.status.success()
        && let Some(scheme) = parse_gsettings_color_scheme(&String::from_utf8_lossy(&out.stdout))
    {
        return scheme;
    }

    // 4. Explicit `GTK_THEME` environment variable.
    if let Ok(gtk_theme) = std::env::var("GTK_THEME")
        && let Some(scheme) = parse_theme_name_color_scheme(&gtk_theme)
    {
        return scheme;
    }

    // 5. GTK `settings.ini` and KDE `kdeglobals`.
    for root in linux_config_roots() {
        for rel in ["gtk-4.0/settings.ini", "gtk-3.0/settings.ini"] {
            if let Ok(content) = std::fs::read_to_string(root.join(rel))
                && let Some(scheme) = parse_gtk_settings_color_scheme(&content)
            {
                return scheme;
            }
        }
        if let Ok(content) = std::fs::read_to_string(root.join("kdeglobals")) {
            for line in content.lines() {
                if let Some((k, v)) = line.trim().split_once('=')
                    && k.trim().eq_ignore_ascii_case("ColorScheme")
                    && let Some(scheme) = parse_theme_name_color_scheme(v)
                {
                    return scheme;
                }
            }
        }
    }

    ColorScheme::Dark
}

#[cfg(target_os = "macos")]
fn detect_macos_color_scheme() -> ColorScheme {
    if let Ok(out) = std::process::Command::new("defaults")
        .args(["read", "com.apple.universalaccess", "increaseContrast"])
        .output()
        && out.status.success()
        && String::from_utf8_lossy(&out.stdout).trim() == "1"
    {
        return ColorScheme::HighContrast;
    }

    if let Ok(out) = std::process::Command::new("defaults")
        .args(["read", "-g", "AppleInterfaceStyle"])
        .output()
        && out.status.success()
        && String::from_utf8_lossy(&out.stdout)
            .trim()
            .eq_ignore_ascii_case("dark")
    {
        return ColorScheme::Dark;
    }
    ColorScheme::Light
}

#[cfg(target_os = "windows")]
fn detect_windows_reduced_motion() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    };

    let mut animations_enabled: i32 = 1;
    // SAFETY: `animations_enabled` is a valid BOOL-sized output buffer for `SPI_GETCLIENTAREAANIMATION`.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&mut animations_enabled as *mut i32).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    ok.is_ok() && animations_enabled == 0
}

#[cfg(target_os = "windows")]
fn detect_windows_color_scheme() -> ColorScheme {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    };
    use windows::core::PCWSTR;

    #[repr(C)]
    struct HighContrastW {
        cb_size: u32,
        dw_flags: u32,
        lpsz_default_scheme: *mut u16,
    }
    const HCF_HIGHCONTRASTON: u32 = 0x0000_0001;

    let mut hc = HighContrastW {
        cb_size: std::mem::size_of::<HighContrastW>() as u32,
        dw_flags: 0,
        lpsz_default_scheme: std::ptr::null_mut(),
    };
    // SAFETY: `HighContrastW` matches Win32 `HIGHCONTRASTW` layout with `cb_size` initialized.
    if unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cb_size,
            Some((&mut hc as *mut HighContrastW).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .is_ok()
        && (hc.dw_flags & HCF_HIGHCONTRASTON) != 0
    {
        return ColorScheme::HighContrast;
    }

    let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let value_name: Vec<u16> = "AppsUseLightTheme"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut light_val: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: Valid NUL-terminated UTF-16 registry paths and DWORD output buffer.
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR::from_raw(subkey.as_ptr()),
            PCWSTR::from_raw(value_name.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut light_val as *mut u32).cast()),
            Some(&mut size),
        )
    };
    if rc == ERROR_SUCCESS {
        if light_val == 0 {
            ColorScheme::Dark
        } else {
            ColorScheme::Light
        }
    } else {
        ColorScheme::Dark
    }
}

#[cfg(target_os = "windows")]
fn detect_windows_iana_timezone() -> Option<String> {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    use windows::core::PCWSTR;

    let subkey: Vec<u16> = "SYSTEM\\CurrentControlSet\\Control\\TimeZoneInformation"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let value_name: Vec<u16> = "TimeZoneKeyName"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut buf = [0u16; 128];
    let mut size = std::mem::size_of_val(&buf) as u32;
    // SAFETY: Valid NUL-terminated UTF-16 key/value names and output buffer.
    let rc = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            PCWSTR::from_raw(subkey.as_ptr()),
            PCWSTR::from_raw(value_name.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if rc != ERROR_SUCCESS {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let win_name = String::from_utf16_lossy(&buf[..len]);
    windows_tz_to_iana(win_name.trim()).map(str::to_string)
}

/// Maps common Windows `TimeZoneKeyName` identifiers to IANA timezone IDs.
pub fn windows_tz_to_iana(win_name: &str) -> Option<&'static str> {
    match win_name {
        "UTC" | "Coordinated Universal Time" => Some("UTC"),
        "GMT Standard Time" => Some("Europe/London"),
        "Romance Standard Time" => Some("Europe/Paris"),
        "W. Europe Standard Time" => Some("Europe/Berlin"),
        "Central European Standard Time" => Some("Europe/Warsaw"),
        "Central Europe Standard Time" => Some("Europe/Budapest"),
        "E. Europe Standard Time" => Some("Europe/Chisinau"),
        "FLE Standard Time" => Some("Europe/Kyiv"),
        "GTB Standard Time" => Some("Europe/Bucharest"),
        "Russian Standard Time" => Some("Europe/Moscow"),
        "Turkey Standard Time" => Some("Europe/Istanbul"),
        "Eastern Standard Time" => Some("America/New_York"),
        "Central Standard Time" => Some("America/Chicago"),
        "Mountain Standard Time" => Some("America/Denver"),
        "US Mountain Standard Time" => Some("America/Phoenix"),
        "Pacific Standard Time" => Some("America/Los_Angeles"),
        "Alaskan Standard Time" => Some("America/Anchorage"),
        "Hawaiian Standard Time" => Some("Pacific/Honolulu"),
        "Atlantic Standard Time" => Some("America/Halifax"),
        "E. South America Standard Time" => Some("America/Sao_Paulo"),
        "Argentina Standard Time" => Some("America/Argentina/Buenos_Aires"),
        "Central Standard Time (Mexico)" => Some("America/Mexico_City"),
        "India Standard Time" => Some("Asia/Kolkata"),
        "China Standard Time" => Some("Asia/Shanghai"),
        "Taipei Standard Time" => Some("Asia/Taipei"),
        "Singapore Standard Time" => Some("Asia/Singapore"),
        "Tokyo Standard Time" => Some("Asia/Tokyo"),
        "Korea Standard Time" => Some("Asia/Seoul"),
        "SE Asia Standard Time" => Some("Asia/Bangkok"),
        "Arabian Standard Time" => Some("Asia/Dubai"),
        "Israel Standard Time" => Some("Asia/Jerusalem"),
        "AUS Eastern Standard Time" => Some("Australia/Sydney"),
        "AUS Central Standard Time" => Some("Australia/Darwin"),
        "W. Australia Standard Time" => Some("Australia/Perth"),
        "New Zealand Standard Time" => Some("Pacific/Auckland"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_zoneinfo_and_iana_timezone_strings() {
        assert_eq!(
            parse_zoneinfo_path(Path::new("../usr/share/zoneinfo/Europe/Paris")),
            Some("Europe/Paris".into())
        );
        assert_eq!(
            parse_zoneinfo_path(Path::new("/usr/share/zoneinfo/posix/America/New_York")),
            Some("America/New_York".into())
        );
        assert_eq!(
            parse_zoneinfo_path(Path::new("/var/db/timezone/zoneinfo/Asia/Tokyo")),
            Some("Asia/Tokyo".into())
        );
        assert_eq!(
            parse_iana_timezone_str("# comment\n  America/Argentina/Buenos_Aires  \n"),
            Some("America/Argentina/Buenos_Aires".into())
        );
        assert_eq!(parse_iana_timezone_str("UTC"), Some("UTC".into()));
        assert_eq!(parse_tz_env(":Europe/Berlin"), Some("Europe/Berlin".into()));
        assert_eq!(
            parse_tz_env(":/usr/share/zoneinfo/Pacific/Auckland"),
            Some("Pacific/Auckland".into())
        );
        assert_eq!(parse_iana_timezone_str("../etc/passwd"), None);
        assert_eq!(parse_iana_timezone_str("EST5EDT"), None);
        assert_eq!(windows_tz_to_iana("Romance Standard Time"), Some("Europe/Paris"));
    }

    #[test]
    fn color_scheme_and_reduced_motion_parsers() {
        assert_eq!(
            parse_portal_color_scheme("(<uint32 1>,)"),
            Some(ColorScheme::Dark)
        );
        assert_eq!(
            parse_portal_color_scheme("(<uint32 2>,)"),
            Some(ColorScheme::Light)
        );
        assert_eq!(parse_portal_color_scheme("(<uint32 0>,)"), None);

        assert_eq!(
            parse_gsettings_color_scheme("'prefer-dark'\n"),
            Some(ColorScheme::Dark)
        );
        assert_eq!(
            parse_gsettings_color_scheme("'prefer-light'\n"),
            Some(ColorScheme::Light)
        );
        assert_eq!(parse_gsettings_color_scheme("'default'\n"), None);

        assert_eq!(
            parse_theme_name_color_scheme("Adwaita:dark"),
            Some(ColorScheme::Dark)
        );
        assert_eq!(
            parse_theme_name_color_scheme("HighContrastInverse"),
            Some(ColorScheme::HighContrast)
        );
        assert_eq!(
            parse_theme_name_color_scheme("Breeze-Light"),
            Some(ColorScheme::Light)
        );

        let gtk_dark = "[Settings]\ngtk-application-prefer-dark-theme=1\ngtk-enable-animations=0\n";
        assert_eq!(parse_gtk_settings_color_scheme(gtk_dark), Some(ColorScheme::Dark));
        assert_eq!(parse_gtk_reduced_motion(gtk_dark), Some(true));

        let gtk_hc = "[Settings]\ngtk-theme-name=HighContrast\ngtk-enable-animations=true\n";
        assert_eq!(
            parse_gtk_settings_color_scheme(gtk_hc),
            Some(ColorScheme::HighContrast)
        );
        assert_eq!(parse_gtk_reduced_motion(gtk_hc), Some(false));

        assert_eq!(
            parse_kde_reduced_motion("[KDE]\nAnimationDurationFactor=0\n"),
            Some(true)
        );
        assert_eq!(
            parse_kde_reduced_motion("[KDE]\nAnimationDurationFactor=1\n"),
            Some(false)
        );
    }

    #[test]
    fn live_os_queries_return_valid_values() {
        let tz = local_iana_timezone();
        assert!(!tz.is_empty());
        assert!(parse_iana_timezone_str(&tz).is_some());

        let label = default_device_label();
        assert!(!label.is_empty());
        assert_eq!(label, label.trim());

        let _scheme = system_color_scheme();
        let _reduced = is_system_reduced_motion();
        assert_eq!(classify_smallest_width_dp(Some(720)), DeviceFormFactor::Tablet);
        assert_eq!(classify_smallest_width_dp(Some(412)), DeviceFormFactor::Phone);
        assert_eq!(classify_smallest_width_dp(None), DeviceFormFactor::Phone);
    }
}
