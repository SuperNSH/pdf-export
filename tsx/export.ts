import type { Backend } from "./backend";
import { asPdfExportError, pdfExportError, type PdfExportError } from "./errors";
import { rustBackend } from "./rust";
import type { Capability, ExportOptions, HtmlOptions, PageSize, PdfSource, PrintJob, PrintOptions, Printer } from "./options";

type Outcome<T> = { ok: true; value: T } | { ok: false; error: PdfExportError };

interface Running {
  cancel(error: PdfExportError): void;
}

interface Step {
  settled(): boolean;
  bound(timeoutMs: number): void;
}

const DEFAULT_TIMEOUT_MS = 30_000;

const DIALOG_TIMEOUT_MS = 60 * 60 * 1000;

const CANCEL_TIMEOUT_MS = 1_000;

export class PdfExport {
  private readonly backend: Backend;
  private timeoutMs = DEFAULT_TIMEOUT_MS;
  private running: Running | null = null;

  constructor(backend?: Backend) {
    this.backend = backend ?? rustBackend();
  }

  withTimeoutMs(timeoutMs: number): this {
    if (!(timeoutMs >= 0) || !Number.isFinite(timeoutMs)) {
      throw pdfExportError("ERR_PDF_EXPORT_INVALID_ARGUMENT");
    }
    this.timeoutMs = timeoutMs;
    return this;
  }

  supports(capability: Capability): boolean {
    return this.backend.supports(capability);
  }

  createPdf(source: PdfSource, options: ExportOptions = {}): Promise<Uint8Array> {
    return this.start(sourceError(source, options), () => this.backend.createPdf(source, options));
  }

  savePdf(source: PdfSource, options: ExportOptions = {}, path: string): Promise<string> {
    return this.start(sourceError(source, options), () => this.backend.savePdf(source, options, path));
  }

  savePdfWithDialog(source: PdfSource, options: ExportOptions = {}, suggestedName?: string): Promise<string> {
    const name = suggestedName ?? "document.pdf";
    return this.start(
      sourceError(source, options),
      async (backend, step) => {
        if (backend.exportWithDialog !== undefined) {
          return backend.exportWithDialog(source, options, name);
        }
        const picked = await backend.pickSavePath(name);
        if (step.settled() || picked === null || picked === undefined) {
          throw pdfExportError("ERR_PDF_EXPORT_CANCELLED");
        }
        step.bound(this.timeoutMs);
        return backend.savePdf(source, options, picked);
      },
      DIALOG_TIMEOUT_MS,
    );
  }

  convertHtml(html: string, options: HtmlOptions = {}): Promise<Uint8Array> {
    const error = html.trim() === "" ? pdfExportError("ERR_PDF_EXPORT_INVALID_ARGUMENT") : null;
    return this.start(error, () => this.backend.convertHtml(html, options));
  }

  printPdf(pdf: Uint8Array, options: PrintOptions = {}): Promise<PrintJob> {
    const copies = options.copies ?? 1;
    const error =
      Number.isInteger(copies) && copies >= 1 && copies <= 999
        ? null
        : pdfExportError("ERR_PDF_EXPORT_INVALID_ARGUMENT");
    const bound = this.backend.waitsForUser?.("print") === true ? DIALOG_TIMEOUT_MS : this.timeoutMs;
    return this.start(error, () => this.backend.printPdf(pdf, options), bound);
  }

  listPrinters(): Promise<Printer[]> {
    return this.operation((backend) => backend.listPrinters());
  }

  async cancel(): Promise<void> {
    const running = this.running;
    if (running === null) {
      throw pdfExportError("ERR_PDF_EXPORT_IN_PROGRESS");
    }
    running.cancel(pdfExportError("ERR_PDF_EXPORT_CANCELLED"));
    await attemptCancel(this.backend);
  }

  private operation<T>(
    invoke: (backend: Backend, step: Step) => Promise<T>,
    timeoutMs = this.timeoutMs,
  ): Promise<T> {
    if (this.running !== null) {
      return Promise.reject(pdfExportError("ERR_PDF_EXPORT_IN_PROGRESS"));
    }
    return new Promise<T>((resolve, reject) => {
      let settled = false;
      let timer: ReturnType<typeof setTimeout> | null = null;
      const running: Running = { cancel: (error) => finish({ ok: false, error }) };
      const finish = (outcome: Outcome<T>) => {
        if (settled) return;
        settled = true;
        if (timer !== null) clearTimeout(timer);
        if (this.running === running) this.running = null;
        if (outcome.ok) resolve(outcome.value);
        else reject(outcome.error);
      };
      this.running = running;
      const step: Step = {
        settled: () => settled,
        bound: (ms) => {
          if (settled) return;
          if (timer !== null) clearTimeout(timer);
          timer = setTimeout(() => {
            finish({ ok: false, error: pdfExportError("ERR_PDF_EXPORT_TIMEOUT") });
            void attemptCancel(this.backend);
          }, ms);
        },
      };
      step.bound(timeoutMs);
      let invoked: Promise<T>;
      try {
        invoked = invoke(this.backend, step);
      } catch (error: unknown) {
        invoked = Promise.reject(error);
      }
      invoked.then(
        (value) => finish({ ok: true, value }),
        (error: unknown) => finish({ ok: false, error: asPdfExportError(error) }),
      );
    });
  }

  private start<T>(
    error: PdfExportError | null,
    invoke: (backend: Backend, step: Step) => Promise<T>,
    timeoutMs = this.timeoutMs,
  ): Promise<T> {
    return error !== null ? Promise.reject(error) : this.operation(invoke, timeoutMs);
  }
}

function sourceError(source: PdfSource, options: ExportOptions): PdfExportError | null {
  if (source.kind !== "text" || source.pages.length === 0 || badSize(options.pageSize)) {
    return pdfExportError("ERR_PDF_EXPORT_INVALID_ARGUMENT");
  }
  return null;
}

async function attemptCancel(backend: Backend): Promise<void> {
  let attempt: Promise<void>;
  try {
    attempt = backend.cancel();
  } catch {
    attempt = Promise.resolve();
  }
  let timer: ReturnType<typeof setTimeout> | null = null;
  await Promise.race([
    attempt.catch(() => {}),
    new Promise<void>((resolve) => {
      timer = setTimeout(() => resolve(undefined), CANCEL_TIMEOUT_MS);
    }),
  ]);
  if (timer !== null) clearTimeout(timer);
}

function badSize(size: PageSize | undefined): boolean {
  if (size === undefined || typeof size === "string") return false;
  return !positive(size.widthMm) || !positive(size.heightMm);
}

function positive(value: number): boolean {
  return Number.isFinite(value) && value > 0;
}
