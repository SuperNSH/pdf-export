use std::path::PathBuf;

use nsh_pdf_export::{ErrorKind, ExportOptions, PageSize, PdfExport, PdfExportError, PdfSource};

pub async fn save_receipt(export: &PdfExport) -> Result<Option<PathBuf>, PdfExportError> {
    let source = PdfSource::text("Receipt", vec!["Receipt".into(), "Total: 12.00 EUR".into()]);
    let options = ExportOptions {
        page_size: Some(PageSize::A5),
        ..ExportOptions::default()
    };
    match export.save_pdf_with_dialog(&source, &options, "receipt.pdf").await {
        Ok(path) => Ok(Some(path)),
        Err(error) if error.kind() == ErrorKind::Cancelled => Ok(None),
        Err(error) => Err(error),
    }
}
