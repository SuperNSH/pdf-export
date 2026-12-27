---
title: Printing
summary: Send PDF bytes to a printer on iOS, Windows and Linux.
---

## Check, then print

`printPdf` takes PDF bytes, usually from `createPdf`. Ask `supports` first, because macOS, Android and the web do not print.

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

`copies` must be 1 to 999. `listPrinters` returns each printer's name and whether it is the default, on Windows and Linux only. Pass a name as `printerName`, or leave it out to use the default.

## Per platform

- **Linux** sends the PDF to CUPS.
- **Windows** passes the bytes to the spooler as raw data, so the printer itself has to understand PDF. Each copy is a separate job and the last job id is returned.
- **iOS** shows the system print sheet. Passing `printerName` fails with `ERR_PDF_EXPORT_INVALID_ARGUMENT`, and `copies` is not passed to the sheet. The job id is a counter made by the library.

On iOS the time limit also covers the time the print sheet is open. Raise it with `withTimeoutMs` or `with_timeout`, up to the 300 seconds the sheet is waited for.

On Windows and Linux, printing and listing printers stop after 30 seconds. A higher limit does not change that.

Printing has been compiled in CI but no job has been sent from it on a runner. Test on your own hardware. Sources: [linux.rs](https://github.com/SuperNSH/pdf-export/blob/master/src/platform/linux.rs), [windows.rs](https://github.com/SuperNSH/pdf-export/blob/master/src/platform/windows.rs), [apple.rs](https://github.com/SuperNSH/pdf-export/blob/master/src/platform/apple.rs).
