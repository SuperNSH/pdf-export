import { open, test } from "nsh/test";

test("the print screen opens and a cancel ends the call", async () => {
  const app = await open("../App.tsx");
  await app.press("id:print");
  await app.waitFor("text:print: ERR_PDF_EXPORT_CANCELLED", { timeout: 60_000 });
});
