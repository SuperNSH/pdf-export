# Goals: nsh-pdf-export

What this library is for, what "done" means, and the list the tests are named against. `docs/decisions.md` records why each choice was made; `docs/parity.md` records what each API does on each platform and the run that covers it.

## Goals

1. **Create PDFs from app content.** The app supplies pages of text — v1 is text-only (`PdfSource { kind: "text", title, pages }`) — and the library renders them with its own layout engine (`src/layout/`, `krilla 0.8.2` and `harfrust 0.16.2`). Creation is pure Rust, so `createPdf` and `saveToPath` work on every native target and in the browser's wasm32 module. The engine needs font bytes: the app's own ride in `ExportOptions.font`, unset falls back to the crate's vendored font, and bytes that will not parse are `FontInvalid`. Native targets can fall back to system fonts; the web has none, so missing glyphs are `GlyphMissing`.
2. **Print where the platform allows.** iOS prints through `UIPrintInteractionController`, macOS and Linux through CUPS, Windows through the spooler from rendered pages, and Android through `PrintManager`. The web opens the browser's print dialog from the PDF viewer as a best-effort path. Unsupported options or platforms refuse with a stable code, never a hang.
3. **One API, two languages.** The Rust crate `nsh_pdf_export` at the repo root and the TypeScript package `nsh-pdf-export` at `tsx/` expose the same names with the same behaviour: `createPdf`, `savePdf`, `savePdfWithDialog`, `convertHtml`, `printPdf`, `listPrinters`, `cancel`, `supports`. The repo is laid out like the other SuperNSH libraries: the root `Cargo.toml` is the library package with `[workspace] exclude = ["examples"]`, the TypeScript in `tsx/`, tests in `tests/`, examples in `examples/`, docs in `docs/`, CI in `.github/workflows/`.
4. **Everything is testable without a device.** Platform work sits behind the `Backend` trait (`supports`, `create_pdf`, `save_pdf`, `pick_save_path`, `convert_html`, `print_pdf`, `list_printers`, `cancel`, `waits_for_user`, `exports_with_dialog`, `export_with_dialog`). `FakeBackend` (Rust, `fake.rs`) and `memoryBackend` (TS, `memory.ts`) script per-method outcomes, delays and a call log, so every rule below runs on every CI runner. The real wasm backend has browser checks in `examples/tsx-app/tests/web.test.tsx`.

### Platform scope

| Platform | createPdf, saveToPath | saveDialog | print | listPrinters | convertHtml |
|---|---|---|---|---|---|
| iOS | yes | yes (document picker) | yes | `NotSupported` | yes (WKWebView) |
| macOS | yes | yes | yes (CUPS) | yes | yes (WKWebView) |
| Windows | yes | yes | yes (spooler, rendered pages) | yes | yes (WebView2) |
| Linux | yes | yes | yes (CUPS) | yes | yes when WebKitGTK 6 is installed, otherwise `NotAvailable` |
| Android | yes | yes (system picker) | yes (`PrintManager`) | `NotSupported` | yes (Android WebView) |
| Web | yes: creates in wasm and downloads the named file | Chromium save picker when available, otherwise named download | best effort browser print dialog; one copy and no printer name | `NotAvailable` | `NotAvailable` |

On a target the crate compiles for but no bridge knows, the unsupported backend answers: creation still works, and platform-only capabilities resolve `NotAvailable`. `docs/parity.md` restates this per API with the test that covers it. Web capabilities depend on the browser and are not exercised against a print dialog or save picker in CI.

## Acceptance criteria

A behaviour counts as done when all of this holds:

- The gates pass in CI on every push to `master` and on pull requests. They are host-side only; no emulator and no device is needed to run them:

  ```sh
  cargo fmt --all -- --check
  cargo clippy -p nsh-pdf-export --all-targets --all-features -- -D warnings
  cargo test -p nsh-pdf-export --all-features --no-fail-fast
  (cd examples/tsx-app && nsh check && nsh test)
  (cd examples/tsx-app && nsh test --target web tests/web.test.tsx)
  (cd examples/demo && nsh check)
  ```

- Every behaviour has a test in both languages, under the same name, except where a language owns the behavior alone: cases 1–22 run identically in both, the engine-real cases 23–25 (app font rendering, its invalid-bytes refusal, the written save) are Rust-only because the real engine lives in the crate, and case 26 is TypeScript-only because it asserts the boundary pass-through the TS side owns. The Rust tests live in `tests/`, the TypeScript tests in `examples/tsx-app/tests/`. A test is seen to fail once before it counts.
- Every call resolves exactly once: a success, a coded failure, or a cancel. It never hangs and never resolves twice. One operation runs at a time per `PdfExport` instance: a second concurrent call resolves `InProgress`, the first is unaffected, and once an operation settles — any way it settles — the instance accepts the next call.
- Failures are coded errors only: one of the thirteen kinds below, each with fixed wording. No panic crosses a call, and no error message holds user data — no html, no path, no printer name.
- Every operation is bounded. Ordinary operations default to 30 seconds; `PdfExport::with_timeout` (Rust) and `withTimeoutMs` (TS) replace that bound. Save dialogs — including the web save picker — and web print wait for the user with a one-hour bound instead. On expiry the call resolves `Timeout` once and `cancel()` is attempted on the backend.
- `cancel()` with an active operation is `Ok`, and that operation resolves `Cancelled`; with no active operation it resolves `InProgress`. A late answer from the backend, arriving after a cancel or a timeout, is dropped: the caller has already resolved.
- The save dialog answering "no path" — the user cancelled it — resolves `savePdfWithDialog` as `Cancelled`.

## Errors

`PdfExportError` in Rust (`error.rs`) and TypeScript (`errors.ts`): thirteen kinds, the same codes, the same messages, word for word. Rust: `ErrorKind` is `#[non_exhaustive]` and `Copy`, `PartialEq`, `Eq`, `Hash`; `Display` prints the message; `code()`, `kind()` and `status()` read it back, `status` holding a platform status where one exists. TypeScript: `PdfExportErrorCode` is the union of the thirteen codes; `asPdfExportError` maps a host rejection whose message starts `"<CODE>: "` to that code, and anything unknown to `Backend`.

| Kind | Code | Message |
|---|---|---|
| `NotAvailable` | `ERR_PDF_EXPORT_NOT_AVAILABLE` | PDF export is not available on this platform. |
| `NotSupported` | `ERR_PDF_EXPORT_NOT_SUPPORTED` | This capability is not supported here yet. |
| `InvalidArgument` | `ERR_PDF_EXPORT_INVALID_ARGUMENT` | An argument is empty or not allowed on this platform. |
| `Cancelled` | `ERR_PDF_EXPORT_CANCELLED` | The operation was cancelled. |
| `Timeout` | `ERR_PDF_EXPORT_TIMEOUT` | The operation timed out. Try again. |
| `InProgress` | `ERR_PDF_EXPORT_IN_PROGRESS` | Another export or print is already running. Wait for it to finish. |
| `FontNotFound` | `ERR_PDF_EXPORT_FONT_NOT_FOUND` | The requested font is not available. |
| `FontInvalid` | `ERR_PDF_EXPORT_FONT_INVALID` | The font bytes could not be read. |
| `GlyphMissing` | `ERR_PDF_EXPORT_GLYPH_MISSING` | No available font can draw some of the text. |
| `WriteFailed` | `ERR_PDF_EXPORT_WRITE_FAILED` | The file could not be written. |
| `NoPrinter` | `ERR_PDF_EXPORT_NO_PRINTER` | No printer is available. |
| `PrintFailed` | `ERR_PDF_EXPORT_PRINT_FAILED` | The print job failed. |
| `Backend` | `ERR_PDF_EXPORT_BACKEND` | The platform's PDF export service failed. |

The native module (`nsh-pdf-export/native`) rejects with a message of the form `"<CODE>: <message>"`; `rust.ts` settles every rejection through `asPdfExportError`, so both languages see the same code.

## Edge cases

Twenty-six named cases, grouped. The name is the test name; cases 1–22 are identical in both languages, 23–25 are Rust-only (the real engine) and 26 is TypeScript-only (the boundary pass-through). The Rust test is in `tests/`, the TypeScript test in `examples/tsx-app/tests/`.

### Arguments

| # | Test | Checks |
|---|---|---|
| 1 | `convert_html_empty_html_is_invalid_argument` | Empty or whitespace-only html resolves `InvalidArgument`. |
| 2 | `create_pdf_empty_pages_is_invalid_argument` | A source with no pages resolves `InvalidArgument`. |
| 4 | `custom_page_size_zero_is_invalid_argument` | A custom page size with zero, negative or non-finite mm resolves `InvalidArgument`. |
| 20 | `page_size_system_default_respects_locale` | `systemDefault("en-US")` is `letter`, any other locale `a4`; `sizeMm` returns the fixed table (A4 210x297, A3 297x420, A5 148x210, Letter 215.9x279.4, Legal 215.9x355.6, Tabloid 279.4x431.8). |

`PrintOptions.copies` outside 1..=999 resolves `InvalidArgument` under the same rule; it has no named case of its own.

### Fonts

| # | Test | Checks |
|---|---|---|
| 5 | `create_pdf_without_font_is_font_not_found` | Creating a PDF with no font bytes resolves `FontNotFound`. |
| 6 | `create_pdf_with_bad_font_bytes_is_font_invalid` | Font bytes that will not parse resolve `FontInvalid`. |
| 23 | `create_pdf_with_app_font_renders` | The app's own font in `ExportOptions.font` renders real bytes through the public API. |
| 24 | `create_pdf_with_invalid_app_font_is_font_invalid` | App font bytes that will not parse resolve `FontInvalid` through the public API — never swapped for the crate's font. |
| 26 | `create_pdf_with_app_font_passes_it_to_the_backend` | (TypeScript) the font bytes reach the backend untouched, as the call log shows. |

### Filesystem

| # | Test | Checks |
|---|---|---|
| 7 | `save_pdf_to_unwritable_path_is_write_failed` | Saving to a path the process cannot write resolves `WriteFailed`. |
| 8 | `save_dialog_cancel_is_cancelled` | The save dialog answered with no path — the user cancelled — resolves `Cancelled`. |

### Lifecycle

| # | Test | Checks |
|---|---|---|
| 9 | `second_concurrent_call_is_in_progress` | A second call while one runs resolves `InProgress`; the first is unaffected. |
| 10 | `cancel_cancels_active_op_exactly_once` | `cancel()` with an active operation is `Ok` and the operation resolves `Cancelled` exactly once; a second `cancel` resolves `InProgress`. |
| 11 | `cancel_and_late_answer_resolves_once_cancelled` | A scripted backend answer arriving after the cancel is dropped; the caller saw `Cancelled`, exactly once. |
| 12 | `bounded_wait_is_timeout_never_hangs` | A backend slower than the bound resolves `Timeout` exactly once — the fake still answers once afterwards — and the instance takes the next call. |
| 21 | `in_progress_cleared_when_operation_settles` | After an operation settles, the next call starts instead of resolving `InProgress`. |
| 22 | `error_message_holds_no_user_data` | No error message contains the html, the path or the printer name the call was given. |

### Platform matrix

| # | Test | Checks |
|---|---|---|
| 13 | `print_with_no_printers_is_no_printer` | Printing with no printer available resolves `NoPrinter`. |
| 14 | `print_to_unknown_printer_is_no_printer` | A `printerName` matching no installed printer resolves `NoPrinter`. |
| 15 | `web_print_is_a_waited_user_dialog_without_printer_listing` | The web backend marks print and the save dialog as waiting for the user, refuses copies other than 1 and any printer name with `InvalidArgument`, and has no printer listing. |
| 16 | `android_print_is_not_supported` | The Android bridge refuses print off Android with `NotSupported`. |
| 17 | `macos_print_is_not_supported_in_v1` | The Apple bridge refuses print off Apple platforms with `NotSupported`. |
| 18 | `convert_html_is_refused_without_a_converter` | `convertHtml` resolves `NotSupported` on platforms without a converter and `NotAvailable` on the web. |

### Engine

| # | Test | Checks |
|---|---|---|
| 3 | `create_pdf_blank_page_is_valid_pdf` | A page with no lines still produces bytes starting `%PDF-`. |
| 19 | `create_pdf_large_document_resolves` | 500 pages resolve with a `%PDF-` header and no hang. |
| 25 | `save_pdf_writes_the_document_to_the_file` | A save creates parents, replaces the file atomically and the written file starts `%PDF-` and holds the whole document. |

The engine cases render with the test font vendored at `assets/export-test-font.ttf` and assert the output starts `%PDF-`. The document is laid out and serialized in memory; native saves write the bytes to a temporary file and rename it over the target, keeping the old file if the write fails. `docs/decisions.md` records the engine boundary.
