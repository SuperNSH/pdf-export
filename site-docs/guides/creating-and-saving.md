---
title: Creating & Saving
summary: Build pages of text, choose a size and font, and write the file or download it.
---

## The source

A source is a title and a list of pages, each a list of lines. It needs at least one page. You decide where each page ends.

Text is set at 12 pt with 15 mm margins. The default page size is A4.

## Options

| Option | Values |
| --- | --- |
| `pageSize` | `a3`, `a4`, `a5`, `letter`, `legal`, `tabloid`, or `{ widthMm, heightMm }` |
| `title` | Document title. Defaults to the source title |
| `font` | TTF or OTF bytes |

The built-in font is Roboto Medium. It has Latin, Greek and Cyrillic letters, but no Arabic, Chinese or Devanagari. Pass your own `font` for those. Native platforms can also draw characters from system fonts; the web has no system-font fallback, so characters outside the supplied font fail with `ERR_PDF_EXPORT_GLYPH_MISSING`.

## Bytes or a path

```tsx
import { PdfExport, type PdfSource } from "nsh-pdf-export";

const pdf = new PdfExport().withTimeoutMs(60_000);

const source: PdfSource = {
  kind: "text",
  title: "Report",
  pages: [{ lines: ["Page one"] }, { lines: ["Page two"] }],
};

export async function exportReport(path: string): Promise<number> {
  const bytes = await pdf.createPdf(source, { pageSize: "letter" });
  await pdf.savePdf(source, { pageSize: "letter" }, path);
  return bytes.byteLength;
}
```

```rust
use std::{path::Path, time::Duration};

use nsh_pdf_export::{ExportOptions, PageSize, PageText, PdfExport, PdfExportError, PdfSource};

pub async fn export_report(path: &Path) -> Result<usize, PdfExportError> {
    let mut export = PdfExport::with_default_backend();
    export.with_timeout(Duration::from_secs(60));

    let mut source = PdfSource::text("Report", vec!["Page one".into()]);
    source.pages.push(PageText {
        lines: vec!["Page two".into()],
    });
    let options = ExportOptions {
        page_size: Some(PageSize::Letter),
        ..ExportOptions::default()
    };

    let bytes = export.create_pdf(&source, &options).await?;
    export.save_pdf(&source, &options, path).await?;
    Ok(bytes.len())
}
```

On native platforms `savePdf` creates missing parent folders, writes to a temporary file beside the target and replaces the existing file when it succeeds. A failed write keeps the file that was there. Pass a path your app can write to.

On the web `savePdf` triggers a browser download. Only the path's file name is used; directories are ignored and the returned value is that file name. The browser chooses where the file goes, so a blocked or failed download is not reported, and the whole PDF is generated in the wasm module on the main thread.

## Save dialog

`savePdfWithDialog` asks where to save, then writes. Dismissing the dialog fails with `ERR_PDF_EXPORT_CANCELLED`. The suggested name defaults to `document.pdf` in TSX.

- On macOS, Windows and Linux it opens the system save dialog.
- On iOS it opens the document picker; on Android it opens the system picker and returns a `content:` address.
- On the web, Chromium in a secure context with a user gesture opens `showSaveFilePicker` after generating the PDF, and the result is the chosen file name. If the picker is unavailable or fails for another reason, it falls back to downloading the suggested name. Firefox, Safari and iOS use the download fallback. Dismissing the picker fails with `ERR_PDF_EXPORT_CANCELLED`.

## Cancel and timeout

Ordinary operations are limited to 30 seconds by default. `withTimeoutMs` (Rust: `with_timeout`) changes that bound. Save dialogs and web printing wait for the user instead, up to one hour. `cancel` ends the pending call with `ERR_PDF_EXPORT_CANCELLED`. With nothing running, it fails with `ERR_PDF_EXPORT_IN_PROGRESS`.

A cancel or timeout ends your call. It does not stop a file write or print job that has already started. On iOS it also dismisses the print sheet. On the web it does not close a print or save dialog the browser already opened; a file chosen after the call was cancelled is not written.

## Errors

| Code | Meaning |
| --- | --- |
| `ERR_PDF_EXPORT_NOT_AVAILABLE` | Not available on this platform |
| `ERR_PDF_EXPORT_NOT_SUPPORTED` | This operation is not implemented here |
| `ERR_PDF_EXPORT_INVALID_ARGUMENT` | No pages, a bad size, blank HTML or copies out of range |
| `ERR_PDF_EXPORT_CANCELLED` | Cancelled, or the dialog was dismissed |
| `ERR_PDF_EXPORT_TIMEOUT` | The time limit passed |
| `ERR_PDF_EXPORT_IN_PROGRESS` | Another operation is running |
| `ERR_PDF_EXPORT_FONT_NOT_FOUND` | The backend had no font |
| `ERR_PDF_EXPORT_FONT_INVALID` | The font bytes could not be read |
| `ERR_PDF_EXPORT_GLYPH_MISSING` | No available font can draw some of the text |
| `ERR_PDF_EXPORT_WRITE_FAILED` | The file could not be written |
| `ERR_PDF_EXPORT_NO_PRINTER` | No printer is available |
| `ERR_PDF_EXPORT_PRINT_FAILED` | The print job failed |
| `ERR_PDF_EXPORT_BACKEND` | Any other platform failure |

No error message contains your text, a path or a printer name.
