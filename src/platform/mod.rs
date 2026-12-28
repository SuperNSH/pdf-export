pub mod android;
pub mod apple;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod cups;
#[cfg(any(
    target_os = "android",
    target_os = "ios",
    target_os = "linux",
    target_os = "macos",
    target_os = "windows",
    test
))]
pub(crate) mod html;
pub mod linux;
pub mod web;
pub mod windows;

use std::{
    path::{Path, PathBuf},
    sync::{
        LazyLock,
        atomic::{AtomicU64, Ordering},
    },
};

use nsh_core::file_dialog::FileFilter;
use nsh_core::prelude::file_dialog;

use crate::{
    backend::{Backend, BackendFuture, Capability, PrintJob, Printer},
    error::{ErrorKind, PdfExportError},
    export::build_pdf,
    options::{ExportOptions, HtmlOptions, PdfSource, PrintOptions},
    task,
};

const FONT: &[u8] = include_bytes!("../../assets/export-test-font.ttf");

pub fn default_backend() -> &'static dyn Backend {
    #[cfg(target_vendor = "apple")]
    {
        static BACKEND: LazyLock<apple::AppleBackend> = LazyLock::new(apple::AppleBackend::new);
        &*BACKEND
    }
    #[cfg(all(target_os = "android", not(target_vendor = "apple")))]
    {
        static BACKEND: LazyLock<android::AndroidBackend> =
            LazyLock::new(android::AndroidBackend::new);
        &*BACKEND
    }
    #[cfg(all(target_os = "windows", not(target_vendor = "apple")))]
    {
        static BACKEND: LazyLock<windows::WindowsBackend> =
            LazyLock::new(windows::WindowsBackend::new);
        &*BACKEND
    }
    #[cfg(all(
        target_os = "linux",
        not(target_vendor = "apple"),
        not(target_os = "android"),
        not(target_os = "windows")
    ))]
    {
        static BACKEND: LazyLock<linux::LinuxBackend> = LazyLock::new(linux::LinuxBackend::new);
        &*BACKEND
    }
    #[cfg(all(
        target_arch = "wasm32",
        not(target_vendor = "apple"),
        not(target_os = "android"),
        not(target_os = "windows"),
        not(target_os = "linux")
    ))]
    {
        static BACKEND: LazyLock<web::WebBackend> = LazyLock::new(web::WebBackend::new);
        &*BACKEND
    }
    #[cfg(not(any(
        target_vendor = "apple",
        target_os = "android",
        target_os = "windows",
        target_os = "linux",
        target_arch = "wasm32"
    )))]
    {
        static BACKEND: LazyLock<UnsupportedBackend> = LazyLock::new(UnsupportedBackend::new);
        &*BACKEND
    }
}

pub struct UnsupportedBackend;

impl UnsupportedBackend {
    pub fn new() -> Self {
        Self
    }
}

impl Default for UnsupportedBackend {
    fn default() -> Self {
        Self::new()
    }
}

fn unavailable<T>() -> Result<T, PdfExportError> {
    Err(PdfExportError::new(ErrorKind::NotAvailable))
}

impl Backend for UnsupportedBackend {
    fn supports(&self, capability: Capability) -> bool {
        matches!(capability, Capability::CreatePdf | Capability::SaveToPath)
    }

    fn create_pdf(
        &self,
        source: &PdfSource,
        options: &ExportOptions,
    ) -> BackendFuture<'_, Result<Vec<u8>, PdfExportError>> {
        let source = source.clone();
        let options = options.clone();
        let font = options.font.clone();
        Box::pin(async move { build_pdf(&source, &options, font.as_deref().or(Some(FONT))).await })
    }

    fn save_pdf(
        &self,
        source: &PdfSource,
        options: &ExportOptions,
        path: &Path,
    ) -> BackendFuture<'_, Result<PathBuf, PdfExportError>> {
        let source = source.clone();
        let options = options.clone();
        let path = path.to_path_buf();
        let font = options.font.clone();
        Box::pin(async move {
            stream_pdf_to_path(&source, &options, font.as_deref().or(Some(FONT)), &path).await
        })
    }

    fn pick_save_path(
        &self,
        _suggested_name: &str,
    ) -> BackendFuture<'_, Result<Option<PathBuf>, PdfExportError>> {
        Box::pin(std::future::ready(unavailable()))
    }

    fn convert_html(
        &self,
        _html: &str,
        _options: &HtmlOptions,
    ) -> BackendFuture<'_, Result<Vec<u8>, PdfExportError>> {
        Box::pin(std::future::ready(unavailable()))
    }

    fn print_pdf(
        &self,
        _pdf: &[u8],
        _options: &PrintOptions,
    ) -> BackendFuture<'_, Result<PrintJob, PdfExportError>> {
        Box::pin(std::future::ready(unavailable()))
    }

    fn list_printers(&self) -> BackendFuture<'_, Result<Vec<Printer>, PdfExportError>> {
        Box::pin(std::future::ready(unavailable()))
    }

    fn cancel(&self) -> BackendFuture<'_, Result<(), PdfExportError>> {
        Box::pin(std::future::ready(Ok(())))
    }
}

pub(crate) async fn save_dialog_path(
    suggested_name: &str,
) -> Result<Option<PathBuf>, PdfExportError> {
    file_dialog()
        .file_name(suggested_name)
        .filter(FileFilter::new("PDF", ["pdf"]))
        .save_file()
        .await
        .map_err(|_| PdfExportError::new(ErrorKind::NotAvailable))
}

pub(crate) async fn stream_pdf_to_path(
    source: &PdfSource,
    options: &ExportOptions,
    font: Option<&[u8]>,
    path: &Path,
) -> Result<PathBuf, PdfExportError> {
    let source = source.clone();
    let options = options.clone();
    let font = font.map(<[u8]>::to_vec);
    let path = path.to_path_buf();
    task::blocking(move || stream_to_file(&source, &options, font.as_deref(), &path)).await?
}

fn stream_to_file(
    source: &PdfSource,
    options: &ExportOptions,
    font: Option<&[u8]>,
    path: &Path,
) -> Result<PathBuf, PdfExportError> {
    let mut bytes = Vec::new();
    crate::export::write_pdf_to_writer(source, options, font, &mut bytes)?;
    write_atomically(path, &bytes)?;
    Ok(path.to_path_buf())
}

pub(crate) fn write_atomically(path: &Path, bytes: &[u8]) -> Result<(), PdfExportError> {
    replace_file(path, bytes).map_err(|_| PdfExportError::new(ErrorKind::WriteFailed))
}

fn replace_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        std::fs::create_dir_all(parent)?;
    }
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let existing = std::fs::metadata(&target).ok();
    if existing
        .as_ref()
        .is_some_and(|found| found.is_dir() || found.permissions().readonly())
    {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    let folder = target
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let temporary = folder.join(format!(
        ".nsh-pdf-export-{}-{}.tmp",
        std::process::id(),
        SEQUENCE.fetch_add(1, Ordering::Relaxed)
    ));
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .and_then(|mut file| {
            file.write_all(bytes)?;
            if let Some(found) = &existing {
                file.set_permissions(found.permissions())?;
            }
            file.sync_all()
        })
        .and_then(|()| std::fs::rename(&temporary, &target));
    if written.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    match written {
        // why: the macOS App Sandbox grants the file picked in a save panel and nothing beside it.
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
            overwrite(&target, bytes, write_file)
        }
        other => other,
    }
}

fn write_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;
    let mut file = std::fs::File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

fn overwrite(
    target: &Path,
    bytes: &[u8],
    write: impl Fn(&Path, &[u8]) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let old = std::fs::read(target);
    let written = write(target, bytes);
    if written.is_err() {
        match old {
            Ok(old) => {
                let _ = write(target, &old);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let _ = std::fs::remove_file(target);
            }
            Err(_) => {}
        }
    }
    written
}

#[cfg(test)]
mod tests {
    use std::{
        future::Future,
        task::{Context, Poll, Waker},
    };

    use super::*;

    fn block_on<F: Future>(future: F) -> F::Output {
        let mut context = Context::from_waker(Waker::noop());
        let mut future = std::pin::pin!(future);
        loop {
            match future.as_mut().poll(&mut context) {
                Poll::Ready(output) => return output,
                Poll::Pending => std::thread::yield_now(),
            }
        }
    }

    fn one_page() -> PdfSource {
        PdfSource::text("Report", vec!["Hello PDF".to_owned()])
    }

    #[test]
    fn unsupported_supports_creation_only() {
        let backend = UnsupportedBackend::new();
        assert!(backend.supports(Capability::CreatePdf));
        assert!(backend.supports(Capability::SaveToPath));
        for capability in [
            Capability::SaveDialog,
            Capability::ConvertHtml,
            Capability::Print,
            Capability::ListPrinters,
        ] {
            assert!(!backend.supports(capability));
        }
    }

    #[test]
    fn unsupported_platform_capabilities_are_not_available() {
        let backend = UnsupportedBackend::new();
        for error in [
            block_on(backend.pick_save_path("doc.pdf")).unwrap_err(),
            block_on(backend.convert_html("<p>hi</p>", &HtmlOptions::default())).unwrap_err(),
            block_on(backend.print_pdf(b"%PDF-1.7", &PrintOptions::default())).unwrap_err(),
            block_on(backend.list_printers()).unwrap_err(),
        ] {
            assert_eq!(error.kind(), ErrorKind::NotAvailable);
            assert_eq!(error.code(), "ERR_PDF_EXPORT_NOT_AVAILABLE");
        }
        assert_eq!(
            block_on(backend.cancel()),
            Ok(()),
            "a cancel with nothing running still resolves"
        );
    }

    #[tokio::test]
    async fn unsupported_creation_builds_real_bytes() {
        let bytes = UnsupportedBackend::new()
            .create_pdf(&one_page(), &ExportOptions::default())
            .await
            .expect("creation runs the crate's own engine");
        assert!(bytes.starts_with(b"%PDF-"));
    }

    #[tokio::test]
    async fn stream_pdf_to_path_creates_parents_and_reports_write_failures() {
        let root = std::env::temp_dir().join("nsh-pdf-export-core-write");
        let _ = std::fs::remove_dir_all(&root);
        let path = root.join("nested").join("doc.pdf");
        let saved = stream_pdf_to_path(&one_page(), &ExportOptions::default(), Some(FONT), &path)
            .await
            .expect("the stream creates its parents");
        assert_eq!(saved, path);
        assert!(std::fs::read(&path).unwrap().starts_with(b"%PDF-"));
        assert!(
            std::fs::metadata(&path).unwrap().len() > 1000,
            "a real font-bearing PDF, not a stub"
        );

        let under_file = path.join("deeper.pdf");
        let error = stream_pdf_to_path(
            &one_page(),
            &ExportOptions::default(),
            Some(FONT),
            &under_file,
        )
        .await
        .expect_err("the write reports itself");
        assert_eq!(error.kind(), ErrorKind::WriteFailed);
        assert_eq!(error.code(), "ERR_PDF_EXPORT_WRITE_FAILED");
        let _ = std::fs::remove_dir_all(&root);
    }

    fn empty_folder(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("nsh-pdf-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    #[cfg(unix)]
    #[test]
    fn a_file_whose_folder_takes_no_new_files_is_written_directly() {
        use std::os::unix::fs::PermissionsExt as _;
        let root = empty_folder("closed-folder");
        let target = root.join("report.pdf");
        std::fs::write(&target, b"old").unwrap();
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o555)).unwrap();
        let written = write_atomically(&target, b"new");
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(written, Ok(()));
        assert_eq!(std::fs::read(&target).unwrap(), b"new");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_direct_write_that_fails_leaves_what_was_there() {
        let root = empty_folder("direct-write");
        let failing_once = || {
            let calls = std::cell::Cell::new(0);
            move |path: &Path, bytes: &[u8]| -> std::io::Result<()> {
                calls.set(calls.get() + 1);
                if calls.get() == 1 {
                    std::fs::write(path, &bytes[..2])?;
                    return Err(std::io::ErrorKind::StorageFull.into());
                }
                std::fs::write(path, bytes)
            }
        };
        let old = root.join("old.pdf");
        std::fs::write(&old, b"the old document").unwrap();
        overwrite(&old, b"new", failing_once()).expect_err("the failure is reported");
        assert_eq!(std::fs::read(&old).unwrap(), b"the old document");

        let new = root.join("new.pdf");
        overwrite(&new, b"new", failing_once()).expect_err("the failure is reported");
        assert!(!new.exists(), "no half of a document stays");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn the_app_font_outranks_the_crate_font() {
        let backend = UnsupportedBackend::new();
        let options = ExportOptions {
            font: Some(b"not a font".to_vec()),
            ..ExportOptions::default()
        };
        let error = backend
            .create_pdf(&one_page(), &options)
            .await
            .expect_err("unreadable app font bytes are the app's error");
        assert_eq!(error.kind(), ErrorKind::FontInvalid);
        assert_eq!(error.code(), "ERR_PDF_EXPORT_FONT_INVALID");
    }
}
