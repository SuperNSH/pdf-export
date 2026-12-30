# PDF export: brief

Creating PDFs from app content, and printing where the platform allows.

## Options

- krilla + harfrust: pure Rust PDF creation and text shaping, including wasm32
- Platform web views: HTML to PDF on native targets
- Platform print services: iOS, macOS, Linux, Windows and Android
- Browser APIs: download, save picker and print dialog on the web

## Recommended path

Use the shared layout engine for PDF creation on every target, platform print services
on native platforms, and best-effort browser APIs on the web. `docs/decisions.md`
records the choices and their trade-offs.

## Edge cases to design for

- Font embedding must be verified with the app's fonts
- Large documents use a lot of memory; stream pages
- Page size varies by locale

## Research status

Research done 2026-11-09 by web search and refreshed for the web platform in December
2026. `printpdf` was the initial candidate and was replaced by the current engine before
0.6.0; versions and licences are recorded in `docs/decisions.md`.
