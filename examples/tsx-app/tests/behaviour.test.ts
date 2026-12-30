import { expect, test } from "nsh/test";
import {
  asPdfExportError,
  memoryBackend,
  PdfExport,
  type Backend,
  type PdfExportError,
  type PdfSource,
} from "nsh-pdf-export";

const source: PdfSource = { kind: "text", title: "Report", pages: [{ lines: ["a line of text"] }] };

function wait(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

test("the_time_in_the_save_dialog_is_not_bounded", async () => {
  const memory = memoryBackend();
  const backend: Backend = {
    ...memory,
    pickSavePath: async (name) => {
      await wait(300);
      return name;
    },
  };
  const pdf = new PdfExport(backend).withTimeoutMs(60);
  expect(await pdf.savePdfWithDialog(source, {}, "a.pdf")).toBe("a.pdf");
});

test("a_dialog_that_answers_after_a_cancel_writes_nothing", async () => {
  const memory = memoryBackend();
  const backend: Backend = {
    ...memory,
    pickSavePath: async (name) => {
      await wait(150);
      return name;
    },
  };
  const pdf = new PdfExport(backend);
  const saving = pdf.savePdfWithDialog(source, {}, "a.pdf");
  await pdf.cancel();
  await expect(saving).rejects.toMatchObject({ code: "ERR_PDF_EXPORT_CANCELLED" });
  await wait(300);
  expect(memory.calls().map((call) => call.method)).not.toContain("savePdf");
});

test("a_host_rejection_keeps_the_platform_status", () => {
  const error: PdfExportError = asPdfExportError({
    code: "ERR_NSH_HOST_ERROR",
    message: "ERR_PDF_EXPORT_PRINT_FAILED: The print job failed.",
    status: 1801,
  });
  expect(error.code).toBe("ERR_PDF_EXPORT_PRINT_FAILED");
  expect((error as { status?: number }).status).toBe(1801);
});

test("save_pdf_with_dialog_uses_the_backend_dialog_export", async () => {
  let used = 0;
  const backend: Backend = {
    ...memoryBackend(),
    exportWithDialog: async (_source, _options, suggestedName) => {
      used += 1;
      return `picked/${suggestedName}`;
    },
  };
  const pdf = new PdfExport(backend);
  expect(await pdf.savePdfWithDialog(source, {}, "a.pdf")).toBe("picked/a.pdf");
  expect(used).toBe(1);
});

test("print_waits_for_the_user_when_the_backend_says_so", async () => {
  const backend: Backend = {
    ...memoryBackend({ delayMs: 120 }),
    waitsForUser: (capability) => capability === "print",
  };
  const pdf = new PdfExport(backend).withTimeoutMs(50);
  const job = await pdf.printPdf(new Uint8Array([0x25, 0x50]), {});
  expect(job.id).toBe("memory-1");
});
