const assert = require("node:assert/strict");
const workspace = require("./workspace.cjs");

workspace(async (_, page) => {
  await page.addInitScript(() => {
    window.testCircles = [
      {
        id: "pendingpending01",
        label: "pending",
        owner: "other",
        pending: true,
        members: [],
      },
    ];
  });
  await page.goto("https://mdt.test/");
  await page.locator(".feed>.post").first().waitFor();
  await page.evaluate(async () => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    const { author } = await invoke("snapshot");
    const link = {
      account: author,
      device: "b".repeat(64),
      expires_at: Math.floor(Date.now() / 1000) + 3600,
      pending: null,
    };
    window.actions = [];
    window.__TAURI_INTERNALS__.invoke = async (command, args) => {
      if (command === "paired_devices") {
        if (args.sync)
          link.pending = {
            body: "Review <b>raw Markdown</b>",
            signature: "a".repeat(128),
          };
        return link.revoked ? [] : [{ ...link }];
      }
      if (command === "device_action") {
        window.actions.push(args.action);
        link.pending = null;
        if (args.action.action === "revoke") link.revoked = true;
        return;
      }
      return invoke(command, args);
    };
  });
  await page.getByRole("button", { name: /Review circle invitations/ }).click();
  await page.getByText("Pair my devices", { exact: true }).click();
  const button = (name) => page.getByRole("button", { name, exact: true });
  await button("Sync inbox once").click();
  await page.getByText("Review <b>raw Markdown</b>", { exact: true }).waitFor();
  assert.deepEqual(await page.evaluate(() => window.actions), []);
  await button("Approve and publish").click();
  await button("Approve and publish").waitFor({ state: "detached" });
  await button("Revoke device").click();
  await button("Revoke device").waitFor({ state: "detached" });
  assert.deepEqual(await page.evaluate(() => window.actions), [
    { action: "publish", device: "b".repeat(64), signature: "a".repeat(128) },
    { action: "revoke", device: "b".repeat(64) },
  ]);
  console.log(
    "Explicit device request review, signature selection and revocation passed",
  );
}).catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
