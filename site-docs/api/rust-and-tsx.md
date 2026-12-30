---
title: Rust & TSX API
summary: Public exports of nsh-pdf-export.
---

## TSX

| Import | Exports |
| --- | --- |
| `nsh-pdf-export` | `PdfExport`, `PdfExportError`, `pdfExportError`, `asPdfExportError`, `rustBackend`, `memoryBackend`, `sizeMm`, `systemDefault`, and the types below |
| `nsh-pdf-export/rust` | `rustBackend` |
| `nsh-pdf-export/memory` | `memoryBackend`, `MemoryBackend`, `MemoryBackendConfig`, `MemoryCall`, `ScriptedAnswer` |

Types: `Backend`, `Capability`, `ExportOptions`, `HtmlOptions`, `PageText`, `PageSize`, `PdfSource`, `PrintJob`, `PrintOptions`, `Printer`, `PdfExportErrorCode`.

```tsx
new PdfExport(backend?: Backend)

pdf.withTimeoutMs(timeoutMs: number): this
pdf.supports(capability: Capability): boolean
pdf.createPdf(source: PdfSource, options?: ExportOptions): Promise<Uint8Array>
pdf.savePdf(source: PdfSource, options: ExportOptions | undefined, path: string): Promise<string>
pdf.savePdfWithDialog(source: PdfSource, options?: ExportOptions, suggestedName?: string): Promise<string>
pdf.convertHtml(html: string, options?: HtmlOptions): Promise<Uint8Array>
pdf.printPdf(pdf: Uint8Array, options?: PrintOptions): Promise<PrintJob>
pdf.listPrinters(): Promise<Printer[]>
pdf.cancel(): Promise<void>
```

```rust
PdfExport::new(backend: impl Backend + 'static) -> PdfExport
PdfExport::with_default_backend() -> PdfExport

export.with_timeout(bound: Duration) -> &mut PdfExport
export.supports(capability: Capability) -> bool
export.create_pdf(source: &PdfSource, options: &ExportOptions).await
export.save_pdf(source: &PdfSource, options: &ExportOptions, path: &Path).await
export.save_pdf_with_dialog(source: &PdfSource, options: &ExportOptions, suggested_name: &str).await
export.convert_html(html: &str, options: &HtmlOptions).await
export.print_pdf(pdf: &[u8], options: &PrintOptions).await
export.list_printers().await
export.cancel().await
```

`Capability` in TSX is `createPdf`, `saveToPath`, `saveDialog`, `convertHtml`, `print` or `listPrinters`. Rust variants use the same names in PascalCase, such as `CreatePdf`. On the web, `savePdf` returns the downloaded file name, `savePdfWithDialog` uses the Chromium save picker or a named download, `printPdf` opens the browser print dialog, and `convertHtml` and `listPrinters` reject with `ERR_PDF_EXPORT_NOT_AVAILABLE`.

## Testing

`memoryBackend` takes `capabilities`, `delayMs` and a list of scripted answers per operation, and records `calls()`. An answer is a value or `{ error: code }`.

`FakeBackend::new(&capabilities)` has `set_delay`, `queue_create`, `queue_save`, `queue_pick`, `queue_convert`, `queue_print`, `queue_printers` and `calls`. Calls are recorded as `FakeCall` values. Neither builds a real PDF.

## Rust types

- `PdfSource` (`PdfSource::text(title, lines)`), `PdfSourceKind`, `PageText`.
- `ExportOptions`, `HtmlOptions`, `PrintOptions`, `PageSize`, `SizeMm`, `size_mm`, `system_default`.
- `Capability`, `Printer`, `PrintJob`, `Backend`, `BackendFuture`, `default_backend`.
- `PdfExportError` with `kind()`, `code()`, `status()`, and `ErrorKind`.
- `platform`: the per-platform backends.
- `NativePdfExport` and the other `Native*` types: the bridge the TSX package calls.

Source: [lib.rs](https://github.com/SuperNSH/pdf-export/blob/master/src/lib.rs), [index.ts](https://github.com/SuperNSH/pdf-export/blob/master/tsx/index.ts).
