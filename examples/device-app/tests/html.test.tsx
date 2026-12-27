import { open, test } from "nsh/test";

test("the platform turns HTML into a PDF", async () => {
  const app = await open("../App.tsx");
  await app.press("id:convert");
  await app.waitFor("text:convert: done", { timeout: 120_000 });
});
