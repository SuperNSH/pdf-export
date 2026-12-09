# Changelog

## [Unreleased]

- Require NSH 0.9.
- Web: keep printpdf out of the wasm build; `createPdf` and `savePdf` answer `ERR_PDF_EXPORT_NOT_AVAILABLE` there until printpdf supports NSH's wasm getrandom ABI. The web demo still packages and shows the code.

## [0.1.0] - 2026-11-24

- First release on crates.io.
