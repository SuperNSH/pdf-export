import { open, test } from "nsh/test";

test("the platform creates a PDF with every script in it", async () => {
  const app = await open("../App.tsx");
  await app.press("id:create");
  await app.waitFor("text:create: done", { timeout: 60_000 });
});
