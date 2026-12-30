---
title: Basic Export Screen
summary: Create a PDF and save it through the dialog.
---

## A small screen

```tsx
import { mount, signal, Text, View } from "nsh";
import { PdfExport, PdfExportError, type PdfSource } from "nsh-pdf-export";

const pdf = new PdfExport();
const source: PdfSource = { kind: "text", title: "Notes", pages: [{ lines: ["Hello PDF"] }] };
const status = signal("Nothing saved yet");

function App() {
  const save = () => {
    pdf.savePdfWithDialog(source, {}, "notes.pdf").then(
      (path) => status.set(`Saved to ${path}`),
      (error: unknown) => status.set(error instanceof PdfExportError ? error.code : "unknown error"),
    );
  };
  return (
    <View class="flex-1 gap-3 p-4">
      <Text role="button" onPress={save} class="rounded-(--radius) bg-muted px-3 py-2">
        Save PDF
      </Text>
      <Text class="text-foreground">{status()}</Text>
    </View>
  );
}

mount(App);
```

The save dialog opens on macOS, Windows, Linux, iOS and Android. On the web it opens Chromium's save picker when available and otherwise downloads `notes.pdf`.

The full demo is in [examples/demo](https://github.com/SuperNSH/pdf-export/blob/master/examples/demo/App.tsx), and a Rust app is in [examples/rust-app](https://github.com/SuperNSH/pdf-export/blob/master/examples/rust-app/src/lib.rs).
