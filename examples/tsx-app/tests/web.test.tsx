import { expect, open, test } from "nsh/test";

async function openWebCheck() {
  const app = await open("../WebCheck.tsx");
  await app.waitUntil(() => app.texts().some((text) => text.startsWith("platform: ")));
  const platform = app.texts().find((text) => text.startsWith("platform: "));
  return platform === "platform: web" ? app : null;
}

test("the_web_backend_advertises_its_capabilities", async () => {
  const app = await openWebCheck();
  if (app === null) return;
  await app.press("id:capabilities");
  await app.waitUntil(() =>
    app.texts().includes(
      "supports: createPdf=true,saveToPath=true,saveDialog=true,convertHtml=false,print=true,listPrinters=false",
    ),
  );
  await app.waitUntil(() => app.texts().includes("waits: print=true,saveDialog=true"));
});

test("the_web_backend_creates_a_real_pdf", async () => {
  const app = await openWebCheck();
  if (app === null) return;
  await app.press("id:create");
  await app.waitFor("text:created: ok", { timeout: 60_000 });
});

test("save_pdf_downloads_the_named_file", async () => {
  const app = await openWebCheck();
  if (app === null) return;
  await app.press("id:save");
  await app.waitFor("text:saved: web-report.pdf", { timeout: 60_000 });
});

test("the_web_backend_refuses_html_printer_listing_and_invalid_print", async () => {
  const app = await openWebCheck();
  if (app === null) return;
  await app.press("id:refuse");
  await app.waitUntil(() =>
    app
      .texts()
      .includes(
        "refused: convertHtml=ERR_PDF_EXPORT_NOT_AVAILABLE,listPrinters=ERR_PDF_EXPORT_NOT_AVAILABLE,emptyPrint=ERR_PDF_EXPORT_INVALID_ARGUMENT,copiesPrint=ERR_PDF_EXPORT_INVALID_ARGUMENT,namedPrint=ERR_PDF_EXPORT_INVALID_ARGUMENT",
      ),
  );
});
