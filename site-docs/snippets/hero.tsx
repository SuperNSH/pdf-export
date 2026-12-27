import { PdfExport, PdfExportError, type PdfSource } from "nsh-pdf-export";

const pdf = new PdfExport();

const source: PdfSource = {
  kind: "text",
  title: "Receipt",
  pages: [{ lines: ["Receipt", "Total: 12.00 EUR"] }],
};

export async function saveReceipt(): Promise<string | null> {
  try {
    return await pdf.savePdfWithDialog(source, { pageSize: "a5" }, "receipt.pdf");
  } catch (error) {
    if (error instanceof PdfExportError && error.code === "ERR_PDF_EXPORT_CANCELLED") return null;
    throw error;
  }
}
