use std::path::{Path, PathBuf};

use crate::backend::{Backend, BackendFuture, Capability, PrintJob, Printer};
use crate::error::{ErrorKind, PdfExportError};
use crate::export::build_pdf;
use crate::options::{ExportOptions, HtmlOptions, PdfSource, PrintOptions};

const FONT: &[u8] = include_bytes!("../../assets/export-test-font.ttf");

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
            super::stream_pdf_to_path(&source, &options, font.as_deref().or(Some(FONT)), &path)
                .await
        })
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
        let mut future = Box::pin(future);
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
    fn supports_reports_the_web_matrix() {
        let backend = WebBackend::new();
        assert!(backend.supports(Capability::CreatePdf));
        assert!(backend.supports(Capability::SaveToPath));
        for unavailable in [
            Capability::SaveDialog,
            Capability::ConvertHtml,
            Capability::Print,
            Capability::ListPrinters,
        ] {
            assert!(!backend.supports(unavailable));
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
    async fn create_pdf_builds_bytes_with_the_crate_font() {
        let bytes = WebBackend::new()
            .create_pdf(&one_page(), &ExportOptions::default())
            .await
            .expect("creation must build");
        assert!(bytes.starts_with(b"%PDF-"));
    }

    #[tokio::test]
    async fn save_pdf_to_a_file_as_parent_is_write_failed() {
        let root = std::env::temp_dir().join("nsh-pdf-export-web-save");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("temp dir must create");
        let blocker = root.join("blocker");
        std::fs::write(&blocker, b"not a directory").expect("blocker must create");
        let target = blocker.join("doc.pdf");
        let error = WebBackend::new()
            .save_pdf(&one_page(), &ExportOptions::default(), &target)
            .await
            .expect_err("the save must refuse under a file parent");
        assert!(matches!(error.kind(), ErrorKind::WriteFailed));
        assert_eq!(error.code(), "ERR_PDF_EXPORT_WRITE_FAILED");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn cancel_resolves_with_nothing_running() {
        let Ok(()) = block_on(WebBackend::new().cancel()) else {
            panic!("cancel must resolve");
        };
    }
}
