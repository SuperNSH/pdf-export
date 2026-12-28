use std::path::{Path, PathBuf};

#[cfg(target_os = "ios")]
mod picker;
#[cfg(target_os = "ios")]
mod sheet;
#[cfg(any(target_os = "ios", target_os = "macos"))]
mod web;

use crate::{
    backend::{Backend, BackendFuture, Capability, PrintJob, Printer},
    error::{ErrorKind, PdfExportError},
    export::build_pdf,
    options::{ExportOptions, HtmlOptions, PdfSource, PrintOptions},
};

const FONT: &[u8] = include_bytes!("../../assets/export-test-font.ttf");

#[derive(Default)]
pub struct AppleBackend;

impl AppleBackend {
    pub fn new() -> Self {
        Self
    }
}

#[cfg(not(target_os = "macos"))]
fn not_supported<T>() -> BackendFuture<'static, Result<T, PdfExportError>> {
    Box::pin(async { Err(PdfExportError::new(ErrorKind::NotSupported)) })
}

impl Backend for AppleBackend {
    fn supports(&self, capability: Capability) -> bool {
        let apple = cfg!(any(target_os = "ios", target_os = "macos"));
        match capability {
            Capability::CreatePdf | Capability::SaveToPath => true,
            Capability::SaveDialog | Capability::ConvertHtml | Capability::Print => apple,
            Capability::ListPrinters => cfg!(target_os = "macos"),
        }
    }

    fn waits_for_user(&self, capability: Capability) -> bool {
        capability == Capability::SaveDialog
            || (cfg!(target_os = "ios") && capability == Capability::Print)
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
        #[cfg(target_os = "macos")]
        {
            let suggested_name = _suggested_name.to_owned();
            Box::pin(async move { super::save_dialog_path(&suggested_name).await })
        }
        #[cfg(not(target_os = "macos"))]
        {
            not_supported()
        }
    }

    #[cfg(target_os = "ios")]
    fn exports_with_dialog(&self) -> bool {
        true
    }

    #[cfg(target_os = "ios")]
    fn export_with_dialog<'a>(
        &'a self,
        source: &'a PdfSource,
        options: &'a ExportOptions,
        suggested_name: &'a str,
    ) -> BackendFuture<'a, Result<PathBuf, PdfExportError>> {
        Box::pin(async move {
            let font = options.font.as_deref().or(Some(FONT));
            let bytes = build_pdf(source, options, font).await?;
            picker::export(bytes, suggested_name).await
        })
    }

    fn convert_html(
        &self,
        _html: &str,
        _options: &HtmlOptions,
    ) -> BackendFuture<'_, Result<Vec<u8>, PdfExportError>> {
        #[cfg(any(target_os = "ios", target_os = "macos"))]
        {
            let page = super::html::prepare(_html, _options);
            Box::pin(async move { web::convert(page?).await })
        }
        #[cfg(not(any(target_os = "ios", target_os = "macos")))]
        {
            not_supported()
        }
    }

    fn print_pdf(
        &self,
        _pdf: &[u8],
        options: &PrintOptions,
    ) -> BackendFuture<'_, Result<PrintJob, PdfExportError>> {
        let copies = options.copies.unwrap_or(1);
        if !(1..=999).contains(&copies) {
            return Box::pin(async { Err(PdfExportError::new(ErrorKind::InvalidArgument)) });
        }
        #[cfg(target_os = "ios")]
        {
            if options.printer_name.is_some() {
                return Box::pin(async { Err(PdfExportError::new(ErrorKind::InvalidArgument)) });
            }
            let job_name = options.job_name.clone();
            let pdf = _pdf.to_vec();
            Box::pin(sheet::print(pdf, job_name, copies))
        }
        #[cfg(target_os = "macos")]
        {
            let printer = options.printer_name.clone();
            let job_name = options.job_name.clone();
            let pdf = _pdf.to_vec();
            Box::pin(super::cups::print_pdf(pdf, printer, job_name, copies))
        }
        #[cfg(not(any(target_os = "ios", target_os = "macos")))]
        {
            not_supported()
        }
    }

    fn list_printers(&self) -> BackendFuture<'_, Result<Vec<Printer>, PdfExportError>> {
        #[cfg(target_os = "macos")]
        {
            Box::pin(super::cups::list_printers())
        }
        #[cfg(not(target_os = "macos"))]
        {
            not_supported()
        }
    }

    fn cancel(&self) -> BackendFuture<'_, Result<(), PdfExportError>> {
        #[cfg(target_os = "ios")]
        {
            sheet::dismiss();
            picker::cancel();
        }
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
    use crate::options::PageText;

    fn block_on<F: Future>(future: F) -> F::Output {
        let waker = Waker::noop();
        let mut context = Context::from_waker(waker);
        let mut future = std::pin::pin!(future);
        loop {
            match future.as_mut().poll(&mut context) {
                Poll::Ready(output) => return output,
                Poll::Pending => std::thread::yield_now(),
            }
        }
    }

    fn one_page() -> PdfSource {
        PdfSource {
            kind: Default::default(),
            title: "Report".to_owned(),
            pages: vec![PageText {
                lines: vec!["first line".to_owned(), "second line".to_owned()],
            }],
        }
    }

    #[test]
    fn supports_reports_the_matrix() {
        let backend = AppleBackend::new();
        assert!(backend.supports(Capability::CreatePdf));
        assert!(backend.supports(Capability::SaveToPath));
        let apple = cfg!(any(target_os = "ios", target_os = "macos"));
        for capability in [
            Capability::SaveDialog,
            Capability::ConvertHtml,
            Capability::Print,
        ] {
            assert_eq!(backend.supports(capability), apple);
        }
        assert_eq!(
            backend.supports(Capability::ListPrinters),
            cfg!(target_os = "macos")
        );
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn an_empty_document_is_never_sent_to_a_printer() {
        let error = AppleBackend::new()
            .print_pdf(b"", &PrintOptions::default())
            .await
            .expect_err("there is nothing to print");
        assert_eq!(error.kind(), ErrorKind::InvalidArgument);
    }

    #[cfg(not(any(target_os = "ios", target_os = "macos")))]
    #[test]
    fn system_calls_are_not_supported_off_apple() {
        let backend = AppleBackend::new();
        for error in [
            block_on(backend.print_pdf(b"%PDF", &PrintOptions::default())).unwrap_err(),
            block_on(backend.list_printers()).unwrap_err(),
            block_on(backend.convert_html("<p>a</p>", &HtmlOptions::default())).unwrap_err(),
        ] {
            assert_eq!(error.kind(), ErrorKind::NotSupported);
        }
    }

    #[test]
    fn print_pdf_rejects_copies_out_of_range_before_the_platform_answers() {
        for copies in [0, 1000] {
            let options = PrintOptions {
                copies: Some(copies),
                ..PrintOptions::default()
            };
            let Err(error) = block_on(AppleBackend::new().print_pdf(b"%PDF".as_slice(), &options))
            else {
                panic!("copies {copies} must refuse");
            };
            assert!(matches!(error.kind(), ErrorKind::InvalidArgument));
            assert_eq!(error.code(), "ERR_PDF_EXPORT_INVALID_ARGUMENT");
        }
    }

    #[test]
    fn create_pdf_passes_the_crate_font_to_the_engine() {
        let backend = AppleBackend::new();
        let source = one_page();
        let Ok(bytes) = block_on(backend.create_pdf(&source, &ExportOptions::default())) else {
            panic!("creation must build");
        };
        assert!(!bytes.is_empty());
    }

    #[test]
    fn save_pdf_writes_through_the_shared_helper() {
        let root = std::env::temp_dir().join("nsh-pdf-export-apple-save");
        let _ = std::fs::remove_dir_all(&root);
        let path = root.join("nested").join("doc.pdf");
        let backend = AppleBackend::new();
        let source = one_page();
        let Ok(saved) = block_on(backend.save_pdf(&source, &ExportOptions::default(), &path))
        else {
            panic!("the save must write");
        };
        assert_eq!(saved, path);
        assert!(
            !std::fs::read(&path)
                .expect("the document must exist")
                .is_empty()
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn cancel_resolves_with_nothing_running() {
        let Ok(()) = block_on(AppleBackend::new().cancel()) else {
            panic!("cancel must resolve");
        };
    }
}
