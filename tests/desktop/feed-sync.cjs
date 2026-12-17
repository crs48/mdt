// The onboarding state is the cross-view notification for background checks.
const workspace = require("./workspace.cjs");
const assert = require("node:assert/strict");

workspace(async (_, page) => {
  await page.addInitScript(() => {
    const api = window.__TAURI_INTERNALS__;
    const invoke = api.invoke;
    const progress = { status: "connected", checked_at: 1, received: 0 };
    const config = {
      enabled: true,
      sync_connections: true,
      url: "https://tracker.example",
    };
    window.previewPosts = ({ posts, make }) => {
      window.deliver = (text, interrupted = false) => {
        posts.unshift(make(0, text, 1));
        progress.checked_at++;
        progress.status = interrupted ? "needs_attention" : "connected";
        progress.received = interrupted ? 0 : 1;
        progress.sync_pending = interrupted ? 1 : 0;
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
          progress: {
            ...progress,
            status: window.checking ? "checking" : progress.status,
          },
          busy: !!window.checking,
          matches: [],
        };
        if (method === "onboarding_status") return { ...result, network };
        if (method === "network_status") {
          window.sawBusy ||= network.busy;
          return network;
        }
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
  // A peer may time out fetching proofs after saving the post locally.
  await page.evaluate(() => window.deliver("Saved before timeout", true));
  await feed.getByText("Saved before timeout").first().waitFor();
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
  await page.evaluate(() => {
    window.scrollTo(0, 500);
    window.deliver("Interrupted while reading", true);
  });
  const reload = page.getByRole("button", { name: "Reload feed" });
  await reload.waitFor();
  assert.equal(await feed.getByText("Interrupted while reading").count(), 0);
  await reload.click();
  await feed.getByText("Interrupted while reading").first().waitFor();
  // The Network panel first observes a check in flight. It has no previous
  // completed check to compare against when the reader goes straight home.
  await page.evaluate(() => {
    window.checking = true;
    window.dispatchEvent(new Event("mdt-community"));
  });
  await page.locator(".section-network").click();
  await page.waitForFunction(() => window.sawBusy);
  await page
    .locator(".network-status", { hasText: "Network connecting" })
    .waitFor();
  await page.evaluate(() => {
    window.checking = false;
    window.deliver("Delivered while browsing Network");
  });
  await page
    .locator(".network-status", { hasText: "Network connected" })
    .waitFor();
  await page.locator(".section-feed").click();
  await feed.getByText("Delivered while browsing Network").first().waitFor();
  console.log(
    "Automatic delivery, manual refresh, paused sync and reading position passed.",
  );
});
