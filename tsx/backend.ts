import type { Capability, ExportOptions, HtmlOptions, PdfSource, PrintJob, PrintOptions, Printer } from "./options";

export interface Backend {
  supports(capability: Capability): boolean;
  createPdf(source: PdfSource, options: ExportOptions): Promise<Uint8Array>;
  savePdf(source: PdfSource, options: ExportOptions, path: string): Promise<string>;
  pickSavePath(suggestedName: string): Promise<string | null | undefined>;
  convertHtml(html: string, options: HtmlOptions): Promise<Uint8Array>;
  printPdf(pdf: Uint8Array, options: PrintOptions): Promise<PrintJob>;
  listPrinters(): Promise<Printer[]>;
  cancel(): Promise<void>;
  waitsForUser?(capability: Capability): boolean;
  exportWithDialog?(source: PdfSource, options: ExportOptions, suggestedName: string): Promise<string>;
}
