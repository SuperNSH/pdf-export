use std::fmt;

#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    NotAvailable,
    NotSupported,
    InvalidArgument,
    Cancelled,
    Timeout,
    InProgress,
    FontNotFound,
    FontInvalid,
    GlyphMissing,
    WriteFailed,
    NoPrinter,
    PrintFailed,
    Backend,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{}", .kind.message())]
pub struct PdfExportError {
    kind: ErrorKind,
    status: Option<i64>,
}

impl PdfExportError {
    pub fn new(kind: ErrorKind) -> Self {
        Self { kind, status: None }
    }

    #[must_use]
    pub fn with_status(kind: ErrorKind, status: i64) -> Self {
        Self {
            kind,
            status: Some(status),
        }
    }

    pub fn kind(&self) -> ErrorKind {
        self.kind
    }

    pub fn status(&self) -> Option<i64> {
        self.status
    }

    pub fn code(&self) -> &'static str {
        self.kind.code()
    }
}

impl ErrorKind {
    pub fn code(self) -> &'static str {
        match self {
            ErrorKind::NotAvailable => "ERR_PDF_EXPORT_NOT_AVAILABLE",
            ErrorKind::NotSupported => "ERR_PDF_EXPORT_NOT_SUPPORTED",
            ErrorKind::InvalidArgument => "ERR_PDF_EXPORT_INVALID_ARGUMENT",
            ErrorKind::Cancelled => "ERR_PDF_EXPORT_CANCELLED",
            ErrorKind::Timeout => "ERR_PDF_EXPORT_TIMEOUT",
            ErrorKind::InProgress => "ERR_PDF_EXPORT_IN_PROGRESS",
            ErrorKind::FontNotFound => "ERR_PDF_EXPORT_FONT_NOT_FOUND",
            ErrorKind::FontInvalid => "ERR_PDF_EXPORT_FONT_INVALID",
            ErrorKind::GlyphMissing => "ERR_PDF_EXPORT_GLYPH_MISSING",
            ErrorKind::WriteFailed => "ERR_PDF_EXPORT_WRITE_FAILED",
            ErrorKind::NoPrinter => "ERR_PDF_EXPORT_NO_PRINTER",
            ErrorKind::PrintFailed => "ERR_PDF_EXPORT_PRINT_FAILED",
            ErrorKind::Backend => "ERR_PDF_EXPORT_BACKEND",
        }
    }

    pub fn message(self) -> &'static str {
        match self {
            ErrorKind::NotAvailable => "PDF export is not available on this platform.",
            ErrorKind::NotSupported => "This capability is not supported here yet.",
            ErrorKind::InvalidArgument => "An argument is empty or not allowed on this platform.",
            ErrorKind::Cancelled => "The operation was cancelled.",
            ErrorKind::Timeout => "The operation timed out. Try again.",
            ErrorKind::InProgress => {
                "Another export or print is already running. Wait for it to finish."
            }
            ErrorKind::FontNotFound => "The requested font is not available.",
            ErrorKind::FontInvalid => "The font bytes could not be read.",
            ErrorKind::GlyphMissing => "No available font can draw some of the text.",
            ErrorKind::WriteFailed => "The file could not be written.",
            ErrorKind::NoPrinter => "No printer is available.",
            ErrorKind::PrintFailed => "The print job failed.",
            ErrorKind::Backend => "The platform's PDF export service failed.",
        }
    }
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_its_code_and_its_message() {
        let pairs = [
            (
                ErrorKind::NotAvailable,
                "ERR_PDF_EXPORT_NOT_AVAILABLE",
                "PDF export is not available on this platform.",
            ),
            (
                ErrorKind::NotSupported,
                "ERR_PDF_EXPORT_NOT_SUPPORTED",
                "This capability is not supported here yet.",
            ),
            (
                ErrorKind::InvalidArgument,
                "ERR_PDF_EXPORT_INVALID_ARGUMENT",
                "An argument is empty or not allowed on this platform.",
            ),
            (
                ErrorKind::Cancelled,
                "ERR_PDF_EXPORT_CANCELLED",
                "The operation was cancelled.",
            ),
            (
                ErrorKind::Timeout,
                "ERR_PDF_EXPORT_TIMEOUT",
                "The operation timed out. Try again.",
            ),
            (
                ErrorKind::InProgress,
                "ERR_PDF_EXPORT_IN_PROGRESS",
                "Another export or print is already running. Wait for it to finish.",
            ),
            (
                ErrorKind::FontNotFound,
                "ERR_PDF_EXPORT_FONT_NOT_FOUND",
                "The requested font is not available.",
            ),
            (
                ErrorKind::FontInvalid,
                "ERR_PDF_EXPORT_FONT_INVALID",
                "The font bytes could not be read.",
            ),
            (
                ErrorKind::GlyphMissing,
                "ERR_PDF_EXPORT_GLYPH_MISSING",
                "No available font can draw some of the text.",
            ),
            (
                ErrorKind::WriteFailed,
                "ERR_PDF_EXPORT_WRITE_FAILED",
                "The file could not be written.",
            ),
            (
                ErrorKind::NoPrinter,
                "ERR_PDF_EXPORT_NO_PRINTER",
                "No printer is available.",
            ),
            (
                ErrorKind::PrintFailed,
                "ERR_PDF_EXPORT_PRINT_FAILED",
                "The print job failed.",
            ),
            (
                ErrorKind::Backend,
                "ERR_PDF_EXPORT_BACKEND",
                "The platform's PDF export service failed.",
            ),
        ];
        for (kind, code, message) in pairs {
            assert_eq!(kind.code(), code, "the code of {kind:?}");
            assert_eq!(kind.message(), message, "the message of {code}");
            assert_eq!(PdfExportError::new(kind).to_string(), message);
            assert_eq!(PdfExportError::new(kind).code(), code);
            assert_eq!(PdfExportError::new(kind).kind(), kind);
            assert_eq!(PdfExportError::new(kind).status(), None);
        }
    }

    #[test]
    fn a_status_rides_along_and_the_display_stays_the_message() {
        let error = PdfExportError::with_status(ErrorKind::PrintFailed, 1032);
        assert_eq!(error.status(), Some(1032));
        assert_eq!(error.kind(), ErrorKind::PrintFailed);
        assert_eq!(error.to_string(), "The print job failed.");
    }

    #[test]
    fn the_kinds_display_as_their_codes() {
        assert_eq!(ErrorKind::Cancelled.to_string(), "ERR_PDF_EXPORT_CANCELLED");
    }
}
