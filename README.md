# nsh-pdf-export

Creating PDFs from app content, and printing where the platform allows, for [Native Shell](https://nsh.dev) apps in Rust and in TSX.

What it does:

- Builds a real PDF from the app's own content. v1 takes pages of text; [`printpdf`](https://crates.io/crates/printpdf) renders them, so creation works on every native target; the web backend reports `ERR_PDF_EXPORT_NOT_AVAILABLE` until printpdf supports NSH's wasm getrandom ABI.
- Saves the PDF to a path the app names, or through the desktop save dialog.
- Prints where the platform allows — iOS, Windows, Linux — and refuses with a stable code where it does not.
- Runs one operation at a time per instance. Every call resolves exactly once: a result, a coded failure, or a cancel. Nothing hangs.

`docs/goals.md` states the goals, the acceptance criteria, the twelve error kinds and the twenty-six named edge cases. `docs/decisions.md` says why each choice was made, and `docs/parity.md` says what each API does on each platform and names the test that covers it.

## Install

In the app's directory:

```sh
nsh add nsh-pdf-export
```

Needs NSH 0.11.0 or later.

The TSX imports are `nsh-pdf-export`, `nsh-pdf-export/rust` and `nsh-pdf-export/memory`.

## Try the demo

The demo in `examples/demo` creates a PDF from two pages of text, then saves it through the platform's dialog. Open it on the web at https://supernsh.github.io/pdf-export/ (creation and saving report `ERR_PDF_EXPORT_NOT_AVAILABLE` there), or download a build of the latest `master`:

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

## Install and use it in Rust

Add the crate to `Cargo.toml`:

```toml
[dependencies]
nsh-pdf-export = "0.4"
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
      (path) => console.log(path),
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

Every rejection settles as a `PdfExportError` with a `code` such as `ERR_PDF_EXPORT_CANCELLED` and the same message the Rust side prints; `asPdfExportError(error)` maps anything a host throws onto the same twelve codes. `memoryBackend()` from `nsh-pdf-export/memory` scripts results for tests, and `rustBackend()` from `nsh-pdf-export/rust` is the native backend `new PdfExport()` uses.

`examples/demo` is a complete app: it creates a PDF and saves it. `examples/tsx-app` holds the TSX example and the `nsh test` suite, and `examples/rust-app` holds the Rust example and its headless test.

## Layout

- `src/`: the Rust crate and native module — the error kinds, options, the printpdf engine, the `Backend` trait with one bridge per platform and `FakeBackend`, and the `nsh-pdf-export/native` module.
- `tsx/`: the TypeScript module — the same API over the native module, with `memoryBackend` and `rustBackend`.
- `tests/`: Rust integration tests.
- `examples/demo/`: the NSH demo app packaged for all nine targets.
- `examples/tsx-app/`: the TSX example and test suite.
- `examples/rust-app/`: the Rust example and headless test.
- `assets/`: the vendored font the engine embeds when the app supplies none; the tests render with it too.
- `docs/`: `brief.md`, `goals.md`, `decisions.md`, `parity.md`.

## Platforms

What each capability does on each platform in v1:

| Platform | createPdf, saveToPath | saveDialog | print | listPrinters | convertHtml |
|---|---|---|---|---|---|
| iOS | yes | `ERR_PDF_EXPORT_NOT_SUPPORTED` | yes (`UIPrintInteractionController`) | `ERR_PDF_EXPORT_NOT_SUPPORTED` in v1 — no printer query without presenting the picker | `ERR_PDF_EXPORT_NOT_SUPPORTED` |
| macOS | yes | yes | `ERR_PDF_EXPORT_NOT_SUPPORTED` in v1 | `ERR_PDF_EXPORT_NOT_SUPPORTED` | `ERR_PDF_EXPORT_NOT_SUPPORTED` |
| Windows | yes | yes | yes (winspool RAW passthrough) | yes | `ERR_PDF_EXPORT_NOT_SUPPORTED` |
| Linux | yes | yes | yes (CUPS) | yes | `ERR_PDF_EXPORT_NOT_SUPPORTED` |
| Android | yes | `ERR_PDF_EXPORT_NOT_SUPPORTED` | `ERR_PDF_EXPORT_NOT_SUPPORTED` in v1 | `ERR_PDF_EXPORT_NOT_SUPPORTED` | `ERR_PDF_EXPORT_NOT_SUPPORTED` |
| Web | `ERR_PDF_EXPORT_NOT_AVAILABLE`; printpdf does not support NSH's wasm getrandom ABI yet | `ERR_PDF_EXPORT_NOT_AVAILABLE` | `ERR_PDF_EXPORT_NOT_AVAILABLE` | `ERR_PDF_EXPORT_NOT_AVAILABLE` | `ERR_PDF_EXPORT_NOT_AVAILABLE` |

Printing takes PDF bytes and a `PrintOptions` (`printerName`, `jobName`, `copies` 1..=999); `listPrinters()` works on Windows and Linux only. On a target no bridge knows, creation still works and platform-only capabilities resolve `ERR_PDF_EXPORT_NOT_AVAILABLE`.

Limits:

- **v1 is text-only.** `PdfSource` carries `kind: "text"`. `convertHtml` resolves `ERR_PDF_EXPORT_NOT_SUPPORTED` on every native platform — no engine is wired in v1; `docs/parity.md` records it — and `ERR_PDF_EXPORT_NOT_AVAILABLE` on the web.
- **Web creation and saving are unavailable in v1.** `createPdf` and `savePdf` resolve `ERR_PDF_EXPORT_NOT_AVAILABLE` on wasm: printpdf 0.12.9 pulls rand/getrandom, and NSH 0.8.1's web build selects getrandom's `custom` backend inside printpdf's own wasm module where the symbol is not defined. The web demo still packages and shows the code. `docs/decisions.md` records the boundary.
- **macOS and Android do not print in v1.** Android's `PrintManager` needs a Java `PrintDocumentAdapter` an NSH app cannot ship; macOS printing waits for a reason to wire it.
- **Fonts.** The app's own TTF/OTF bytes ride in `ExportOptions.font` (`Uint8Array`, base64 at the native boundary); unset uses the crate's vendored font, and bytes that will not parse resolve `ERR_PDF_EXPORT_FONT_INVALID`. A backend with no font at all resolves `ERR_PDF_EXPORT_FONT_NOT_FOUND`.
- **Saves stream.** On native targets, `savePdf` runs the serializer straight into the file, so the serialized PDF is never held whole on top of the document model; a stream that fails mid-write resolves `ERR_PDF_EXPORT_WRITE_FAILED`. The document model itself is still laid out in memory — the engine's boundary, recorded in `docs/decisions.md`.
- **One operation at a time per instance.** A second concurrent call resolves `ERR_PDF_EXPORT_IN_PROGRESS` and the first is unaffected. A second instance runs a second export concurrently.
- **Every operation is bounded.** 30 seconds by default; `withTimeoutMs` (Rust: `with_timeout`) replaces it. Expiry resolves `ERR_PDF_EXPORT_TIMEOUT`, and `cancel()` is attempted on the backend.
- **No error message holds user data.** Not the html, not the path, not the printer name.

## What CI does, and what it does not

CI runs on every push to `master` and on pull requests, on GitHub's runners:

- **Format**: `cargo fmt --all -- --check` for the root crate and `examples/rust-app`.
- **Rust** on Linux, macOS and Windows: Clippy with `-D warnings` over all targets and the test suite for `nsh-pdf-export` and `examples/rust-app`. Through `FakeBackend` the suite covers the front API's rules — one operation at a time, resolve-once, cancel, the bound — and the engine renders real output asserted to start `%PDF-`, including a 500-page document.
- **Package**: `scripts/publish-crates.sh verify` and `scripts/check-nsh-add.sh`, which installs the packaged `.crate` into a fresh TSX app with `nsh add --path` and checks all three exports.
- **Cross-check** for Android and wasm: Clippy for each target, which compiles each platform's bridge. Clippy for iOS and the iOS simulator runs in the macOS Rust job.
- **TypeScript**: `nsh check`, `nsh build` with no warnings, and `nsh test` in `examples/tsx-app`, plus `nsh check` in `examples/demo`.
- **Demo**, on `master` only (or manual dispatch with `demo: true`): NSH 0.11.0 is installed with its official installer, `examples/demo` is packaged for macOS, Linux and Windows (x86_64 and arm64), the iOS simulator, Android and the web, and the `latest` release is replaced with those nine builds.
- **Pages**, on `master` only: the demo's web build is deployed to GitHub Pages at https://supernsh.github.io/pdf-export/.

No runner has a printer, an iOS device or an Android device attached: **native printing is compile-checked only**, no print job has been sent from this code, and no save or print dialog has been shown on a runner. `docs/parity.md` names, per capability, the test that covers it; a row there with no passing run is unverified.

## Development

Nothing builds on a developer's machine. GitHub Actions compiles and tests everything; commit, push to `master`, and read the results with `gh run`. `cargo fmt` is the only local command the repo expects.

## License

MIT, as in [LICENSE](LICENSE).
