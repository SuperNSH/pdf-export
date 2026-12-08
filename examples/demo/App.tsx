import { mount, platform, signal, Text, View } from "nsh";
import { PdfExport, PdfExportError, type PdfSource } from "nsh-pdf-export";

const pdf = new PdfExport();
const source: PdfSource = {
  kind: "text",
  title: "PDF export demo",
  pages: [
    { lines: ["nsh-pdf-export", "A PDF made by the demo app."] },
    { lines: ["Page two."] },
  ],
};

const status = signal(
  platform.os === "web" ? "PDF creation is unavailable on web" : "Nothing exported yet",
);

function codeOf(error: unknown): string {
  return error instanceof PdfExportError ? error.code : "unknown error";
}

function App() {
  const create = () => {
    pdf.createPdf(source).then(
      (bytes) => status.set(`Created ${bytes.byteLength} bytes in memory`),
      (error: unknown) => status.set(codeOf(error)),
    );
  };
  const save = () => {
    pdf.savePdfWithDialog(source, {}, "pdf-export-demo.pdf").then(
      (path) => status.set(`Saved to ${path}`),
      (error: unknown) => status.set(codeOf(error)),
    );
  };
  return (
    <View class="flex-1 gap-3 p-4">
      <Text testID="title" class="text-foreground">nsh-pdf-export demo</Text>
      <Text testID="status" class="text-foreground">{status()}</Text>
      <Text testID="create" role="button" onPress={create} class="rounded-(--radius) bg-muted px-3 py-2">
        Create a PDF
      </Text>
      <Text testID="save" role="button" onPress={save} class="rounded-(--radius) bg-muted px-3 py-2">
        Save it
      </Text>
    </View>
  );
}

mount(App);
