export interface PageText {
  lines: string[];
}

export interface PdfSource {
  kind: "text";
  title: string;
  pages: PageText[];
}

export type PageSize =
  | "a3"
  | "a4"
  | "a5"
  | "letter"
  | "legal"
  | "tabloid"
  | { widthMm: number; heightMm: number };

export function systemDefault(locale: string): PageSize {
  return locale === "en-US" ? "letter" : "a4";
}

export function sizeMm(size: PageSize): { widthMm: number; heightMm: number } {
  if (typeof size !== "string") return { widthMm: size.widthMm, heightMm: size.heightMm };
  const named: Record<Exclude<PageSize, object>, { widthMm: number; heightMm: number }> = {
    a3: { widthMm: 297, heightMm: 420 },
    a4: { widthMm: 210, heightMm: 297 },
    a5: { widthMm: 148, heightMm: 210 },
    letter: { widthMm: 215.9, heightMm: 279.4 },
    legal: { widthMm: 215.9, heightMm: 355.6 },
    tabloid: { widthMm: 279.4, heightMm: 431.8 },
  };
  return named[size];
}

export interface ExportOptions {
  pageSize?: PageSize;
  title?: string;
  font?: Uint8Array;
}

export interface HtmlOptions {
  paddingMm?: number;
  backgroundColor?: string;
  baseUrl?: string;
}

export interface PrintOptions {
  printerName?: string;
  jobName?: string;
  copies?: number;
}

export interface Printer {
  name: string;
  isDefault: boolean;
}

export interface PrintJob {
  id: string;
}

export type Capability = "createPdf" | "saveToPath" | "saveDialog" | "convertHtml" | "print" | "listPrinters";
