# nsh-pdf-export

Creating PDFs from app content, and printing where the platform allows, for [Native Shell](https://nsh.dev) apps in Rust and in TSX.

What it does:

- Builds a real PDF from the app's own content. v1 takes pages of text; the crate's own layout engine (`krilla` and `harfrust` with `read-fonts`) renders them, so creation works on native targets and in the browser's WebAssembly module.
- Saves the PDF to a path the app names on native platforms, downloads the named file in the browser, or asks the user where to save it (the platform dialog on macOS, Windows, Linux, iOS and Android, or Chromium's save picker on the web with a named download fallback).
- Prints where the platform allows — iOS, macOS, Windows, Linux and Android — and opens the browser's print dialog on the web where the browser's PDF viewer allows it. Elsewhere it refuses with a stable code.
- Runs one operation at a time per instance. Every call resolves exactly once: a result, a coded failure, or a cancel. Nothing hangs.

`docs/goals.md` states the goals, the acceptance criteria, the error kinds and the named edge cases. `docs/decisions.md` says why each choice was made, and `docs/parity.md` says what each API does on each platform and names the test that covers it.

## Install

In the app's directory:

```sh
nsh add nsh-pdf-export
```

Needs NSH 0.11.1 or later. Web apps build the crate into their web runtime with NSH's wasm toolchain; no npm packages are involved.

The TSX imports are `nsh-pdf-export`, `nsh-pdf-export/rust` and `nsh-pdf-export/memory`.

## Try the demo

The demo in `examples/demo` creates a PDF from two pages of text, then saves it through the platform's dialog; on the web it creates the PDF and downloads it (or opens Chromium's save picker). Open it on the web at https://supernsh.github.io/pdf-export/, or download a build of the latest `master`:

| Platform | Download |
|---|---|
| macOS (Apple silicon) | [pdf-export-demo-macos-arm64.zip](https://github.com/SuperNSH/pdf-export/releases/latest/download/pdf-export-demo-macos-arm64.zip) |
| macOS (Intel) | [pdf-export-demo-macos-x86_64.zip](https://github.com/SuperNSH/pdf-export/releases/latest/download/pdf-export-demo-macos-x86_64.zip) |
| Linux x86_64 | [pdf-export-demo-linux-x86_64.tar.gz](https://github.com/SuperNSH/pdf-export/releases/latest/download/pdf-export-demo-linux-x86_64.tar.gz) |
| Linux arm64 | [pdf-export-demo-linux-arm64.tar.gz](https://github.com/SuperNSH/pdf-export/releases/latest/download/pdf-export-demo-linux-arm64.tar.gz) |
| Windows x86_64 | [pdf-export-demo-windows-x86_64.zip](https://github.com/SuperNSH/pdf-export/releases/latest/download/pdf-export-demo-windows-x86_64.zip) |
| Windows arm64 | [pdf-export-demo-windows-arm64.zip](https://github.com/SuperNSH/pdf-export/releases/latest/download/pdf-export-demo-windows-arm64.zip) |
| iOS simulator | [pdf-export-demo-ios-simulator.zip](https://github.com/SuperNSH/pdf-export/releases/latest/download/pdf-export-demo-ios-simulator.zip) |
| Android (arm64) | [pdf-export-demo-android.apk](https://github.com/SuperNSH/pdf-export/releases/latest/download/pdf-export-demo-android.apk) |
| Web (static site) | [pdf-export-demo-web.tar.gz](https://github.com/SuperNSH/pdf-export/releases/latest/download/pdf-export-demo-web.tar.gz) |

- **macOS:** the app is signed ad hoc, not notarized, and needs macOS 14 or later. macOS quarantines what a browser downloads, so clear that before opening it: `xattr -dr com.apple.quarantine <the unzipped .app>`.
- **iOS simulator:** an arm64 simulator build, so it needs Xcode with an iOS simulator runtime on an Apple silicon Mac. Unzip it and install it on a booted simulator with `xcrun simctl install booted <the unzipped .app>`, or drag the `.app` onto the simulator window.
- **Web:** unzip the site and serve it over HTTPS or localhost (the save picker requires a secure context; ordinary downloads work on any origin).

## Install and use it in Rust

Add the crate to `Cargo.toml`:

```toml
[dependencies]
nsh-pdf-export = "0.6"
```

```rust
use nsh_pdf_export::{ExportOptions, PdfExport, PdfSource};

let source = PdfSource::text("Notes", vec!["Hello PDF".into()]);
let export = PdfExport::with_default_backend();
let bytes = export.create_pdf(&source, &ExportOptions::default()).await?;
export
    .save_pdf(&source, &ExportOptions::default(), "notes.pdf".as_ref())
    .await?;
```

Match `error.kind()` for the cases the app handles, such as `Cancelled` or `NoPrinter`; `error.code()` gives the stable string and `error.status()` the platform status where one exists. `PdfExport::new(backend)` takes any `Backend`, and `FakeBackend` scripts results for tests.

## Install and use it in TSX

After `nsh add nsh-pdf-export`, import as below. From a local checkout instead, add a path dependency in the app's `nsh.json`:

```json
{
  "name": "My app",
  "id": "com.example.app",
  "version": "0.1.0",
  "build": 1,
  "entry": "App.tsx",
  "dependencies": {
    "nsh-pdf-export": { "path": "path/to/pdf-export" }
  }
}
```

```tsx
import { mount, Text, View } from "nsh";
import { PdfExport, PdfExportError, type PdfSource } from "nsh-pdf-export";

const pdf = new PdfExport();

function App() {
  const saveNotes = () => {
    const source: PdfSource = { kind: "text", title: "Notes", pages: [{ lines: ["Hello PDF"] }] };
    pdf.savePdf(source, undefined, "notes.pdf").then(
      (saved) => console.log(saved),
      (error: unknown) =>
        console.log(error instanceof PdfExportError ? error.code : "unknown error"),
    );
  };
  return (
    <View class="flex-1 p-4">
      <Text role="button" onPress={saveNotes} class="rounded-(--radius) bg-muted px-3 py-2">Save PDF</Text>
    </View>
  );
}

mount(App);
```

On native targets `savePdf` returns the path written. On the web it triggers a browser download named after the path's file name and returns that file name; directories are ignored.

Every rejection settles as a `PdfExportError` with a `code` such as `ERR_PDF_EXPORT_CANCELLED` and the same message the Rust side prints; `asPdfExportError(error)` maps anything a host throws onto the same codes. `memoryBackend()` from `nsh-pdf-export/memory` scripts results for tests, and `rustBackend()` from `nsh-pdf-export/rust` is the backend `new PdfExport()` uses.

`examples/demo` is a complete app: it creates a PDF and saves it. `examples/tsx-app` holds the TSX example and the `nsh test` suite, including web checks in `tests/web.test.tsx`, and `examples/rust-app` holds the Rust example and its headless test.

## Layout

- `src/`: the Rust crate and native module — the error kinds, options, the layout and PDF engine under `src/layout`, the `Backend` trait with one bridge per platform (including `src/platform/web.rs` and its wasm browser bindings), and `FakeBackend`, plus the `nsh-pdf-export/native` module.
- `tsx/`: the TypeScript module — the same API over the native module, with `memoryBackend` and `rustBackend`.
- `tests/`: Rust integration tests.
- `examples/demo/`: the NSH demo app packaged for all platforms.
- `examples/tsx-app/`: the TSX example and test suite.
- `examples/rust-app/`: the Rust example and headless test.
- `assets/`: the vendored font the engine embeds when the app supplies none; the tests render with it too.
- `docs/`: `brief.md`, `goals.md`, `decisions.md`, `parity.md`.

## Platforms

What each capability does on each platform in v0.6:

| Platform | createPdf, saveToPath | saveDialog | print | listPrinters | convertHtml |
|---|---|---|---|---|---|
| iOS | yes | yes (document picker) | yes (`UIPrintInteractionController`) | `ERR_PDF_EXPORT_NOT_SUPPORTED` | yes (WKWebView) |
| macOS | yes | yes | yes (CUPS) | yes | yes (WKWebView) |
| Windows | yes | yes | yes (spooler, rendered pages) | yes | yes (WebView2) |
| Linux | yes | yes | yes (CUPS) | yes | yes when WebKitGTK 6 is installed, otherwise `ERR_PDF_EXPORT_NOT_AVAILABLE` |
| Android | yes | yes (system picker, `content:` URI) | yes (`PrintManager`) | `ERR_PDF_EXPORT_NOT_SUPPORTED` | yes (Android WebView) |
| Web | yes: creates in wasm and downloads the named file | Chromium save picker when secure context and user gesture allow, otherwise named download | best effort: browser print dialog from the PDF viewer (one copy, no printer name) | `ERR_PDF_EXPORT_NOT_AVAILABLE` | `ERR_PDF_EXPORT_NOT_AVAILABLE` |

Printing takes PDF bytes and a `PrintOptions` (`printerName`, `jobName`, `copies` 1..=999). `listPrinters()` works on macOS, Windows and Linux. On Android and iOS it resolves `ERR_PDF_EXPORT_NOT_SUPPORTED`; on the web it resolves `ERR_PDF_EXPORT_NOT_AVAILABLE`. On a target no bridge knows, creation still works and platform-only capabilities resolve `ERR_PDF_EXPORT_NOT_AVAILABLE`.

Limits:

- **Text only.** `PdfSource` carries `kind: "text"`. On the web there is no system-font fallback: text uses the app's `font` or the bundled font and unsupported characters resolve `ERR_PDF_EXPORT_GLYPH_MISSING`.
- **HTML conversion is not in the browser.** `convertHtml` uses the platform web view on iOS, macOS, Windows, Linux (WebKitGTK) and Android; on the web there is no browser API that returns PDF bytes, so it resolves `ERR_PDF_EXPORT_NOT_AVAILABLE`.
- **Web creation is synchronous on the main thread.** The wasm engine lays out and renders the whole document before returning; the page does not respond until it finishes, so keep documents small.
- **Web saving is a download.** `savePdf` uses an anchor download with a `blob:` URL; the browser decides where the file goes and whether it prompts, so the returned path is only the file name. `savePdfWithDialog` calls `showSaveFilePicker` after generating the PDF when the browser provides it in a secure context during a user gesture (Chrome/Edge 86+); cancellation resolves `ERR_PDF_EXPORT_CANCELLED` and other picker failures fall back to the named download. Firefox, Safari and iOS use the download. A blocked or failed download is not reported.
- **Web printing is best effort.** `printPdf` loads the PDF into a hidden `blob:` iframe and calls the PDF viewer's `print()`. The browser owns the dialog, printer choice and copies; `copies` other than 1 and any `printerName` resolve `ERR_PDF_EXPORT_INVALID_ARGUMENT`. The returned job id means the print call was made, not that anything printed. The call is not governed by the 30-second operation timeout; it resolves when the viewer's `print()` returns, which can be before the dialog closes. A Content-Security-Policy must allow `blob:` frames. Some browsers' PDF viewers print blank pages from an iframe or, on iOS, print the page instead of the PDF. `cancel()` resolves the pending call but does not close a print or save dialog the browser already opened.
- **Saves are atomic on native targets.** `savePdf` creates missing parent folders, writes to a temporary file beside the target and replaces the target on success; a failed write keeps the old file. The whole document is laid out and serialized in memory first. On the web the bytes are held in wasm memory and handed to the browser.
- **One operation at a time per instance.** A second concurrent call resolves `ERR_PDF_EXPORT_IN_PROGRESS` and the first is unaffected. A second instance runs a second export concurrently.
- **Every operation resolves.** Non-dialog operations default to 30 seconds; `withTimeoutMs` (Rust: `with_timeout`) replaces that bound. Save dialogs and web print wait for the user. Expiry resolves `ERR_PDF_EXPORT_TIMEOUT`, and `cancel()` is attempted on the backend.
- **No error message holds user data.** Not the html, not the path, not the printer name.

## What CI does, and what it does not

CI runs on every push to `master` and on pull requests, on GitHub's runners:

- **Format**: `cargo fmt --all -- --check` for the root crate and `examples/rust-app`.
- **Rust** on Linux, macOS and Windows: Clippy with `-D warnings` over all targets and the test suite for `nsh-pdf-export` and `examples/rust-app`. Through `FakeBackend` the suite covers the front API's rules — one operation at a time, resolve-once, cancel, the bound — and the engine renders real output asserted to start `%PDF-`, including a 500-page document. Ignored tests on the runners also send real jobs to CUPS and the Windows spooler, convert HTML where the platform engine is available, and read rendered PDFs back with poppler.
- **Package**: `scripts/publish-crates.sh verify` and `scripts/check-nsh-add.sh`, which installs the packaged `.crate` into a fresh TSX app with `nsh add --path` and checks all three exports.
- **Cross-check** for Android and wasm: Clippy for each target, which compiles each platform's bridge including the web-sys browser bindings. Clippy for iOS and the iOS simulator runs in the macOS Rust job.
- **TypeScript**: `nsh check`, `nsh build` with no warnings, and `nsh test` in `examples/tsx-app`, then `nsh test --target web tests/web.test.tsx` in headless Chrome for the real wasm backend (capabilities, PDF creation, a named download, HTML/printer/argument refusals), plus `nsh check` in `examples/demo`.
- **Demo**, on `master` only (or manual dispatch with `demo: true`): NSH 0.11.1 is installed with its official installer, `examples/demo` is packaged for macOS, Linux and Windows (x86_64 and arm64), the iOS simulator, Android and the web, and the `latest` release is replaced with those builds.
- **Pages**, on `master` only: the demo's web build is deployed to GitHub Pages at https://supernsh.github.io/pdf-export/.

The browser job does not open the native print dialog or the save picker, and it does not inspect where the browser put the downloaded file. No runner has a printer, an iOS device or an Android device attached: native printing is compile-checked and exercised against local CUPS and Windows print queues on the desktop runners, but no physical printout exists. `docs/parity.md` names, per capability, the test that covers it; a row there with no passing run is unverified.

## Development

Nothing builds on a developer's machine. GitHub Actions compiles and tests everything; commit, push to `master`, and read the results with `gh run`. `cargo fmt` is the only local command the repo expects.

## License

MIT, as in [LICENSE](LICENSE).
