use std::path::{Path, PathBuf};

use crate::backend::{Backend, BackendFuture, Capability, PrintJob, Printer};
use crate::error::{ErrorKind, PdfExportError};
use crate::options::{ExportOptions, HtmlOptions, PdfSource, PrintOptions};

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

impl Backend for WebBackend {
    fn supports(&self, _capability: Capability) -> bool {
        false
    }

    fn create_pdf(
        &self,
        _source: &PdfSource,
        _options: &ExportOptions,
    ) -> BackendFuture<'_, Result<Vec<u8>, PdfExportError>> {
        not_available()
    }

    fn save_pdf(
        &self,
        _source: &PdfSource,
        _options: &ExportOptions,
        _path: &Path,
    ) -> BackendFuture<'_, Result<PathBuf, PdfExportError>> {
        not_available()
    }

    fn pick_save_path(
        &self,
        _suggested_name: &str,
    ) -> BackendFuture<'_, Result<Option<PathBuf>, PdfExportError>> {
        not_available()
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
        _options: &PrintOptions,
    ) -> BackendFuture<'_, Result<PrintJob, PdfExportError>> {
        not_available()
    }

    fn list_printers(&self) -> BackendFuture<'_, Result<Vec<Printer>, PdfExportError>> {
        not_available()
    }

    fn cancel(&self) -> BackendFuture<'_, Result<(), PdfExportError>> {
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
    fn supports_reports_no_capabilities_on_web() {
        let backend = WebBackend::new();
        for capability in Capability::ALL {
            assert!(!backend.supports(capability));
        }
    }

    #[test]
    fn print_pdf_is_not_available() {
        let Err(error) =
            block_on(WebBackend::new().print_pdf(b"%PDF".as_slice(), &PrintOptions::default()))
        else {
            panic!("printing must refuse");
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

    #[test]
    fn pick_save_path_is_not_available() {
        let Err(error) = block_on(WebBackend::new().pick_save_path("report.pdf")) else {
            panic!("the picker must refuse");
        };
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
    async fn create_pdf_is_not_available() {
        let error = WebBackend::new()
            .create_pdf(&one_page(), &ExportOptions::default())
            .await
            .expect_err("web creation must refuse");
        assert!(matches!(error.kind(), ErrorKind::NotAvailable));
        assert_eq!(error.code(), "ERR_PDF_EXPORT_NOT_AVAILABLE");
    }

    #[tokio::test]
    async fn save_pdf_is_not_available() {
        let root = std::env::temp_dir().join("nsh-pdf-export-web-save");
        let _ = std::fs::remove_dir_all(&root);
        let path = root.join("doc.pdf");
        let error = WebBackend::new()
            .save_pdf(&one_page(), &ExportOptions::default(), &path)
            .await
            .expect_err("web saving must refuse");
        assert!(matches!(error.kind(), ErrorKind::NotAvailable));
        assert_eq!(error.code(), "ERR_PDF_EXPORT_NOT_AVAILABLE");
        assert!(!path.exists(), "the web backend writes no file");
    }

    #[test]
    fn cancel_resolves_with_nothing_running() {
        let Ok(()) = block_on(WebBackend::new().cancel()) else {
            panic!("cancel must resolve");
        };
    }
}
