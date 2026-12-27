use std::path::{Path, PathBuf};

#[cfg(target_os = "android")]
mod bridge;

use crate::{
    backend::{Backend, BackendFuture, Capability, PrintJob, Printer},
    error::{ErrorKind, PdfExportError},
    export::build_pdf,
    options::{ExportOptions, HtmlOptions, PdfSource, PrintOptions},
};

const FONT: &[u8] = include_bytes!("../../assets/export-test-font.ttf");

#[derive(Default)]
pub struct AndroidBackend;

impl AndroidBackend {
    pub fn new() -> Self {
        Self
    }
}

fn not_supported<T>() -> BackendFuture<'static, Result<T, PdfExportError>> {
    Box::pin(async { Err(PdfExportError::new(ErrorKind::NotSupported)) })
}

impl Backend for AndroidBackend {
    fn supports(&self, capability: Capability) -> bool {
        match capability {
            Capability::CreatePdf | Capability::SaveToPath => true,
            Capability::SaveDialog | Capability::ConvertHtml | Capability::Print => {
                cfg!(target_os = "android")
            }
            Capability::ListPrinters => false,
        }
    }

    fn waits_for_user(&self, capability: Capability) -> bool {
        matches!(capability, Capability::SaveDialog | Capability::Print)
    }

    #[cfg(target_os = "android")]
    fn exports_with_dialog(&self) -> bool {
        true
    }

    #[cfg(target_os = "android")]
    fn export_with_dialog<'a>(
        &'a self,
        source: &'a PdfSource,
        options: &'a ExportOptions,
        suggested_name: &'a str,
    ) -> BackendFuture<'a, Result<PathBuf, PdfExportError>> {
        Box::pin(async move {
            let font = options.font.as_deref().or(Some(FONT));
            let bytes = build_pdf(source, options, font).await?;
            bridge::save_dialog(bytes, suggested_name).await
        })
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
        not_supported()
    }

    fn convert_html(
        &self,
        _html: &str,
        _options: &HtmlOptions,
    ) -> BackendFuture<'_, Result<Vec<u8>, PdfExportError>> {
        #[cfg(target_os = "android")]
        {
            let page = super::html::prepare(_html, _options);
            Box::pin(async move { bridge::convert(page?).await })
        }
        #[cfg(not(target_os = "android"))]
        {
            not_supported()
        }
    }

    fn print_pdf(
        &self,
        _pdf: &[u8],
        options: &PrintOptions,
    ) -> BackendFuture<'_, Result<PrintJob, PdfExportError>> {
        if options.copies.unwrap_or(1) != 1 || options.printer_name.is_some() {
            return Box::pin(async { Err(PdfExportError::new(ErrorKind::InvalidArgument)) });
        }
        #[cfg(target_os = "android")]
        {
            if _pdf.is_empty() {
                return Box::pin(async { Err(PdfExportError::new(ErrorKind::InvalidArgument)) });
            }
            Box::pin(bridge::print(_pdf.to_vec(), options.job_name.clone()))
        }
        #[cfg(not(target_os = "android"))]
        {
            not_supported()
        }
    }

    fn list_printers(&self) -> BackendFuture<'_, Result<Vec<Printer>, PdfExportError>> {
        not_supported()
    }

    fn cancel(&self) -> BackendFuture<'_, Result<(), PdfExportError>> {
        #[cfg(target_os = "android")]
        {
            Box::pin(async { bridge::cancel() })
        }
        #[cfg(not(target_os = "android"))]
        {
            Box::pin(async { Ok(()) })
        }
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
        let backend = AndroidBackend::new();
        assert!(backend.supports(Capability::CreatePdf));
        assert!(backend.supports(Capability::SaveToPath));
        assert!(!backend.supports(Capability::ListPrinters));
        for capability in [
            Capability::SaveDialog,
            Capability::ConvertHtml,
            Capability::Print,
        ] {
            assert_eq!(backend.supports(capability), cfg!(target_os = "android"));
        }
    }

    #[test]
    fn the_print_screen_and_the_save_screen_wait_for_the_user() {
        let backend = AndroidBackend::new();
        assert!(backend.waits_for_user(Capability::Print));
        assert!(backend.waits_for_user(Capability::SaveDialog));
        assert!(!backend.waits_for_user(Capability::ConvertHtml));
    }

    #[test]
    fn a_printer_name_or_copies_are_refused_because_the_print_screen_owns_them() {
        for options in [
            PrintOptions {
                copies: Some(2),
                ..PrintOptions::default()
            },
            PrintOptions {
                copies: Some(0),
                ..PrintOptions::default()
            },
            PrintOptions {
                printer_name: Some("Office".to_owned()),
                ..PrintOptions::default()
            },
        ] {
            let Err(error) = block_on(AndroidBackend::new().print_pdf(b"%PDF", &options)) else {
                panic!("the option must refuse");
            };
            assert_eq!(error.code(), "ERR_PDF_EXPORT_INVALID_ARGUMENT");
        }
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn system_calls_are_not_supported_off_android() {
        let backend = AndroidBackend::new();
        for error in [
            block_on(backend.print_pdf(b"%PDF", &PrintOptions::default())).unwrap_err(),
            block_on(backend.pick_save_path("report.pdf")).unwrap_err(),
            block_on(backend.list_printers()).unwrap_err(),
            block_on(backend.convert_html("<p>Report</p>", &HtmlOptions::default())).unwrap_err(),
        ] {
            assert_eq!(error.kind(), ErrorKind::NotSupported);
            assert_eq!(error.code(), "ERR_PDF_EXPORT_NOT_SUPPORTED");
        }
    }

    #[test]
    fn create_pdf_passes_the_crate_font_to_the_engine() {
        let backend = AndroidBackend::new();
        let source = one_page();
        let Ok(bytes) = block_on(backend.create_pdf(&source, &ExportOptions::default())) else {
            panic!("creation must build");
        };
        assert!(!bytes.is_empty());
    }

    #[test]
    fn save_pdf_writes_through_missing_parents() {
        let root = std::env::temp_dir().join("nsh-pdf-export-android-save");
        let _ = std::fs::remove_dir_all(&root);
        let path = root.join("nested").join("doc.pdf");
        let backend = AndroidBackend::new();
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
        let Ok(()) = block_on(AndroidBackend::new().cancel()) else {
            panic!("cancel must resolve");
        };
    }
}
