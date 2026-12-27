---
title: Creating & Saving
summary: Build pages of text, choose a size and font, and write the file.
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

The built-in font is Roboto Medium. It has Latin, Greek and Cyrillic letters, but no Arabic, Chinese or Devanagari. Pass your own `font` for those.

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

`savePdf` creates missing parent folders and replaces an existing file. It writes straight to the file, so a failed write can leave a partial one. Pass an absolute path your app can write to.

## Save dialog

`savePdfWithDialog` asks where to save, then writes. Dismissing the dialog fails with `ERR_PDF_EXPORT_CANCELLED`. The suggested name defaults to `document.pdf` in TSX. On iOS and Android there is no dialog, so use `savePdf` with a path.

## Cancel and timeout

Each operation is limited to 30 seconds by default. [Printing](/pdf-export/latest/docs/guides/printing/) has fixed caps too. `cancel` ends the pending call with `ERR_PDF_EXPORT_CANCELLED`. With nothing running, it fails with `ERR_PDF_EXPORT_IN_PROGRESS`.

The limit includes the time a save dialog is open. Raise it if people may take longer to pick a folder.

A cancel or timeout ends your call. It does not stop a file write or a print job that has already started. On iOS it also dismisses the print sheet.

In TSX, `savePdfWithDialog` still writes the file if a path is picked after the call was cancelled or timed out.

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
| `ERR_PDF_EXPORT_WRITE_FAILED` | The file could not be written |
| `ERR_PDF_EXPORT_NO_PRINTER` | No printer is available |
| `ERR_PDF_EXPORT_PRINT_FAILED` | The print job failed |
| `ERR_PDF_EXPORT_BACKEND` | Any other platform failure |

No error message contains your text, a path or a printer name.
