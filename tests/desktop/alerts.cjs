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
  const settings = page.getByRole("button", { name: "Settings", exact: true });
  await settings.click();
  const preset = page.getByLabel("Activity preset");
  await preset.selectOption("Conversations");
  const mode = (group, label) =>
    page
      .getByRole("group", { name: group, exact: true })
      .getByRole("button", { name: label, exact: true });
  assert.equal(
    await mode("Likes", "Bell only").getAttribute("aria-pressed"),
    "true",
  );
  await mode("Likes", "Off").click();
  assert.equal(await preset.inputValue(), "");
  await page.getByLabel("Notify me about").selectOption("following");
  await page.getByRole("switch", { name: "Daily quiet hours" }).click();
  await page.getByLabel("From", { exact: true }).fill("21:30");
  await page
    .getByRole("switch", { name: "Hide activity types and counts" })
    .click();
  await page.getByLabel("Pause banners").selectOption("30");
  await page.getByText("Resume now").waitFor();
  const prefs = await page.evaluate(() => window.alertPreferences);
  assert.ok(prefs.private_banners && prefs.following_only && prefs.quiet);
  assert.equal(prefs.start, 1290);
  await page.keyboard.press("Escape");
  await settings.click();
  await page.getByText("Resume now").click();
  await page.getByLabel("Pause banners").waitFor();
  assert.equal(
    await page.getByLabel("From", { exact: true }).inputValue(),
    "21:30",
  );
  assert.equal(await mode("Likes", "Off").getAttribute("aria-pressed"), "true");
  await page.setViewportSize({ width: 360, height: 740 });
  assert.ok(
    await page
      .locator("dialog.sheet")
      .evaluate((el) => el.scrollWidth <= el.clientWidth),
  );
  await page.setViewportSize({ width: 1240, height: 800 });
  await page.keyboard.press("Escape");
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
    "Notification preferences, snooze, narrow layout, test banner, bell and opt-out passed",
  );
}).catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
