// Run against the built client with the same dependencies as workspace.cjs.
const assert = require("node:assert/strict");
const workspace = require("./workspace.cjs");

workspace(async (_, page) => {
  await page.goto("https://mdt.test/");
  const home = page.locator(".section-feed");
  await home.waitFor();
  await page.evaluate(() => {
    const base = window.__TAURI_INTERNALS__.invoke;
    window.__TAURI_INTERNALS__.invoke = async (cmd, args) => {
      if (cmd === "transfer_snapshot")
        return args.includeSaved
          ? {
              activity: null,
              seeding: null,
              traffic: {
                uploaded_bytes: 0,
                downloaded_bytes: 0,
                ratio: null,
                selection_ratio_milli: 1000,
                checkpoint_error: null,
              },
            }
          : null;
      if (cmd === "save_background_config" && window.failSave)
        throw Error("test");
      return base(cmd, args);
    };
  });
  const click = (name) =>
    page.getByRole("button", { name, exact: true }).click();
  const prefs = () => page.evaluate(() => window.backgroundConfig);
  const hide = (hidden) =>
    page.evaluate((hidden) => {
      Object.defineProperty(document, "hidden", {
        configurable: true,
        value: hidden,
      });
      document.dispatchEvent(new Event("visibilitychange"));
    }, hidden);
  const feed = page.locator(".feed > .post");
  const last = feed.last().locator(".markdown");
  await last.waitFor();
  await hide(true);
  await page.waitForTimeout(150);
  assert.equal(await last.count(), 1);
  await hide(false);
  await click("Transfers");
  await click("Background resources");
  await click("Data saver");
  const settings = page.locator(".resource-panel");
  const fields = settings.getByRole("combobox");
  assert.deepEqual(
    await fields.evaluateAll((els) => els.map((el) => el.value)),
    ["five_minutes", "minimal", "one"],
  );
  assert.ok(await settings.getByRole("checkbox").isChecked());
  await fields.nth(1).selectOption("paused");
  assert.ok(await fields.nth(2).isDisabled());
  await click("Cancel");
  assert.equal(await prefs(), undefined);
  await click("Background resources");
  await click("Data saver");
  await fields.first().selectOption("fifteen_minutes");
  await page.evaluate(() => (window.failSave = true));
  await click("Save settings");
  await settings.getByRole("alert").waitFor();
  assert.equal(await prefs(), undefined);
  await page.evaluate(() => (window.failSave = false));
  await click("Save settings");
  await settings.waitFor({ state: "detached" });
  assert.deepEqual(await prefs(), {
    upload: "minimal",
    connections: "one",
    sync: "fifteen_minutes",
    release_previews: true,
  });
  await home.click();
  await last.waitFor();
  const before = (await feed.last().boundingBox()).height;
  await hide(true);
  await last.waitFor({ state: "detached" });
  assert.ok(await feed.first().locator(".markdown").count());
  assert.equal((await feed.last().boundingBox()).height, before);
  await hide(false);
  await last.waitFor();
  await click("Transfers");
  await click("Background resources");
  assert.equal(await fields.first().inputValue(), "fifteen_minutes");
  await click("Restore defaults");
  await click("Save settings");
  assert.deepEqual(await prefs(), {
    upload: "default",
    connections: "default",
    sync: "default",
    release_previews: false,
  });
  console.log(
    "Background settings, error recovery and hidden feed release passed.",
  );
});
