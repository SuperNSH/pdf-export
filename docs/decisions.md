# Decisions

## Open

None.

## Decided

1. **Reference URLs.** All five canonical URLs from the brief cloned into `.refs/` on 2026-11-09, no redirects, no corrections:
   `DavBfr/dart_pdf` (the `printing` package lives at the repo root, not `packages/printing`),
   `christopherdro/react-native-html-to-pdf`, `fschutt/printpdf`, `longbridge/nsh`, `SuperNSH/biometrics`.
2. **NSH version.** NSH 0.10.1 (moved from 0.4.0 to 0.5.0 on 2026-11-12, to 0.5.1 on 2026-11-17, to 0.6.0 on 2026-11-18, to 0.7.1 on 2026-11-25, to 0.8.0 on 2026-12-02, to 0.8.1 with the root layout, to 0.9.0 on 2026-12-09, to 0.10.0 on 2026-12-18, and to 0.10.1 on 2026-12-18). The CLI CI installs (`NSH_VERSION: v0.10.1`) and `nsh-core = "0.10.1"` match.
3. **Library choice.** `printpdf = { version = "0.12.8", default-features = false }` for PDF creation.
   The default `html` feature pulls the azul layout engine and fontconfig; the ops-based API
   (`PdfDocument` + `PdfPage::new` + `Op` text items + `save`) needs none of that. `convert_html`
   maps to platform engines where one exists and to a coded `ERR_PDF_EXPORT_NOT_SUPPORTED` elsewhere.
4. **Platforms in scope.** Native printing: iOS (`UIPrintInteractionController` via objc2-uikit),
   Windows (winspool RAW passthrough), Linux (libcups FFI). Android's `PrintManager` needs a
   `PrintDocumentAdapter`, which only exists as a Java class an NSH app cannot ship, so the
   Android bridge reports coded `ERR_PDF_EXPORT_NOT_SUPPORTED` in v1; macOS printing and the
   web report coded `ERR_PDF_EXPORT_NOT_SUPPORTED` / `ERR_PDF_EXPORT_NOT_AVAILABLE`. PDF
   creation and saving to an explicit path work on every native target; the web backend
   reports `ERR_PDF_EXPORT_NOT_AVAILABLE` (item 8). Recorded in `docs/parity.md` per API.
5. **Dependency licenses.** Verified from registry metadata (2026-11-17, `cargo metadata`)
   before pinning, closing the brief's research note. Every direct dependency is permissive —
   MIT, Apache-2.0, or an either/or of those with Zlib — so the crate's MIT license holds:
   nsh-core 0.10.1 Apache-2.0; printpdf MIT on native targets (requirement `0.12.8`, lock resolves 0.12.9);
   thiserror, base64, serde_json (dev), jni, ndk-context, libc, windows MIT OR Apache-2.0;
   tokio, objc2, objc2-foundation, block2 MIT; objc2-ui-kit and dispatch2 Zlib OR Apache-2.0 OR MIT.
6. **App fonts and streamed saves.** `ExportOptions.font` carries an app's own TTF/OTF bytes
   through the public API (the crate's vendored Roboto Medium when unset; unparseable bytes
   answer `ERR_PDF_EXPORT_FONT_INVALID`), and `save_pdf` streams printpdf's serializer
   straight into the file writer on native targets (the web backend answers `NotAvailable`),
   so the serialized PDF is never held whole on top of the document model. The model itself
   is still laid out in memory — page-by-page streaming needs an engine lopdf does not offer;
   that is the honest boundary of "stream pages" here.

8. **Web creation is unavailable in v1.** printpdf 0.12.9 is a non-wasm dependency because
   NSH 0.8.1's web build passes `--cfg getrandom_backend="custom"` to every dependency;
   printpdf -> rand 0.10 -> getrandom 0.4 then needs `__getrandom_v03_custom` inside
   printpdf's own wasm module, where the runtime's symbol is not linked. Adding getrandom's
   `wasm_js`, pinning wasm-bindgen/js-sys, defining the symbol in this crate, and using the
   memory backend only in the demo all still fail at that link. The `WebBackend` therefore
   supports nothing and `createPdf`/`savePdf` answer `ERR_PDF_EXPORT_NOT_AVAILABLE`; the web
   demo still packages and shows the code. Revisit when printpdf supports NSH's wasm ABI.
