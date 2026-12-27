mod backend;
mod error;
mod export;
mod fake;
mod layout;
mod native;
mod options;
pub mod platform;
mod task;

use nsh_core::prelude::*;

pub use backend::{Backend, BackendFuture, Capability, PrintJob, Printer};
pub use error::{ErrorKind, PdfExportError};
pub use export::PdfExport;
pub use fake::{FakeBackend, FakeCall};
pub use native::{
    NativeExportOptions, NativeHtmlOptions, NativePageText, NativePdfExport, NativePdfSource,
    NativePrintJob, NativePrintOptions, NativePrinter,
};
pub use options::{
    ExportOptions, HtmlOptions, PageSize, PageText, PdfSource, PdfSourceKind, PrintOptions, SizeMm,
    size_mm, system_default,
};
pub use platform::default_backend;

#[native_module("nsh-pdf-export/native")]
fn native(registry: &mut Registry) {
    registry.class::<NativePdfExport>();
}
