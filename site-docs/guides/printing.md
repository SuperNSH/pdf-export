---
title: Printing
summary: Send PDF bytes to a printer on native platforms, or to the browser print dialog on the web.
---

## Check, then print

`printPdf` takes PDF bytes, usually from `createPdf`. Ask `supports` first, because platform availability can vary and the web's printing goes through the browser's PDF viewer.

```tsx
import { PdfExport, type PdfSource } from "nsh-pdf-export";

const pdf = new PdfExport();

export async function printLabel(source: PdfSource): Promise<string | null> {
  if (!pdf.supports("print")) return null;
  const bytes = await pdf.createPdf(source);
  const job = await pdf.printPdf(bytes, { jobName: "Label", copies: 2 });
  return job.id;
}
```

```rust
use nsh_pdf_export::{
    Capability, ExportOptions, PdfExport, PdfExportError, PdfSource, PrintOptions,
};

pub async fn print_label(
    export: &PdfExport,
    source: &PdfSource,
) -> Result<Option<i64>, PdfExportError> {
    if !export.supports(Capability::Print) {
        return Ok(None);
    }
    let bytes = export.create_pdf(source, &ExportOptions::default()).await?;
    let options = PrintOptions {
        job_name: Some("Label".into()),
        copies: Some(2),
        ..PrintOptions::default()
    };
    let job = export.print_pdf(&bytes, &options).await?;
    Ok(Some(job.id))
}
```

`copies` must be 1 to 999. `listPrinters` returns each printer's name and whether it is the default on macOS, Windows and Linux only. Pass a name as `printerName`, or leave it out to use the default.

## Per platform

- **iOS** shows the system print sheet. Passing `printerName` fails with `ERR_PDF_EXPORT_INVALID_ARGUMENT`. The job id is a counter made by the library.
- **macOS** prints through CUPS and can list printers.
- **Windows** draws the PDF pages and sends them to the spooler; it can list printers and choose one by name. Each copy is printed in the same job.
- **Linux** sends the PDF to CUPS and can list printers.
- **Android** shows the system print dialog. Passing `printerName` or `copies` other than 1 fails with `ERR_PDF_EXPORT_INVALID_ARGUMENT`. Listing printers is `ERR_PDF_EXPORT_NOT_SUPPORTED`.
- **Web** loads the PDF into a hidden `blob:` iframe and calls the PDF viewer's `print()`. The browser owns the printer choice and dialog; `copies` other than 1 or any `printerName` fails with `ERR_PDF_EXPORT_INVALID_ARGUMENT`, and `listPrinters` fails with `ERR_PDF_EXPORT_NOT_AVAILABLE`. The job id only says the print call was requested, not that a page printed. Some browsers' PDF viewers can print blank pages from an iframe, and iOS may print the page instead of the PDF; there is no fallback window in that case. The call has a one-hour limit and resolves when the viewer's `print()` returns, which can be before the dialog closes. A Content-Security-Policy must allow `blob:` frames.

On iOS and the web the wait for the print dialog is not governed by the 30-second operation limit. On Linux, printing and listing printers stop after 30 seconds; on Windows, listing printers stops after 60 seconds.

Printing on native platforms has been compiled in CI and exercised against local CUPS and Windows print queues, but no runner has a physical printer, and the browser CI test does not open the print dialog. Test on your own hardware. Sources: [linux.rs](https://github.com/SuperNSH/pdf-export/blob/master/src/platform/linux.rs), [windows.rs](https://github.com/SuperNSH/pdf-export/blob/master/src/platform/windows.rs), [apple.rs](https://github.com/SuperNSH/pdf-export/blob/master/src/platform/apple.rs), [web.rs](https://github.com/SuperNSH/pdf-export/blob/master/src/platform/web.rs).
