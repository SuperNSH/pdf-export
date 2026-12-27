use std::path::{Path, PathBuf};

use crate::backend::{Backend, BackendFuture, Capability, PrintJob, Printer};
use crate::error::{ErrorKind, PdfExportError};
use crate::export::build_pdf;
use crate::options::{ExportOptions, HtmlOptions, PdfSource, PrintOptions};

#[cfg(target_os = "linux")]
mod webkit;

const FONT: &[u8] = include_bytes!("../../assets/export-test-font.ttf");

pub struct LinuxBackend;

impl LinuxBackend {
    pub fn new() -> Self {
        Self
    }
}

impl Default for LinuxBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl Backend for LinuxBackend {
    fn supports(&self, capability: Capability) -> bool {
        match capability {
            Capability::CreatePdf | Capability::SaveToPath | Capability::SaveDialog => true,
            Capability::ConvertHtml => html_available(),
            Capability::Print | Capability::ListPrinters => cfg!(target_os = "linux"),
        }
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
        suggested_name: &str,
    ) -> BackendFuture<'_, Result<Option<PathBuf>, PdfExportError>> {
        let suggested_name = suggested_name.to_owned();
        Box::pin(async move { super::save_dialog_path(&suggested_name).await })
    }

    fn convert_html(
        &self,
        _html: &str,
        _options: &HtmlOptions,
    ) -> BackendFuture<'_, Result<Vec<u8>, PdfExportError>> {
        #[cfg(target_os = "linux")]
        {
            let page = super::html::prepare(_html, _options);
            Box::pin(async move { webkit::convert(page?).await })
        }
        #[cfg(not(target_os = "linux"))]
        {
            Box::pin(async { Err(PdfExportError::new(ErrorKind::NotSupported)) })
        }
    }

    fn print_pdf(
        &self,
        pdf: &[u8],
        options: &PrintOptions,
    ) -> BackendFuture<'_, Result<PrintJob, PdfExportError>> {
        let copies = options.copies.unwrap_or(1);
        if !(1..=999).contains(&copies) {
            return Box::pin(async { Err(PdfExportError::new(ErrorKind::InvalidArgument)) });
        }
        let printer = options.printer_name.clone();
        let job_name = options.job_name.clone();
        let pdf = pdf.to_vec();
        Box::pin(async move { dispatch_print(pdf, printer, job_name, copies).await })
    }

    fn list_printers(&self) -> BackendFuture<'_, Result<Vec<Printer>, PdfExportError>> {
        Box::pin(async move { dispatch_list_printers().await })
    }

    fn cancel(&self) -> BackendFuture<'_, Result<(), PdfExportError>> {
        Box::pin(async { Ok(()) })
    }
}

#[cfg(target_os = "linux")]
fn html_available() -> bool {
    webkit::available()
}

#[cfg(not(target_os = "linux"))]
fn html_available() -> bool {
    false
}

#[cfg(target_os = "linux")]
async fn dispatch_print(
    pdf: Vec<u8>,
    printer: Option<String>,
    job_name: Option<String>,
    copies: u32,
) -> Result<PrintJob, PdfExportError> {
    super::cups::print_pdf(pdf, printer, job_name, copies).await
}

#[cfg(not(target_os = "linux"))]
async fn dispatch_print(
    _pdf: Vec<u8>,
    _printer: Option<String>,
    _job_name: Option<String>,
    _copies: u32,
) -> Result<PrintJob, PdfExportError> {
    Err(PdfExportError::new(ErrorKind::NotSupported))
}

#[cfg(target_os = "linux")]
async fn dispatch_list_printers() -> Result<Vec<Printer>, PdfExportError> {
    super::cups::list_printers().await
}

#[cfg(not(target_os = "linux"))]
async fn dispatch_list_printers() -> Result<Vec<Printer>, PdfExportError> {
    Err(PdfExportError::new(ErrorKind::NotSupported))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn print_options(copies: Option<u32>) -> PrintOptions {
        PrintOptions {
            printer_name: None,
            job_name: None,
            copies,
        }
    }

    #[test]
    fn supports_mirrors_the_v1_matrix() {
        let backend = LinuxBackend::new();
        assert!(backend.supports(Capability::CreatePdf));
        assert!(backend.supports(Capability::SaveToPath));
        assert!(backend.supports(Capability::SaveDialog));
        assert_eq!(
            backend.supports(Capability::Print),
            cfg!(target_os = "linux")
        );
        assert_eq!(
            backend.supports(Capability::ListPrinters),
            cfg!(target_os = "linux")
        );
    }

    #[cfg(not(target_os = "linux"))]
    #[tokio::test]
    async fn html_conversion_is_not_supported_off_linux() {
        let error = LinuxBackend::new()
            .convert_html("<p>hello</p>", &HtmlOptions::default())
            .await
            .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::NotSupported);
        assert_eq!(error.code(), "ERR_PDF_EXPORT_NOT_SUPPORTED");
        assert_eq!(error.status(), None);
    }

    #[tokio::test]
    async fn print_rejects_copies_out_of_range() {
        for copies in [0, 1000] {
            let error = LinuxBackend::new()
                .print_pdf(b"%PDF-1.7", &print_options(Some(copies)))
                .await
                .unwrap_err();
            assert_eq!(error.kind(), ErrorKind::InvalidArgument);
            assert_eq!(error.code(), "ERR_PDF_EXPORT_INVALID_ARGUMENT");
        }
    }

    #[cfg(not(target_os = "linux"))]
    #[tokio::test]
    async fn print_and_listing_are_not_supported_off_linux() {
        let backend = LinuxBackend::new();
        let error = backend
            .print_pdf(b"%PDF-1.7", &print_options(Some(1)))
            .await
            .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::NotSupported);
        let error = backend.list_printers().await.unwrap_err();
        assert_eq!(error.kind(), ErrorKind::NotSupported);
        assert_eq!(error.code(), "ERR_PDF_EXPORT_NOT_SUPPORTED");
    }

    #[tokio::test]
    async fn cancel_resolves_ok() {
        LinuxBackend::new().cancel().await.unwrap();
    }
}
