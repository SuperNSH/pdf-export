use std::{
    future::Future,
    path::{Path, PathBuf},
    pin::Pin,
};

use crate::{
    error::{ErrorKind, PdfExportError},
    options::{ExportOptions, HtmlOptions, PdfSource, PrintOptions},
};

pub type BackendFuture<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>;

#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Capability {
    CreatePdf,
    SaveToPath,
    SaveDialog,
    ConvertHtml,
    Print,
    ListPrinters,
}

impl Capability {
    pub fn name(self) -> &'static str {
        match self {
            Capability::CreatePdf => "createPdf",
            Capability::SaveToPath => "saveToPath",
            Capability::SaveDialog => "saveDialog",
            Capability::ConvertHtml => "convertHtml",
            Capability::Print => "print",
            Capability::ListPrinters => "listPrinters",
        }
    }

    pub const ALL: [Capability; 6] = [
        Capability::CreatePdf,
        Capability::SaveToPath,
        Capability::SaveDialog,
        Capability::ConvertHtml,
        Capability::Print,
        Capability::ListPrinters,
    ];
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Printer {
    pub name: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrintJob {
    pub id: i64,
}

pub trait Backend: Send + Sync {
    fn supports(&self, capability: Capability) -> bool;

    fn create_pdf(
        &self,
        source: &PdfSource,
        options: &ExportOptions,
    ) -> BackendFuture<'_, Result<Vec<u8>, PdfExportError>>;

    fn save_pdf(
        &self,
        source: &PdfSource,
        options: &ExportOptions,
        path: &Path,
    ) -> BackendFuture<'_, Result<PathBuf, PdfExportError>>;

    fn pick_save_path(
        &self,
        suggested_name: &str,
    ) -> BackendFuture<'_, Result<Option<PathBuf>, PdfExportError>>;

    fn convert_html(
        &self,
        html: &str,
        options: &HtmlOptions,
    ) -> BackendFuture<'_, Result<Vec<u8>, PdfExportError>>;

    fn print_pdf(
        &self,
        pdf: &[u8],
        options: &PrintOptions,
    ) -> BackendFuture<'_, Result<PrintJob, PdfExportError>>;

    fn list_printers(&self) -> BackendFuture<'_, Result<Vec<Printer>, PdfExportError>>;

    fn cancel(&self) -> BackendFuture<'_, Result<(), PdfExportError>>;

    fn waits_for_user(&self, capability: Capability) -> bool {
        capability == Capability::SaveDialog
    }

    fn exports_with_dialog(&self) -> bool {
        false
    }

    fn export_with_dialog<'a>(
        &'a self,
        _source: &'a PdfSource,
        _options: &'a ExportOptions,
        _suggested_name: &'a str,
    ) -> BackendFuture<'a, Result<PathBuf, PdfExportError>> {
        Box::pin(std::future::ready(Err(PdfExportError::new(
            ErrorKind::NotSupported,
        ))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_capability_has_the_name_ts_uses() {
        let names = [
            (Capability::CreatePdf, "createPdf"),
            (Capability::SaveToPath, "saveToPath"),
            (Capability::SaveDialog, "saveDialog"),
            (Capability::ConvertHtml, "convertHtml"),
            (Capability::Print, "print"),
            (Capability::ListPrinters, "listPrinters"),
        ];
        for (capability, name) in names {
            assert_eq!(capability.name(), name);
        }
        assert_eq!(Capability::ALL.len(), 6);
    }
}
