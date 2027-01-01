//! Cross-platform clipboard access for text, RGBA images, and file URI lists.

use std::path::PathBuf;

use crate::PlatformError;

/// Raw RGBA8 image payload exchanged with the system clipboard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardImage {
    /// Image width in pixels.
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
    /// Packed 8-bit-per-channel RGBA pixels (`width * height * 4` bytes).
    pub rgba: Vec<u8>,
}

impl ClipboardImage {
    /// Constructs a validated RGBA8 clipboard image.
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Result<Self, PlatformError> {
        let expected = Self::expected_byte_len(width, height)?;
        if rgba.len() != expected {
            return Err(PlatformError::InvalidInput(format!(
                "clipboard image buffer length mismatch: expected {expected} bytes for {width}x{height}, got {}",
                rgba.len()
            )));
        }
        Ok(Self {
            width,
            height,
            rgba,
        })
    }

    /// Returns the expected RGBA8 byte length for `(width, height)`, rejecting empty or overflowing sizes.
    pub fn expected_byte_len(width: u32, height: u32) -> Result<usize, PlatformError> {
        if width == 0 || height == 0 {
            return Err(PlatformError::InvalidInput(
                "clipboard image dimensions must be non-zero".into(),
            ));
        }
        (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or_else(|| PlatformError::InvalidInput("clipboard image dimensions overflow".into()))
    }

    /// Returns `true` when `width > 0`, `height > 0`, and `rgba.len() == width * height * 4`.
    pub fn is_valid(&self) -> bool {
        Self::expected_byte_len(self.width, self.height)
            .map(|expected| self.rgba.len() == expected)
            .unwrap_or(false)
    }

    /// Encodes this RGBA8 image to PNG bytes.
    #[cfg(feature = "clipboard")]
    pub fn to_png(&self) -> Result<Vec<u8>, PlatformError> {
        use image::ImageEncoder;
        use image::codecs::png::PngEncoder;

        let expected = Self::expected_byte_len(self.width, self.height)?;
        if self.rgba.len() != expected {
            return Err(PlatformError::InvalidInput(
                "clipboard image buffer length does not match dimensions".into(),
            ));
        }
        let mut out = Vec::with_capacity((expected / 4).max(1024));
        let encoder = PngEncoder::new(&mut out);
        encoder
            .write_image(
                &self.rgba,
                self.width,
                self.height,
                image::ExtendedColorType::Rgba8,
            )
            .map_err(|e| PlatformError::Backend(format!("PNG encode failed: {e}")))?;
        Ok(out)
    }

    /// Decodes a PNG byte buffer into a [`ClipboardImage`].
    #[cfg(feature = "clipboard")]
    pub fn from_png(bytes: &[u8]) -> Result<Self, PlatformError> {
        let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
            .map_err(|e| PlatformError::InvalidInput(format!("PNG decode failed: {e}")))?
            .to_rgba8();
        let (width, height) = img.dimensions();
        Self::new(width, height, img.into_raw())
    }
}

/// Parses an RFC 8089 / `text/uri-list` payload into local filesystem paths.
///
/// Handles:
/// - LF and CRLF line endings
/// - Blank lines and `#` comment lines
/// - Case-insensitive `file://` scheme
/// - Empty (`file:///...`), `localhost` (`file://localhost/...`), and UNC (`file://server/share/...`) authorities
/// - Windows drive-letter paths (`file:///C:/dir/file.txt`, `file:///c|/dir/file.txt`, `file://C:/dir/file.txt`)
/// - Percent-encoded UTF-8 sequences (rejecting embedded NUL bytes)
pub fn parse_file_uri_list(raw: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(path) = parse_single_file_uri(trimmed) {
            out.push(path);
        }
    }
    out
}

fn parse_single_file_uri(uri: &str) -> Option<PathBuf> {
    let prefix = uri.get(..7)?;
    if !prefix.eq_ignore_ascii_case("file://") {
        return None;
    }
    let rest = &uri[7..];
    if rest.is_empty() {
        return None;
    }

    let decoded = if rest.starts_with('/') {
        // Empty authority: file:///path or file:///C:/path
        let path = percent_decode_path(rest)?;
        normalize_windows_drive_prefix(&path)
    } else if let Some(after_localhost) = strip_ascii_prefix(rest, "localhost/") {
        let path = percent_decode_path(&format!("/{after_localhost}"))?;
        normalize_windows_drive_prefix(&path)
    } else if is_windows_drive_start(rest) {
        // Non-standard 2-slash Windows form: file://C:/path or file://C|/path
        let path = percent_decode_path(rest)?;
        normalize_drive_bar(path)
    } else {
        // Non-localhost authority: RFC 8089 UNC / remote host file://server/share/file
        let slash_idx = rest.find('/')?;
        let host = &rest[..slash_idx];
        let path = percent_decode_path(&rest[slash_idx..])?;
        if host.is_empty() || host.contains('\0') {
            return None;
        }
        format!("//{host}{path}")
    };

    if decoded.is_empty() {
        None
    } else {
        Some(PathBuf::from(decoded))
    }
}

fn strip_ascii_prefix<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let head = s.get(..prefix.len())?;
    if head.eq_ignore_ascii_case(prefix) {
        Some(&s[prefix.len()..])
    } else {
        None
    }
}

fn is_windows_drive_start(s: &str) -> bool {
    let bytes = s.as_bytes();
    bytes.len() >= 2
        && bytes[0].is_ascii_alphabetic()
        && matches!(bytes[1], b':' | b'|')
        && (bytes.len() == 2 || matches!(bytes[2], b'/' | b'\\'))
}

fn normalize_drive_bar(mut path: String) -> String {
    let bytes = path.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b'|' {
        path.replace_range(1..2, ":");
    }
    path
}

fn normalize_windows_drive_prefix(path: &str) -> String {
    if let Some(after_slash) = path.strip_prefix('/')
        && is_windows_drive_start(after_slash)
    {
        return normalize_drive_bar(after_slash.to_string());
    }
    path.to_string()
}

fn percent_decode_path(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            let decoded = (hi << 4) | lo;
            if decoded == 0 {
                return None;
            }
            out.push(decoded);
            i += 3;
            continue;
        }
        if bytes[i] == 0 {
            return None;
        }
        out.push(bytes[i]);
        i += 1;
    }
    Some(String::from_utf8_lossy(&out).into_owned())
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Reads plain UTF-8 text from the OS clipboard, returning `None` if unavailable or empty.
pub fn clipboard_get_text() -> Option<String> {
    #[cfg(all(
        feature = "clipboard",
        any(target_os = "linux", target_os = "windows", target_os = "macos")
    ))]
    {
        if let Ok(mut cb) = arboard::Clipboard::new()
            && let Ok(text) = cb.get_text()
            && !text.is_empty()
        {
            return Some(text);
        }
        #[cfg(target_os = "linux")]
        if let Some(text) = read_wayland_clipboard_text() {
            return Some(text);
        }
        None
    }
    #[cfg(all(feature = "clipboard", feature = "android", target_os = "android"))]
    {
        crate::android::get_clipboard_text()
    }
    #[cfg(all(feature = "clipboard", feature = "ios", target_os = "ios"))]
    {
        crate::ios::get_clipboard_text()
    }
    #[cfg(not(any(
        all(
            feature = "clipboard",
            any(target_os = "linux", target_os = "windows", target_os = "macos")
        ),
        all(feature = "clipboard", feature = "android", target_os = "android"),
        all(feature = "clipboard", feature = "ios", target_os = "ios")
    )))]
    {
        None
    }
}

/// Writes plain UTF-8 text to the OS clipboard.
pub fn clipboard_set_text(text: &str) -> Result<(), PlatformError> {
    #[cfg(all(
        feature = "clipboard",
        any(target_os = "linux", target_os = "windows", target_os = "macos")
    ))]
    {
        let mut cb = arboard::Clipboard::new()
            .map_err(|e| PlatformError::Backend(format!("clipboard unavailable: {e}")))?;
        cb.set_text(text.to_string())
            .map_err(|e| PlatformError::Backend(format!("clipboard text write failed: {e}")))
    }
    #[cfg(all(feature = "clipboard", feature = "android", target_os = "android"))]
    {
        crate::android::set_clipboard_text(text)
    }
    #[cfg(all(feature = "clipboard", feature = "ios", target_os = "ios"))]
    {
        crate::ios::set_clipboard_text(text)
    }
    #[cfg(not(any(
        all(
            feature = "clipboard",
            any(target_os = "linux", target_os = "windows", target_os = "macos")
        ),
        all(feature = "clipboard", feature = "android", target_os = "android"),
        all(feature = "clipboard", feature = "ios", target_os = "ios")
    )))]
    {
        let _ = text;
        Err(PlatformError::Unsupported(
            "clipboard text write is unsupported on this target or feature set",
        ))
    }
}

/// Reads an RGBA8 image from the OS clipboard, returning `None` if no image is available.
pub fn clipboard_get_image() -> Option<ClipboardImage> {
    #[cfg(all(
        feature = "clipboard",
        any(target_os = "linux", target_os = "windows", target_os = "macos")
    ))]
    {
        if let Ok(mut cb) = arboard::Clipboard::new()
            && let Ok(img) = cb.get_image()
            && let (Ok(w), Ok(h)) = (u32::try_from(img.width), u32::try_from(img.height))
            && let Ok(out) = ClipboardImage::new(w, h, img.bytes.into_owned())
        {
            return Some(out);
        }
        #[cfg(target_os = "linux")]
        if let Some(img) = read_wayland_clipboard_image() {
            return Some(img);
        }
        None
    }
    #[cfg(all(feature = "clipboard", feature = "android", target_os = "android"))]
    {
        crate::android::get_clipboard_image()
    }
    #[cfg(all(feature = "clipboard", feature = "ios", target_os = "ios"))]
    {
        crate::ios::get_clipboard_image()
    }
    #[cfg(not(any(
        all(
            feature = "clipboard",
            any(target_os = "linux", target_os = "windows", target_os = "macos")
        ),
        all(feature = "clipboard", feature = "android", target_os = "android"),
        all(feature = "clipboard", feature = "ios", target_os = "ios")
    )))]
    {
        None
    }
}

/// Writes an RGBA8 image to the OS clipboard.
pub fn clipboard_set_image(image: &ClipboardImage) -> Result<(), PlatformError> {
    let expected = ClipboardImage::expected_byte_len(image.width, image.height)?;
    if image.rgba.len() != expected {
        return Err(PlatformError::InvalidInput(format!(
            "clipboard image buffer length mismatch: expected {expected}, got {}",
            image.rgba.len()
        )));
    }

    #[cfg(all(
        feature = "clipboard",
        any(target_os = "linux", target_os = "windows", target_os = "macos")
    ))]
    {
        let mut cb = arboard::Clipboard::new()
            .map_err(|e| PlatformError::Backend(format!("clipboard unavailable: {e}")))?;
        cb.set_image(arboard::ImageData {
            width: image.width as usize,
            height: image.height as usize,
            bytes: std::borrow::Cow::Borrowed(&image.rgba),
        })
        .map_err(|e| PlatformError::Backend(format!("clipboard image write failed: {e}")))
    }
    #[cfg(all(feature = "clipboard", feature = "android", target_os = "android"))]
    {
        crate::android::set_clipboard_image(image)
    }
    #[cfg(all(feature = "clipboard", feature = "ios", target_os = "ios"))]
    {
        crate::ios::set_clipboard_image(image)
    }
    #[cfg(not(any(
        all(
            feature = "clipboard",
            any(target_os = "linux", target_os = "windows", target_os = "macos")
        ),
        all(feature = "clipboard", feature = "android", target_os = "android"),
        all(feature = "clipboard", feature = "ios", target_os = "ios")
    )))]
    {
        Err(PlatformError::Unsupported(
            "clipboard image write is unsupported on this target or feature set",
        ))
    }
}

/// Reads copied filesystem paths from the OS clipboard (empty if none are present).
pub fn clipboard_get_files() -> Vec<PathBuf> {
    #[cfg(all(
        feature = "clipboard",
        any(target_os = "linux", target_os = "windows", target_os = "macos")
    ))]
    {
        if let Ok(mut cb) = arboard::Clipboard::new()
            && let Ok(files) = cb.get().file_list()
            && !files.is_empty()
        {
            return files;
        }
        #[cfg(target_os = "linux")]
        if let Some(files) = read_linux_clipboard_file_uris() {
            return files;
        }
        Vec::new()
    }
    #[cfg(all(feature = "clipboard", feature = "android", target_os = "android"))]
    {
        crate::android::get_clipboard_files()
    }
    #[cfg(not(any(
        all(
            feature = "clipboard",
            any(target_os = "linux", target_os = "windows", target_os = "macos")
        ),
        all(feature = "clipboard", feature = "android", target_os = "android")
    )))]
    {
        Vec::new()
    }
}

#[cfg(all(feature = "clipboard", target_os = "linux"))]
fn read_wayland_clipboard_text() -> Option<String> {
    use std::process::Command;

    std::env::var_os("WAYLAND_DISPLAY")?;
    let out = Command::new("wl-paste")
        .args(["--no-newline", "--type", "text/plain"])
        .output()
        .ok()?;
    if !out.status.success() || out.stdout.is_empty() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    (!text.is_empty()).then_some(text)
}

#[cfg(all(feature = "clipboard", target_os = "linux"))]
fn read_wayland_clipboard_image() -> Option<ClipboardImage> {
    use std::process::Command;

    std::env::var_os("WAYLAND_DISPLAY")?;
    let types_out = Command::new("wl-paste").arg("--list-types").output().ok()?;
    if !types_out.status.success() {
        return None;
    }
    let types = String::from_utf8_lossy(&types_out.stdout);
    if !types.lines().any(|line| line.trim() == "image/png") {
        return None;
    }
    let out = Command::new("wl-paste")
        .args(["--no-newline", "--type", "image/png"])
        .output()
        .ok()?;
    if !out.status.success() || out.stdout.is_empty() {
        return None;
    }
    ClipboardImage::from_png(&out.stdout).ok()
}

#[cfg(all(feature = "clipboard", target_os = "linux"))]
fn read_linux_clipboard_file_uris() -> Option<Vec<PathBuf>> {
    use std::process::Command;

    if std::env::var_os("WAYLAND_DISPLAY").is_some()
        && let Ok(types_out) = Command::new("wl-paste").arg("--list-types").output()
        && types_out.status.success()
    {
        let types = String::from_utf8_lossy(&types_out.stdout);
        if types.lines().any(|line| line.trim() == "text/uri-list")
            && let Ok(out) = Command::new("wl-paste")
                .args(["--no-newline", "--type", "text/uri-list"])
                .output()
            && out.status.success()
        {
            let paths = parse_file_uri_list(&String::from_utf8_lossy(&out.stdout));
            if !paths.is_empty() {
                return Some(paths);
            }
        }
    }

    if std::env::var_os("DISPLAY").is_some()
        && let Ok(out) = Command::new("xclip")
            .args(["-selection", "clipboard", "-o", "-t", "text/uri-list"])
            .output()
        && out.status.success()
    {
        let paths = parse_file_uri_list(&String::from_utf8_lossy(&out.stdout));
        if !paths.is_empty() {
            return Some(paths);
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_file_uri_list_handles_unix_percent_decoding_comments_and_crlf() {
        let raw = "# copied from file manager\r\n\r\n\
            file:///home/user/My%20Photo%20(1).png\r\n\
            file://localhost/tmp/caf%C3%A9%231.pdf\r\n\
            FILE:///var/log/test%2520.txt\n\
            https://example.com/ignored\r\n\
            not-a-uri\r\n\
               # indented comment\r\n";

        let paths = parse_file_uri_list(raw);
        assert_eq!(
            paths,
            vec![
                PathBuf::from("/home/user/My Photo (1).png"),
                PathBuf::from("/tmp/café#1.pdf"),
                PathBuf::from("/var/log/test%20.txt"),
            ]
        );
    }

    #[test]
    fn parse_file_uri_list_handles_windows_drive_and_unc_paths() {
        let raw = "\
            file:///C:/Users/Alice/My%20Docs/report.pdf\r\n\
            file://localhost/D:/Media/clip%201.mp4\r\n\
            file:///e|/Legacy/data.bin\r\n\
            file://C:/TwoSlash/note.txt\r\n\
            file://fileserver/share/folder%20a/file.txt\r\n";

        let paths = parse_file_uri_list(raw);
        assert_eq!(
            paths,
            vec![
                PathBuf::from("C:/Users/Alice/My Docs/report.pdf"),
                PathBuf::from("D:/Media/clip 1.mp4"),
                PathBuf::from("e:/Legacy/data.bin"),
                PathBuf::from("C:/TwoSlash/note.txt"),
                PathBuf::from("//fileserver/share/folder a/file.txt"),
            ]
        );
    }

    #[test]
    fn parse_file_uri_list_rejects_nul_bytes_and_preserves_malformed_percent() {
        let raw = "file:///tmp/bad%00name.txt\nfile:///tmp/100%ZZok.txt\n";
        let paths = parse_file_uri_list(raw);
        assert_eq!(paths, vec![PathBuf::from("/tmp/100%ZZok.txt")]);
    }

    #[test]
    fn clipboard_image_validation_rejects_bad_dimensions_and_lengths() {
        assert!(ClipboardImage::new(0, 10, vec![]).is_err());
        assert!(ClipboardImage::new(10, 0, vec![]).is_err());
        assert!(ClipboardImage::new(2, 2, vec![0; 15]).is_err());
        assert!(ClipboardImage::new(u32::MAX, u32::MAX, vec![]).is_err());

        let ok = ClipboardImage::new(2, 2, vec![255; 16]).expect("valid image");
        assert!(ok.is_valid());
    }

    #[cfg(feature = "clipboard")]
    #[test]
    fn clipboard_image_png_roundtrips() {
        let rgba = vec![
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 250, 210, 120, 255,
        ];
        let img = ClipboardImage::new(2, 2, rgba.clone()).unwrap();
        let png = img.to_png().expect("encode png");
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        let decoded = ClipboardImage::from_png(&png).expect("decode png");
        assert_eq!(decoded, img);
    }

    #[test]
    fn clipboard_set_image_rejects_invalid_before_touching_os() {
        let bad = ClipboardImage {
            width: 2,
            height: 2,
            rgba: vec![0; 4],
        };
        assert!(matches!(
            clipboard_set_image(&bad),
            Err(PlatformError::InvalidInput(_))
        ));
    }

    #[test]
    fn clipboard_reads_gracefully_without_panicking_in_headless_env() {
        let _ = clipboard_get_text();
        let _ = clipboard_get_image();
        let _ = clipboard_get_files();
    }
}
