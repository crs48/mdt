const assert = require("node:assert/strict");
const workspace = require("./workspace.cjs");

workspace(async (_, page) => {
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await page.addInitScript(() => {
    const api = window.__TAURI_INTERNALS__;
    const invoke = api.invoke;
    let completed = false;
    window.actions = [];
    api.invoke = async (command, args) => {
      const result = await invoke(command, args);
      if (command === "network_request") {
        if (args.request.method === "onboarding_complete") {
          window.localChoice = args.request;
          completed = true;
        }
        if (args.request.method === "onboarding_status") {
          result.setup.completed = completed;
          result.network.config.enabled = false;
          result.community = {
            root: null,
            author: "a".repeat(64),
            members: [],
            available: 0,
            pending: [],
            bluesky: [],
            endorsements: [],
            contributors: 0,
            conflicts: 0,
            pinned: null,
          };
        }
      }
      if (command === "snapshot") {
        result.contacts = [];
        result.feed = { posts: [], next: null };
      }
      if (["publish", "draft_exchange", "connect_social", "follow"].includes(command))
        window.actions.push(command);
      return result;
    };
  });
  await page.goto("https://mdt.test/");
  const button = (name) => page.getByRole("button", { name, exact: true });
  await button("Start locally for now").click();
  const start = page.getByRole("region", { name: "Get started" });
  await start.waitFor();
  assert.deepEqual(await page.evaluate(() => window.localChoice), {
    method: "onboarding_complete",
    provider: null,
    join_network: false,
    import_history: false,
  });
  await button("Open Clips").click();
  await button("Host a call").waitFor();
  await page.locator(".section-feed").click();
  await start.getByText("Start a draft").click();
  await button("Write together").waitFor();
  await page.keyboard.press("Escape");
  await page.locator("dialog.sheet").waitFor({ state: "detached" });
  await page.setViewportSize({ width: 360, height: 740 });
  assert(await start.evaluate((el) => el.scrollWidth <= el.clientWidth));
  await button("Find people and manage sharing").click();
  await button("Discovery settings").waitFor();
  assert.deepEqual(await page.evaluate(() => window.actions), []);
  assert.deepEqual(errors, []);
  console.log("Local setup, empty feed, Clips, draft and Network paths passed");
}).catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
