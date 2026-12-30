---
title: Overview & Installation
summary: Create text PDFs, save them, and print on native platforms and the web from Native Shell Rust and TSX apps.
---

## Why nsh-pdf-export

`nsh-pdf-export` builds a PDF from pages of text in your app. You can keep the bytes, save them to a path on native platforms or download them in the browser, and print where the platform allows.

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

The NSH version it needs is set in [nsh.json](https://github.com/SuperNSH/pdf-export/blob/master/nsh.json). The Linux build links against the CUPS library, so it needs the CUPS development package; HTML conversion there needs WebKitGTK 6.

## Quick start

This opens a save dialog on macOS, Windows, Linux, iOS and Android. On the web it opens Chromium's save picker when available and otherwise downloads the named file.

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

| Platform | Create and save | Save dialog | Print | List printers | Convert HTML |
| --- | --- | --- | --- | --- | --- |
| macOS | Yes | Yes | Yes | Yes | Yes |
| iOS | Yes | Yes | Yes | `ERR_PDF_EXPORT_NOT_SUPPORTED` | Yes |
| Windows | Yes | Yes | Yes | Yes | Yes |
| Linux | Yes | Yes | Yes | Yes | Yes with WebKitGTK 6, otherwise `ERR_PDF_EXPORT_NOT_AVAILABLE` |
| Android | Yes | Yes (system picker) | Yes | `ERR_PDF_EXPORT_NOT_SUPPORTED` | Yes |
| Web | Yes: creates in wasm and downloads the named file | Chromium save picker when available, otherwise named download | Best effort through the browser's PDF viewer; one copy and no printer name | `ERR_PDF_EXPORT_NOT_AVAILABLE` | `ERR_PDF_EXPORT_NOT_AVAILABLE` |

CI has no printer and no phone. Native printing is compile-checked and exercised against local print queues on desktop runners; no physical printout exists. The browser CI test does not open the print dialog or the save picker.

## Limits

- Text only. There is no layout for images, tables or styles.
- On the web there is no system-font fallback: text uses your `font` or the bundled font, and missing glyphs fail with `ERR_PDF_EXPORT_GLYPH_MISSING`.
- `convertHtml` returns `ERR_PDF_EXPORT_NOT_AVAILABLE` on the web; a browser cannot turn HTML into PDF bytes.
- `savePdf` returns the chosen path on native platforms and the downloaded file name on the web.
- `printPdf` uses the platform print services on native platforms and the browser's PDF viewer on the web. On the web a print job means the dialog was requested, not that a page printed.
- Lines wrap and continue onto new pages.
- One operation at a time per instance.

## Next

- [Creating and saving](/pdf-export/latest/docs/guides/creating-and-saving/)
- [Printing](/pdf-export/latest/docs/guides/printing/)
- [API reference](/pdf-export/latest/docs/api/rust-and-tsx/)
