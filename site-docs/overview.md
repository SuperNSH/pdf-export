---
title: Overview & Installation
summary: Create text PDFs, save them, and print on iOS, Windows and Linux from Native Shell Rust and TSX apps.
---

## Why nsh-pdf-export

`nsh-pdf-export` builds a PDF from pages of text in your app. You can keep the bytes, save them to a path or through a save dialog, and print on some platforms.

- **Rust crate (`nsh-pdf-export`)**: `PdfExport`, plus `FakeBackend` for tests.
- **TSX package (`nsh-pdf-export`)**: the same operations, running on the Rust crate, plus `memoryBackend` for tests.

## Installation

```bash
nsh add nsh-pdf-export
```

For Rust only:

```bash
cargo add nsh-pdf-export
```

The NSH version it needs is set in [nsh.json](https://github.com/SuperNSH/pdf-export/blob/master/nsh.json). The Linux build links against the CUPS library, so it needs the CUPS development package.

## Quick start

This opens a save dialog, which exists on macOS, Windows and Linux.

```tsx
import { PdfExport, PdfExportError, type PdfSource } from "nsh-pdf-export";

const pdf = new PdfExport();

const source: PdfSource = {
  kind: "text",
  title: "Receipt",
  pages: [{ lines: ["Receipt", "Total: 12.00 EUR"] }],
};

export async function saveReceipt(): Promise<string | null> {
  try {
    return await pdf.savePdfWithDialog(source, { pageSize: "a5" }, "receipt.pdf");
  } catch (error) {
    if (error instanceof PdfExportError && error.code === "ERR_PDF_EXPORT_CANCELLED") return null;
    throw error;
  }
}
```

```rust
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
```

In Rust, build the exporter with `PdfExport::with_default_backend()`.

## Platform support

| Platform | Create and save to a path | Save dialog | Print | List printers |
| --- | --- | --- | --- | --- |
| macOS | Yes | Yes | `ERR_PDF_EXPORT_NOT_SUPPORTED` | `ERR_PDF_EXPORT_NOT_SUPPORTED` |
| iOS | Yes | `ERR_PDF_EXPORT_NOT_SUPPORTED` | Yes | `ERR_PDF_EXPORT_NOT_SUPPORTED` |
| Windows | Yes | Yes | Yes | Yes |
| Linux | Yes | Yes | Yes | Yes |
| Android | Yes | `ERR_PDF_EXPORT_NOT_SUPPORTED` | `ERR_PDF_EXPORT_NOT_SUPPORTED` | `ERR_PDF_EXPORT_NOT_SUPPORTED` |
| Web | `ERR_PDF_EXPORT_NOT_AVAILABLE` | `ERR_PDF_EXPORT_NOT_AVAILABLE` | `ERR_PDF_EXPORT_NOT_AVAILABLE` | `ERR_PDF_EXPORT_NOT_AVAILABLE` |

CI has no printer and no phone. Native printing is compile-checked only, and no save or print dialog has been shown on a runner.

## Limits

- Text only. There is no layout for images, tables or styles.
- `convertHtml` is not implemented. It fails with `ERR_PDF_EXPORT_NOT_SUPPORTED` on every native platform.
- Lines are not wrapped and pages do not overflow. A long line or too many lines run off the page.
- One operation at a time per instance.

## Next

- [Creating and saving](/pdf-export/latest/docs/guides/creating-and-saving/)
- [Printing](/pdf-export/latest/docs/guides/printing/)
- [API reference](/pdf-export/latest/docs/api/rust-and-tsx/)
