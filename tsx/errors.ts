export type PdfExportErrorCode =
  | "ERR_PDF_EXPORT_NOT_AVAILABLE"
  | "ERR_PDF_EXPORT_NOT_SUPPORTED"
  | "ERR_PDF_EXPORT_INVALID_ARGUMENT"
  | "ERR_PDF_EXPORT_CANCELLED"
  | "ERR_PDF_EXPORT_TIMEOUT"
  | "ERR_PDF_EXPORT_IN_PROGRESS"
  | "ERR_PDF_EXPORT_FONT_NOT_FOUND"
  | "ERR_PDF_EXPORT_FONT_INVALID"
  | "ERR_PDF_EXPORT_GLYPH_MISSING"
  | "ERR_PDF_EXPORT_WRITE_FAILED"
  | "ERR_PDF_EXPORT_NO_PRINTER"
  | "ERR_PDF_EXPORT_PRINT_FAILED"
  | "ERR_PDF_EXPORT_BACKEND";

const MESSAGES: Record<PdfExportErrorCode, string> = {
  ERR_PDF_EXPORT_NOT_AVAILABLE: "PDF export is not available on this platform.",
  ERR_PDF_EXPORT_NOT_SUPPORTED: "This capability is not supported here yet.",
  ERR_PDF_EXPORT_INVALID_ARGUMENT: "An argument is empty or not allowed on this platform.",
  ERR_PDF_EXPORT_CANCELLED: "The operation was cancelled.",
  ERR_PDF_EXPORT_TIMEOUT: "The operation timed out. Try again.",
  ERR_PDF_EXPORT_IN_PROGRESS: "Another export or print is already running. Wait for it to finish.",
  ERR_PDF_EXPORT_FONT_NOT_FOUND: "The requested font is not available.",
  ERR_PDF_EXPORT_FONT_INVALID: "The font bytes could not be read.",
  ERR_PDF_EXPORT_GLYPH_MISSING: "No available font can draw some of the text.",
  ERR_PDF_EXPORT_WRITE_FAILED: "The file could not be written.",
  ERR_PDF_EXPORT_NO_PRINTER: "No printer is available.",
  ERR_PDF_EXPORT_PRINT_FAILED: "The print job failed.",
  ERR_PDF_EXPORT_BACKEND: "The platform's PDF export service failed.",
};

const KNOWN = new Set<string>(Object.keys(MESSAGES));

export class PdfExportError extends Error {
  readonly code: PdfExportErrorCode;
  readonly status?: number;

  constructor(code: PdfExportErrorCode, status?: number) {
    super(MESSAGES[code]);
    this.name = "PdfExportError";
    this.code = code;
    this.status = status;
  }
}

export function pdfExportError(code: PdfExportErrorCode, status?: number): PdfExportError {
  return new PdfExportError(code, status);
}

export function asPdfExportError(error: unknown): PdfExportError {
  if (error instanceof PdfExportError) return error;
  const raw = (error ?? {}) as { code?: unknown; message?: unknown; status?: unknown };
  const code = typeof raw.code === "string" ? raw.code : "";
  const message = typeof raw.message === "string" ? raw.message : "";
  const status = typeof raw.status === "number" ? raw.status : undefined;
  if (code === "ERR_NSH_HOST_ERROR") {
    const named = /^(ERR_PDF_EXPORT_[A-Z_]+): /.exec(message)?.[1];
    return named !== undefined && KNOWN.has(named)
      ? pdfExportError(named as PdfExportErrorCode, status)
      : pdfExportError("ERR_PDF_EXPORT_BACKEND", status);
  }
  return pdfExportError(
    KNOWN.has(code) ? (code as PdfExportErrorCode) : "ERR_PDF_EXPORT_BACKEND",
    status,
  );
}
