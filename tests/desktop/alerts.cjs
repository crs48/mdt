const workspace = require("./workspace.cjs");
const assert = require("node:assert/strict");

workspace(async (_, page) => {
  page.setDefaultTimeout(30000);
  await page.goto("https://mdt.test/");
  await page.locator(".feed>.post").first().waitFor();
  await page.getByRole("button", { name: "Activity", exact: true }).click();
  const toggle = page.getByRole("switch", { name: "Desktop notifications" });
  await toggle.waitFor();
  assert.equal(await toggle.getAttribute("aria-checked"), "false");
  await toggle.click();
  await page.getByRole("button", { name: "Send test" }).click();
  await page.waitForFunction(() => window.testRequested);
  await page.keyboard.press("Escape");
  await toggle.waitFor({ state: "detached" });
  await page.evaluate(() => window.alertHandlers["new-activity"]({}));
  await page.getByLabel("Activity, new updates").waitFor();
  await page.evaluate(() => window.alertHandlers["open-activity"]({}));
  await page.getByRole("button", { name: "Send test" }).waitFor();
  assert.equal(await toggle.getAttribute("aria-checked"), "true");
  await toggle.click();
  await page.waitForFunction(() => !window.alertsEnabled);
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: "Activity", exact: true }).waitFor();
  console.log(
    "Opt-in, test notification, unread indicator, notification click and opt-out passed",
  );
}).catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
