import { mount, platform, signal, Text, View } from "nsh";
import { PdfExport, PdfExportError, type PdfSource } from "nsh-pdf-export";

const pdf = new PdfExport();
const source: PdfSource = {
  kind: "text",
  title: "Device check",
  pages: [{ lines: ["Hello مرحبا שלום नमस्ते 你好", "a long line ".repeat(30)] }],
};

const created = signal("create: not run");
const converted = signal("convert: not run");
const printed = signal("print: not run");

function codeOf(error: unknown): string {
  return error instanceof PdfExportError ? error.code : String(error);
}

function isPdf(bytes: Uint8Array): boolean {
  return String.fromCharCode(...bytes.subarray(0, 5)) === "%PDF-" && bytes.byteLength > 1000;
}

function App() {
  const create = () => {
    created.set("create: waiting");
    pdf.createPdf(source).then(
      (bytes) => created.set(isPdf(bytes) ? "create: done" : "create: not a PDF"),
      (error: unknown) => created.set(`create: ${codeOf(error)}`),
    );
  };
  const convert = () => {
    converted.set("convert: waiting");
    pdf.withTimeoutMs(90_000);
    pdf.convertHtml("<h1>Hello</h1><p>From HTML.</p>", { paddingMm: 10 }).then(
      (bytes) => converted.set(isPdf(bytes) ? "convert: done" : "convert: not a PDF"),
      (error: unknown) => converted.set(`convert: ${codeOf(error)}`),
    );
  };
  const print = () => {
    if (platform.os !== "ios" && platform.os !== "android") {
      printed.set("print: only on a phone");
      return;
    }
    printed.set("print: waiting");
    pdf.createPdf(source).then(
      (bytes) => {
        pdf.printPdf(bytes).then(
          () => printed.set("print: done"),
          (error: unknown) => printed.set(`print: ${codeOf(error)}`),
        );
        setTimeout(() => {
          pdf.cancel().catch((error: unknown) => printed.set(`cancel: ${codeOf(error)}`));
        }, 5_000);
      },
      (error: unknown) => printed.set(`print: ${codeOf(error)}`),
    );
  };
  const button = "rounded-(--radius) bg-muted px-3 py-2";
  return (
    <View class="flex-1 gap-3 p-4">
      <Text testID="created" class="text-foreground">{created()}</Text>
      <Text testID="converted" class="text-foreground">{converted()}</Text>
      <Text testID="printed" class="text-foreground">{printed()}</Text>
      <Text testID="create" role="button" onPress={create} class={button}>Create</Text>
      <Text testID="convert" role="button" onPress={convert} class={button}>Convert</Text>
      <Text testID="print" role="button" onPress={print} class={button}>Print</Text>
    </View>
  );
}

mount(App);
