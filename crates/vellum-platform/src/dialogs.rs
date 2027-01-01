//! Cross-platform file and folder picker dialogs (sync + non-blocking callback APIs).

use std::path::{Path, PathBuf};

use crate::PlatformError;

/// Extension filter displayed in native file dialogs.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FileFilter {
    /// Human-readable filter label (e.g. `"Images"`).
    pub name: String,
    /// Lowercase file extensions without leading dots (e.g. `["png", "jpg"]`).
    pub extensions: Vec<String>,
}

impl FileFilter {
    /// Creates a new [`FileFilter`], normalizing extensions by trimming whitespace and leading dots.
    pub fn new(
        name: impl Into<String>,
        extensions: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Self {
        let exts = extensions
            .into_iter()
            .filter_map(|ext| {
                let cleaned = ext.as_ref().trim().trim_start_matches('.');
                (!cleaned.is_empty()).then(|| cleaned.to_string())
            })
            .collect();
        Self {
            name: name.into(),
            extensions: exts,
        }
    }
}

/// Opens a synchronous native single-file picker dialog.
pub fn pick_file(
    title: Option<&str>,
    filters: &[FileFilter],
    start_dir: Option<&Path>,
) -> Result<Option<PathBuf>, PlatformError> {
    #[cfg(all(feature = "dialogs", target_os = "linux"))]
    {
        let title = title.map(str::to_string);
        let filters = filters.to_vec();
        let start_dir = start_dir.map(Path::to_path_buf);
        Ok(run_portal_future(async move {
            let dialog = build_async_dialog(title.as_deref(), &filters, start_dir.as_deref(), None);
            dialog.pick_file().await.map(PathBuf::from)
        }))
    }
    #[cfg(all(feature = "dialogs", any(target_os = "windows", target_os = "macos")))]
    {
        let dialog = build_sync_dialog(title, filters, start_dir, None);
        Ok(dialog.pick_file())
    }
    #[cfg(not(all(
        feature = "dialogs",
        any(target_os = "linux", target_os = "windows", target_os = "macos")
    )))]
    {
        let _ = (title, filters, start_dir);
        Err(PlatformError::Unsupported(
            "synchronous file picker is unsupported on this target or feature set; use pick_file_async on mobile",
        ))
    }
}

/// Opens a synchronous native multi-file picker dialog.
pub fn pick_files(
    title: Option<&str>,
    filters: &[FileFilter],
    start_dir: Option<&Path>,
) -> Result<Vec<PathBuf>, PlatformError> {
    #[cfg(all(feature = "dialogs", target_os = "linux"))]
    {
        let title = title.map(str::to_string);
        let filters = filters.to_vec();
        let start_dir = start_dir.map(Path::to_path_buf);
        Ok(run_portal_future(async move {
            let dialog = build_async_dialog(title.as_deref(), &filters, start_dir.as_deref(), None);
            dialog
                .pick_files()
                .await
                .map(|handles| handles.into_iter().map(PathBuf::from).collect())
                .unwrap_or_default()
        }))
    }
    #[cfg(all(feature = "dialogs", any(target_os = "windows", target_os = "macos")))]
    {
        let dialog = build_sync_dialog(title, filters, start_dir, None);
        Ok(dialog.pick_files().unwrap_or_default())
    }
    #[cfg(not(all(
        feature = "dialogs",
        any(target_os = "linux", target_os = "windows", target_os = "macos")
    )))]
    {
        let _ = (title, filters, start_dir);
        Err(PlatformError::Unsupported(
            "synchronous multi-file picker is unsupported on this target or feature set; use pick_files_async on mobile",
        ))
    }
}

/// Opens a synchronous native folder picker dialog.
pub fn pick_folder(
    title: Option<&str>,
    start_dir: Option<&Path>,
) -> Result<Option<PathBuf>, PlatformError> {
    #[cfg(all(feature = "dialogs", target_os = "linux"))]
    {
        let title = title.map(str::to_string);
        let start_dir = start_dir.map(Path::to_path_buf);
        Ok(run_portal_future(async move {
            let dialog = build_async_dialog(title.as_deref(), &[], start_dir.as_deref(), None);
            dialog.pick_folder().await.map(PathBuf::from)
        }))
    }
    #[cfg(all(feature = "dialogs", any(target_os = "windows", target_os = "macos")))]
    {
        let dialog = build_sync_dialog(title, &[], start_dir, None);
        Ok(dialog.pick_folder())
    }
    #[cfg(not(all(
        feature = "dialogs",
        any(target_os = "linux", target_os = "windows", target_os = "macos")
    )))]
    {
        let _ = (title, start_dir);
        Err(PlatformError::Unsupported(
            "synchronous folder picker is unsupported on this target or feature set; use pick_folder_async on mobile",
        ))
    }
}

/// Opens a synchronous native save-file dialog.
pub fn save_file(
    title: Option<&str>,
    default_name: Option<&str>,
    filters: &[FileFilter],
    start_dir: Option<&Path>,
) -> Result<Option<PathBuf>, PlatformError> {
    #[cfg(all(feature = "dialogs", target_os = "linux"))]
    {
        let title = title.map(str::to_string);
        let default_name = default_name.map(str::to_string);
        let filters = filters.to_vec();
        let start_dir = start_dir.map(Path::to_path_buf);
        Ok(run_portal_future(async move {
            let dialog = build_async_dialog(
                title.as_deref(),
                &filters,
                start_dir.as_deref(),
                default_name.as_deref(),
            );
            dialog.save_file().await.map(PathBuf::from)
        }))
    }
    #[cfg(all(feature = "dialogs", any(target_os = "windows", target_os = "macos")))]
    {
        let dialog = build_sync_dialog(title, filters, start_dir, default_name);
        Ok(dialog.save_file())
    }
    #[cfg(not(all(
        feature = "dialogs",
        any(target_os = "linux", target_os = "windows", target_os = "macos")
    )))]
    {
        let _ = (title, default_name, filters, start_dir);
        Err(PlatformError::Unsupported(
            "synchronous save dialog is unsupported on this target or feature set; use save_file_async on mobile",
        ))
    }
}

/// Launches a non-blocking native single-file picker and invokes `on_done` upon completion.
pub fn pick_file_async<F>(
    title: Option<String>,
    filters: Vec<FileFilter>,
    start_dir: Option<PathBuf>,
    on_done: F,
) where
    F: FnOnce(Result<Option<PathBuf>, PlatformError>) + Send + 'static,
{
    #[cfg(all(
        feature = "dialogs",
        any(target_os = "linux", target_os = "windows", target_os = "macos")
    ))]
    {
        spawn_dialog_thread(move || {
            let res = pick_file(title.as_deref(), &filters, start_dir.as_deref());
            on_done(res);
        });
    }
    #[cfg(all(feature = "dialogs", feature = "android", target_os = "android"))]
    {
        let _ = (title, start_dir);
        crate::android::pick_file_async(&filters, on_done);
    }
    #[cfg(all(feature = "dialogs", feature = "ios", target_os = "ios"))]
    {
        let _ = (title, start_dir);
        crate::ios::pick_file_async(&filters, on_done);
    }
    #[cfg(not(any(
        all(
            feature = "dialogs",
            any(target_os = "linux", target_os = "windows", target_os = "macos")
        ),
        all(feature = "dialogs", feature = "android", target_os = "android"),
        all(feature = "dialogs", feature = "ios", target_os = "ios")
    )))]
    {
        let _ = (title, filters, start_dir);
        on_done(Err(PlatformError::Unsupported(
            "file picker is unsupported on this target or feature set",
        )));
    }
}

/// Launches a non-blocking native multi-file picker and invokes `on_done` upon completion.
pub fn pick_files_async<F>(
    title: Option<String>,
    filters: Vec<FileFilter>,
    start_dir: Option<PathBuf>,
    on_done: F,
) where
    F: FnOnce(Result<Vec<PathBuf>, PlatformError>) + Send + 'static,
{
    #[cfg(all(
        feature = "dialogs",
        any(target_os = "linux", target_os = "windows", target_os = "macos")
    ))]
    {
        spawn_dialog_thread(move || {
            let res = pick_files(title.as_deref(), &filters, start_dir.as_deref());
            on_done(res);
        });
    }
    #[cfg(all(feature = "dialogs", feature = "android", target_os = "android"))]
    {
        let _ = (title, start_dir);
        crate::android::pick_files_async(&filters, on_done);
    }
    #[cfg(all(feature = "dialogs", feature = "ios", target_os = "ios"))]
    {
        let _ = (title, start_dir);
        crate::ios::pick_files_async(&filters, on_done);
    }
    #[cfg(not(any(
        all(
            feature = "dialogs",
            any(target_os = "linux", target_os = "windows", target_os = "macos")
        ),
        all(feature = "dialogs", feature = "android", target_os = "android"),
        all(feature = "dialogs", feature = "ios", target_os = "ios")
    )))]
    {
        let _ = (title, filters, start_dir);
        on_done(Err(PlatformError::Unsupported(
            "multi-file picker is unsupported on this target or feature set",
        )));
    }
}

/// Launches a non-blocking native folder picker and invokes `on_done` upon completion.
pub fn pick_folder_async<F>(title: Option<String>, start_dir: Option<PathBuf>, on_done: F)
where
    F: FnOnce(Result<Option<PathBuf>, PlatformError>) + Send + 'static,
{
    #[cfg(all(
        feature = "dialogs",
        any(target_os = "linux", target_os = "windows", target_os = "macos")
    ))]
    {
        spawn_dialog_thread(move || {
            let res = pick_folder(title.as_deref(), start_dir.as_deref());
            on_done(res);
        });
    }
    #[cfg(all(feature = "dialogs", feature = "android", target_os = "android"))]
    {
        let _ = (title, start_dir);
        crate::android::pick_folder_async(on_done);
    }
    #[cfg(all(feature = "dialogs", feature = "ios", target_os = "ios"))]
    {
        let _ = (title, start_dir);
        crate::ios::pick_folder_async(on_done);
    }
    #[cfg(not(any(
        all(
            feature = "dialogs",
            any(target_os = "linux", target_os = "windows", target_os = "macos")
        ),
        all(feature = "dialogs", feature = "android", target_os = "android"),
        all(feature = "dialogs", feature = "ios", target_os = "ios")
    )))]
    {
        let _ = (title, start_dir);
        on_done(Err(PlatformError::Unsupported(
            "folder picker is unsupported on this target or feature set",
        )));
    }
}

/// Launches a non-blocking native save-file dialog and invokes `on_done` upon completion.
pub fn save_file_async<F>(
    title: Option<String>,
    default_name: Option<String>,
    filters: Vec<FileFilter>,
    start_dir: Option<PathBuf>,
    on_done: F,
) where
    F: FnOnce(Result<Option<PathBuf>, PlatformError>) + Send + 'static,
{
    #[cfg(all(
        feature = "dialogs",
        any(target_os = "linux", target_os = "windows", target_os = "macos")
    ))]
    {
        spawn_dialog_thread(move || {
            let res = save_file(
                title.as_deref(),
                default_name.as_deref(),
                &filters,
                start_dir.as_deref(),
            );
            on_done(res);
        });
    }
    #[cfg(all(feature = "dialogs", feature = "android", target_os = "android"))]
    {
        let _ = (title, start_dir);
        crate::android::save_file_async(default_name.as_deref(), &filters, on_done);
    }
    #[cfg(all(feature = "dialogs", feature = "ios", target_os = "ios"))]
    {
        let _ = (title, default_name, filters, start_dir);
        on_done(Err(PlatformError::Unsupported(
            "save_file_async is not exposed via UIDocumentPicker without a source file on iOS",
        )));
    }
    #[cfg(not(any(
        all(
            feature = "dialogs",
            any(target_os = "linux", target_os = "windows", target_os = "macos")
        ),
        all(feature = "dialogs", feature = "android", target_os = "android"),
        all(feature = "dialogs", feature = "ios", target_os = "ios")
    )))]
    {
        let _ = (title, default_name, filters, start_dir);
        on_done(Err(PlatformError::Unsupported(
            "save dialog is unsupported on this target or feature set",
        )));
    }
}

#[cfg(all(
    feature = "dialogs",
    any(target_os = "linux", target_os = "windows", target_os = "macos")
))]
fn spawn_dialog_thread(job: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new()
        .name("vellum-file-dialog".into())
        .spawn(job);
}

#[cfg(all(feature = "dialogs", target_os = "linux"))]
fn build_async_dialog(
    title: Option<&str>,
    filters: &[FileFilter],
    start_dir: Option<&Path>,
    default_name: Option<&str>,
) -> rfd::AsyncFileDialog {
    let mut dialog = rfd::AsyncFileDialog::new();
    if let Some(t) = title {
        dialog = dialog.set_title(t);
    }
    if let Some(dir) = start_dir.filter(|p| p.is_dir()) {
        dialog = dialog.set_directory(dir);
    }
    if let Some(name) = default_name {
        dialog = dialog.set_file_name(name);
    }
    for filter in filters {
        if !filter.extensions.is_empty() {
            let ext_refs: Vec<&str> = filter.extensions.iter().map(String::as_str).collect();
            dialog = dialog.add_filter(&filter.name, &ext_refs);
        }
    }
    dialog
}

#[cfg(all(feature = "dialogs", any(target_os = "windows", target_os = "macos")))]
fn build_sync_dialog(
    title: Option<&str>,
    filters: &[FileFilter],
    start_dir: Option<&Path>,
    default_name: Option<&str>,
) -> rfd::FileDialog {
    let mut dialog = rfd::FileDialog::new();
    if let Some(t) = title {
        dialog = dialog.set_title(t);
    }
    if let Some(dir) = start_dir.filter(|p| p.is_dir()) {
        dialog = dialog.set_directory(dir);
    }
    if let Some(name) = default_name {
        dialog = dialog.set_file_name(name);
    }
    for filter in filters {
        if !filter.extensions.is_empty() {
            let ext_refs: Vec<&str> = filter.extensions.iter().map(String::as_str).collect();
            dialog = dialog.add_filter(&filter.name, &ext_refs);
        }
    }
    dialog
}

/// Runs an `xdg-portal` + `tokio` dialog future safely from either a plain OS thread
/// or an active Tokio runtime without panicking on missing or nested reactors.
#[cfg(all(feature = "dialogs", target_os = "linux"))]
pub(crate) fn run_portal_future<T: Send + 'static>(
    fut: impl std::future::Future<Output = T> + Send + 'static,
) -> T {
    if tokio::runtime::Handle::try_current().is_ok() {
        std::thread::Builder::new()
            .name("vellum-portal-rt".into())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .expect("failed creating tokio runtime for xdg-portal dialog");
                rt.block_on(fut)
            })
            .expect("failed spawning xdg-portal dialog thread")
            .join()
            .expect("xdg-portal dialog thread panicked")
    } else {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("failed creating tokio runtime for xdg-portal dialog");
        rt.block_on(fut)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_filter_normalizes_extensions() {
        let f = FileFilter::new("Images", [".png", " jpg ", "", ".", "webp"]);
        assert_eq!(f.name, "Images");
        assert_eq!(f.extensions, vec!["png", "jpg", "webp"]);
    }

    #[cfg(all(feature = "dialogs", target_os = "linux"))]
    #[test]
    fn run_portal_future_works_from_plain_thread_and_nested_tokio_runtime() {
        use std::time::Duration;

        let plain = std::thread::spawn(|| {
            run_portal_future(async {
                tokio::time::sleep(Duration::from_millis(1)).await;
                42usize
            })
        })
        .join()
        .expect("plain thread should not panic");
        assert_eq!(plain, 42);

        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let nested = rt.block_on(async {
            run_portal_future(async {
                tokio::time::sleep(Duration::from_millis(1)).await;
                99usize
            })
        });
        assert_eq!(nested, 99);
    }
}
