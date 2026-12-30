# Changelog

## [0.6.1] - 2026-12-30

- Require NSH 0.12.0.

## [0.6.0] - 2026-12-28

- Text wraps and continues onto new pages. Right-to-left, Indic and CJK text is shaped with system fonts. The new error `ERR_PDF_EXPORT_GLYPH_MISSING` says that no font can draw a character.
- **Breaking:** `copies` other than 1, or a `printerName`, is `INVALID_ARGUMENT` on Android and the web. A `printerName` is `INVALID_ARGUMENT` on iOS.
- **Breaking:** building on Linux needs GTK 4.
- Android: print, `convertHtml` and a save dialog that returns a `content:` address.
- iOS: a save dialog, `convertHtml`, and `copies`.
- macOS: print, `listPrinters` and `convertHtml`. The crate declares the `com.apple.security.print` entitlement, and saving through the dialog works in a sandboxed app.
- Windows: printing draws the pages instead of sending PDF bytes to the driver. `convertHtml` uses WebView2, and the HTML cannot read local files or network shares.
- Linux: `convertHtml` uses WebKitGTK 6 when it is installed. A program that does not run its own GTK loop may abort at exit after converting HTML.
- Web: create, save and print.
- `convertHtml`: `paddingMm` from 0 to 90, a checked `backgroundColor`, `baseUrl` is used, and JavaScript is off.
- A failed save keeps the file that was there. Time spent in a save or print dialog no longer counts against the timeout, and nothing is written after a cancel.
- CUPS success statuses are no longer errors, and an unreachable CUPS server is an error instead of an empty list. TypeScript errors carry the platform `status`.
- Not possible: listing printers on iOS, Android and the web, and PDF bytes from HTML on the web. Printing on paper was not tested.
- The macOS and iOS simulator jobs' commands passed locally on 2026-12-28 while GitHub's macOS runners were busy.

## [0.5.0] - 2026-12-27

- Require NSH 0.11.1.

## [0.4.0] - 2026-12-24

- Require NSH 0.11.0.
- Migrate save dialog call to `file_dialog().save_file()`.

## [0.3.0] - 2026-12-18

- Require NSH 0.10.0.

## [0.2.0] - 2026-12-09

- Require NSH 0.9.
- Web: keep printpdf out of the wasm build; `createPdf` and `savePdf` answer `ERR_PDF_EXPORT_NOT_AVAILABLE` there until printpdf supports NSH's wasm getrandom ABI. The web demo still packages and shows the code.
- CI run [48341535185](https://github.com/SuperNSH/pdf-export/actions/runs/48341535185) passed every Linux, Windows, Android and web job; with GitHub's macOS runners unavailable, the macOS and iOS jobs' commands passed locally on 2026-12-09.

## [0.1.0] - 2026-11-24

- First release on crates.io.
