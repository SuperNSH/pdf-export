# Changelog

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
