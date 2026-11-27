import { expect, open, test } from "nsh/test";
test("the same paged MDT fixture loads", async () => {
  const app = await open(".");
  expect(app.texts()).toContain("MDT · Native Shell");
  await app.press("Next");
  expect(app.texts()).toContain("Field note 51");
});
