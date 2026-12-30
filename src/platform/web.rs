use std::path::{Path, PathBuf};
#[cfg(target_arch = "wasm32")]
use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(target_arch = "wasm32")]
mod browser;

use crate::backend::{Backend, BackendFuture, Capability, PrintJob, Printer};
use crate::error::{ErrorKind, PdfExportError};
use crate::export::build_pdf;
use crate::options::{ExportOptions, HtmlOptions, PdfSource, PrintOptions};

const FONT: &[u8] = include_bytes!("../../assets/export-test-font.ttf");

#[cfg(target_arch = "wasm32")]
static CANCELS: AtomicU64 = AtomicU64::new(0);

#[derive(Default)]
pub struct WebBackend;

impl WebBackend {
    pub fn new() -> Self {
        Self
    }
}

fn not_available<T>() -> BackendFuture<'static, Result<T, PdfExportError>> {
    Box::pin(async { Err(PdfExportError::new(ErrorKind::NotAvailable)) })
}

#[cfg(any(target_arch = "wasm32", test))]
fn file_name(path: &Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("document.pdf")
        .to_owned()
}

impl Backend for WebBackend {
    fn supports(&self, capability: Capability) -> bool {
        match capability {
            Capability::CreatePdf => true,
            Capability::SaveToPath | Capability::SaveDialog | Capability::Print => {
                cfg!(target_arch = "wasm32")
            }
            Capability::ConvertHtml | Capability::ListPrinters => false,
        }
    }

    fn waits_for_user(&self, capability: Capability) -> bool {
        matches!(capability, Capability::SaveDialog | Capability::Print)
    }

    fn exports_with_dialog(&self) -> bool {
        true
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
        _source: &PdfSource,
        _options: &ExportOptions,
        _path: &Path,
    ) -> BackendFuture<'_, Result<PathBuf, PdfExportError>> {
        #[cfg(target_arch = "wasm32")]
        {
            let source = _source.clone();
            let options = _options.clone();
            let name = file_name(_path);
            Box::pin(async move {
                let font = options.font.as_deref().or(Some(FONT));
                let bytes = build_pdf(&source, &options, font).await?;
                browser::download(&bytes, &name)?;
                Ok(PathBuf::from(name))
            })
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            not_available()
        }
    }

    fn pick_save_path(
        &self,
        _suggested_name: &str,
    ) -> BackendFuture<'_, Result<Option<PathBuf>, PdfExportError>> {
        #[cfg(target_arch = "wasm32")]
        {
            let name = file_name(Path::new(_suggested_name));
            Box::pin(async move { Ok(Some(PathBuf::from(name))) })
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            not_available()
        }
    }

    fn export_with_dialog<'a>(
        &'a self,
        _source: &'a PdfSource,
        _options: &'a ExportOptions,
        _suggested_name: &'a str,
    ) -> BackendFuture<'a, Result<PathBuf, PdfExportError>> {
        #[cfg(target_arch = "wasm32")]
        {
            let source = _source.clone();
            let options = _options.clone();
            let name = file_name(Path::new(_suggested_name));
            Box::pin(async move {
                let font = options.font.as_deref().or(Some(FONT));
                let bytes = build_pdf(&source, &options, font).await?;
                let cancels = CANCELS.load(Ordering::SeqCst);
                let handle = browser::pick_save_file(&name).await?;
                if CANCELS.load(Ordering::SeqCst) != cancels {
                    return Err(PdfExportError::new(ErrorKind::Cancelled));
                }
                if let Some(handle) = handle {
                    let saved = browser::write_save_file(handle, &bytes).await?;
                    return Ok(PathBuf::from(saved));
                }
                browser::download(&bytes, &name)?;
                Ok(PathBuf::from(name))
            })
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            not_available()
        }
    }

    fn convert_html(
        &self,
        _html: &str,
        _options: &HtmlOptions,
    ) -> BackendFuture<'_, Result<Vec<u8>, PdfExportError>> {
        not_available()
    }

    fn print_pdf(
        &self,
        _pdf: &[u8],
        options: &PrintOptions,
    ) -> BackendFuture<'_, Result<PrintJob, PdfExportError>> {
        if options.copies.unwrap_or(1) != 1 || options.printer_name.is_some() || _pdf.is_empty() {
            return Box::pin(async { Err(PdfExportError::new(ErrorKind::InvalidArgument)) });
        }
        #[cfg(target_arch = "wasm32")]
        {
            let pdf = _pdf.to_vec();
            Box::pin(async move { browser::print(&pdf).await })
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            not_available()
        }
    }

    fn list_printers(&self) -> BackendFuture<'_, Result<Vec<Printer>, PdfExportError>> {
        not_available()
    }

    fn cancel(&self) -> BackendFuture<'_, Result<(), PdfExportError>> {
        #[cfg(target_arch = "wasm32")]
        CANCELS.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { Ok(()) })
    }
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
        PdfSource::text(
            "Report",
            vec!["first line".to_owned(), "second line".to_owned()],
        )
    }

    #[test]
    fn capabilities_match_the_web_build_target() {
        let backend = WebBackend::new();
        let wasm = cfg!(target_arch = "wasm32");
        for capability in Capability::ALL {
            let expected = match capability {
                Capability::CreatePdf => true,
                Capability::SaveToPath | Capability::SaveDialog | Capability::Print => wasm,
                Capability::ConvertHtml | Capability::ListPrinters => false,
            };
            assert_eq!(
                backend.supports(capability),
                expected,
                "capability {}",
                capability.name()
            );
        }
    }

    #[test]
    fn save_and_print_dialogs_wait_for_the_user() {
        let backend = WebBackend::new();
        assert!(backend.waits_for_user(Capability::SaveDialog));
        assert!(backend.waits_for_user(Capability::Print));
        for capability in [
            Capability::CreatePdf,
            Capability::SaveToPath,
            Capability::ConvertHtml,
            Capability::ListPrinters,
        ] {
            assert!(!backend.waits_for_user(capability));
        }
    }

    #[test]
    fn the_web_dialog_uses_its_own_export_path() {
        assert!(WebBackend::new().exports_with_dialog());
    }

    #[test]
    fn a_printer_name_or_copies_are_refused_because_the_browser_owns_them() {
        for options in [
            PrintOptions {
                copies: Some(2),
                ..PrintOptions::default()
            },
            PrintOptions {
                printer_name: Some("Office".to_owned()),
                ..PrintOptions::default()
            },
        ] {
            let error = block_on(WebBackend::new().print_pdf(b"%PDF", &options)).unwrap_err();
            assert_eq!(error.code(), "ERR_PDF_EXPORT_INVALID_ARGUMENT");
        }
    }

    #[test]
    fn an_empty_pdf_is_refused_before_the_platform_answers() {
        let error =
            block_on(WebBackend::new().print_pdf(b"", &PrintOptions::default())).unwrap_err();
        assert_eq!(error.code(), "ERR_PDF_EXPORT_INVALID_ARGUMENT");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn print_pdf_is_not_available_outside_a_browser() {
        let Err(error) =
            block_on(WebBackend::new().print_pdf(b"%PDF".as_slice(), &PrintOptions::default()))
        else {
            panic!("printing must refuse outside a browser");
        };
        assert!(matches!(error.kind(), ErrorKind::NotAvailable));
        assert_eq!(error.code(), "ERR_PDF_EXPORT_NOT_AVAILABLE");
    }

    #[test]
    fn list_printers_is_not_available() {
        let Err(error) = block_on(WebBackend::new().list_printers()) else {
            panic!("listing must refuse");
        };
        assert!(matches!(error.kind(), ErrorKind::NotAvailable));
        assert_eq!(error.code(), "ERR_PDF_EXPORT_NOT_AVAILABLE");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn pick_save_path_is_not_available_outside_a_browser() {
        let Err(error) = block_on(WebBackend::new().pick_save_path("report.pdf")) else {
            panic!("the picker must refuse outside a browser");
        };
        assert!(matches!(error.kind(), ErrorKind::NotAvailable));
        assert_eq!(error.code(), "ERR_PDF_EXPORT_NOT_AVAILABLE");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn export_with_dialog_is_not_available_outside_a_browser() {
        let error = block_on(WebBackend::new().export_with_dialog(
            &one_page(),
            &ExportOptions::default(),
            "report.pdf",
        ))
        .unwrap_err();
        assert!(matches!(error.kind(), ErrorKind::NotAvailable));
        assert_eq!(error.code(), "ERR_PDF_EXPORT_NOT_AVAILABLE");
    }

    #[test]
    fn convert_html_is_not_available() {
        let Err(error) =
            block_on(WebBackend::new().convert_html("<p>Report</p>", &HtmlOptions::default()))
        else {
            panic!("conversion must refuse");
        };
        assert!(matches!(error.kind(), ErrorKind::NotAvailable));
        assert_eq!(error.code(), "ERR_PDF_EXPORT_NOT_AVAILABLE");
    }

    #[tokio::test]
    async fn create_pdf_builds_with_the_bundled_font() {
        let bytes = WebBackend::new()
            .create_pdf(&one_page(), &ExportOptions::default())
            .await
            .expect("creation runs the crate's own engine");
        assert!(bytes.starts_with(b"%PDF-"));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[tokio::test]
    async fn save_pdf_is_not_available_outside_a_browser() {
        let root = std::env::temp_dir().join("nsh-pdf-export-web-save");
        let _ = std::fs::remove_dir_all(&root);
        let path = root.join("doc.pdf");
        let error = WebBackend::new()
            .save_pdf(&one_page(), &ExportOptions::default(), &path)
            .await
            .expect_err("web saving must refuse outside a browser");
        assert!(matches!(error.kind(), ErrorKind::NotAvailable));
        assert_eq!(error.code(), "ERR_PDF_EXPORT_NOT_AVAILABLE");
        assert!(!path.exists(), "the web backend writes no file");
    }

    #[test]
    fn downloads_use_the_file_name() {
        assert_eq!(file_name(Path::new("/tmp/report.pdf")), "report.pdf");
        assert_eq!(file_name(Path::new("report.pdf")), "report.pdf");
        assert_eq!(file_name(Path::new("")), "document.pdf");
        assert_eq!(file_name(Path::new("/")), "document.pdf");
    }

    #[test]
    fn cancel_resolves_with_nothing_running() {
        let Ok(()) = block_on(WebBackend::new().cancel()) else {
            panic!("cancel must resolve");
        };
    }
}
