// The onboarding state is the cross-view notification for background checks.
const workspace = require("./workspace.cjs");
const assert = require("node:assert/strict");

workspace(async (_, page) => {
  await page.addInitScript(() => {
    const api = window.__TAURI_INTERNALS__;
    const invoke = api.invoke;
    const progress = { status: "connected", checked_at: 1, received: 0 };
    const config = { enabled: true, sync_connections: true };
    window.previewPosts = ({ posts, make }) => {
      window.deliver = (text) => {
        posts.unshift(make(0, text, 1));
        progress.checked_at++;
        progress.received = 1;
        window.dispatchEvent(new Event("mdt-community"));
      };
    };
    window.checks = 0;
    api.invoke = async (cmd, args) => {
      if (cmd === "snapshot") window.filter = args;
      const result = await invoke(cmd, args);
      if (cmd === "network_request") {
        const { method } = args.request;
        const network = {
          config: { ...config },
          progress: { ...progress },
          busy: false,
        };
        if (method === "onboarding_status") return { ...result, network };
        if (method === "network_status") return network;
        if (method === "discover") {
          window.checks++;
          return network.progress;
        }
      }
      return result;
    };
    window.pause = () => {
      config.sync_connections = false;
    };
  });
  await page.goto("https://mdt.test/");
  await page.getByText("Following", { exact: true }).first().click();
  await page.waitForFunction(() => window.filter?.following);
  const feed = page.locator(".feed");
  await page.evaluate(() => window.deliver("Arrived in the background"));
  await feed.getByText("Arrived in the background").first().waitFor();
  const refresh = page.getByRole("button", { name: "Refresh", exact: true });
  await refresh.click();
  await page.waitForFunction(() => window.checks === 1);
  await page.evaluate(() => window.pause());
  await refresh.click();
  await page.waitForFunction(
    () => !document.querySelector('[aria-label="Refresh"]').disabled,
  );
  assert.equal(await page.evaluate(() => window.checks), 1);
  await page.evaluate(() => {
    window.scrollTo(0, 500);
    window.deliver("Keep reading");
  });
  const update = page.getByRole("button", { name: /Feed updated/ });
  await update.waitFor();
  assert.equal(await feed.getByText("Keep reading").count(), 0);
  await update.click();
  await feed.getByText("Keep reading").first().waitFor();
  console.log(
    "Automatic delivery, manual refresh, paused sync and reading position passed.",
  );
});
