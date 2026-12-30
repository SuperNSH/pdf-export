import { mount, platform, signal, Text, View } from "nsh";
import { PdfExport, PdfExportError, rustBackend, type PdfSource } from "nsh-pdf-export";

const source: PdfSource = {
  kind: "text",
  title: "Web check",
  pages: [{ lines: ["Hello PDF"] }],
};
const supports = signal("supports: not run");
const waits = signal("waits: not run");
const created = signal("created: not run");
const saved = signal("saved: not run");
const refused = signal("refused: not run");

function codeOf(error: unknown): string {
  return error instanceof PdfExportError ? error.code : "unknown error";
}

function isPdf(bytes: Uint8Array): boolean {
  return bytes.byteLength > 1000 && String.fromCharCode(...bytes.subarray(0, 5)) === "%PDF-";
}

function App() {
  const capabilities = () => {
    const pdf = new PdfExport();
    const names = [
      "createPdf",
      "saveToPath",
      "saveDialog",
      "convertHtml",
      "print",
      "listPrinters",
    ] as const;
    supports.set(`supports: ${names.map((name) => `${name}=${pdf.supports(name)}`).join(",")}`);
    const backend = rustBackend();
    waits.set(
      `waits: print=${backend.waitsForUser?.("print") === true},saveDialog=${backend.waitsForUser?.("saveDialog") === true}`,
    );
  };
  const create = () => {
    new PdfExport().createPdf(source).then(
      (bytes) => created.set(isPdf(bytes) ? "created: ok" : "created: not a PDF"),
      (error: unknown) => created.set(`created: ${codeOf(error)}`),
    );
  };
  const save = () => {
    new PdfExport().savePdf(source, {}, "reports/web-report.pdf").then(
      (name) => saved.set(`saved: ${name}`),
      (error: unknown) => saved.set(`saved: ${codeOf(error)}`),
    );
  };
  const refuse = async () => {
    const pdf = new PdfExport();
    const results: string[] = [];
    try {
      await pdf.convertHtml("<p>Hello</p>", {});
      results.push("convertHtml=ok");
    } catch (error: unknown) {
      results.push(`convertHtml=${codeOf(error)}`);
    }
    try {
      await pdf.listPrinters();
      results.push("listPrinters=ok");
    } catch (error: unknown) {
      results.push(`listPrinters=${codeOf(error)}`);
    }
    const attempts: Array<[string, () => Promise<unknown>]> = [
      ["emptyPrint", () => pdf.printPdf(new Uint8Array())],
      ["copiesPrint", () => pdf.printPdf(new Uint8Array([0x25, 0x50]), { copies: 2 })],
      [
        "namedPrint",
        () => pdf.printPdf(new Uint8Array([0x25, 0x50]), { printerName: "Office" }),
      ],
    ];
    for (const [name, run] of attempts) {
      try {
        await run();
        results.push(`${name}=ok`);
      } catch (error: unknown) {
        results.push(`${name}=${codeOf(error)}`);
      }
    }
    refused.set(`refused: ${results.join(",")}`);
  };
  const button = "rounded-(--radius) bg-muted px-3 py-2";
  return (
    <View class="flex-1 gap-3 p-4">
      <Text testID="platform" class="text-foreground">{`platform: ${platform.os}`}</Text>
      <Text testID="supports" class="text-foreground">{supports()}</Text>
      <Text testID="waits" class="text-foreground">{waits()}</Text>
      <Text testID="created" class="text-foreground">{created()}</Text>
      <Text testID="saved" class="text-foreground">{saved()}</Text>
      <Text testID="refused" class="text-foreground">{refused()}</Text>
      <Text testID="capabilities" role="button" onPress={capabilities} class={button}>
        Capabilities
      </Text>
      <Text testID="create" role="button" onPress={create} class={button}>
        Create
      </Text>
      <Text testID="save" role="button" onPress={save} class={button}>
        Save
      </Text>
      <Text testID="refuse" role="button" onPress={refuse} class={button}>
        Refuse
      </Text>
    </View>
  );
}

mount(App);
