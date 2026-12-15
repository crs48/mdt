const assert = require("node:assert/strict");
const workspace = require("./workspace.cjs");

workspace(async (_browser, page) => {
  await page.addInitScript(() => {
    const api = window.__TAURI_INTERNALS__;
    const invoke = api.invoke;
    const settings = {
      bio: "",
      avatar: "",
      about: "",
      theme: "mdt",
      url: "",
      hosting: "pages",
      pin: "",
      links: [],
      recommendations: [],
    };
    api.invoke = async (cmd, args) => {
      if (cmd === "social_snapshot")
        return { ...(await invoke(cmd, args)), connections: [] };
      if (cmd === "site_settings")
        return { settings, posts: [{ id: "b".repeat(64), title: "An idea" }] };
      if (cmd === "save_site") {
        window.savedSite = args;
        return 1;
      }
      if (cmd === "plugin:dialog|open" && args.options.directory)
        return "/example";
      if (cmd === "follow") window.didFollow = args;
      return invoke(cmd, args);
    };
    window.testLinks = [
      "mdt://follow/" + "a".repeat(64) + "?name=New%20Friend",
    ];
  });
  await page.goto("https://mdt.test/");
  const confirm = page.getByRole("button", { name: "Follow New Friend" });
  await confirm.waitFor();
  assert.equal(await page.evaluate(() => window.didFollow), undefined);
  await confirm.click();
  assert.equal(
    await page.evaluate(() => window.didFollow.author),
    "a".repeat(64),
  );
  await page.locator(".profile-button").click();
  await page.getByRole("button", { name: "Personal website" }).click();
  const editor = page.locator(".site-editor");
  await editor
    .getByLabel("Bio", { exact: true })
    .fill("Experiments in social software");
  assert.equal(
    await editor.locator("button.mdt").getAttribute("aria-pressed"),
    "true",
  );
  await editor.locator("button.night").click();
  await editor.getByLabel("Pinned post").selectOption({ label: "An idea" });
  await editor.getByRole("button", { name: "People", exact: true }).click();
  await editor.getByText("Recommend someone").click();
  await editor.locator("select").selectOption({ index: 1 });
  await editor
    .getByLabel("Why I recommend them")
    .fill("Their community field notes.");
  await editor.getByText("Publishing options", { exact: false }).click();
  assert.equal(
    await editor.locator("input[type=radio]").first().isChecked(),
    true,
  );
  await editor.getByText("Export website").click();
  await editor.getByText(/Exported 1 post/).waitFor();
  const { settings, directory } = await page.evaluate(() => window.savedSite);
  assert.equal(directory, "/example");
  assert.equal(settings.theme, "night");
  assert.equal(settings.pin, "b".repeat(64));
  assert.equal(settings.recommendations.length, 1);
  assert.equal(settings.recommendations[0].name, "Mira Chen");
  await editor.getByText("Live server", { exact: true }).click();
  await editor.getByText("Save settings").click();
  await editor.getByText("Website settings saved on this device.").waitFor();
  assert.equal(
    await page.evaluate(() => window.savedSite.settings.hosting),
    "live",
  );
  console.log(
    "Follow confirmation, profile editing, recommendations, pinning and hosting passed.",
  );
});
