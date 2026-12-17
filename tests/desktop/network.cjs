// Run against the built desktop client with the same dependencies as workspace.cjs.
const assert = require("node:assert/strict");
const workspace = require("./workspace.cjs");

async function checkDirectoryStates(page) {
  await page.goto("https://mdt.test/");
  await page.locator(".section-network").waitFor();
  await page.evaluate(() => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    const now = Math.floor(Date.now() / 1000);
    const state = {
      busy: false,
      config: { enabled: true, url: "https://tracker.example" },
      progress: { status: "connected", checked_at: now },
      matches: [],
    };
    window.offline = true;
    window.__TAURI_INTERNALS__.invoke = async (cmd, args = {}) => {
      if (cmd === "snapshot")
        return { ...(await invoke(cmd, args)), contacts: [] };
      if (cmd !== "network_request") return invoke(cmd, args);
      switch (args.request.method) {
        case "seeding":
          return { config: { mode: "off" }, limits: { connections: 0 } };
        case "network_status":
          if (window.offline) throw Error("Offline");
          return structuredClone(state);
        case "discover":
          state.matches = Array.from({ length: 13 }, (_, i) => ({
            new: true,
            first_seen: now,
            last_sync: 0,
            binding: {
              author: (i + 1).toString(16).padStart(64, "0"),
              platform: "bluesky",
              handle: `friend${i + 1}.example`,
              account: `did:plc:friend${i + 1}`,
              expires_at: now + 86400,
            },
          }));
          return { ...state.progress, matched: 13, received: 0, cached: 0 };
        default:
          return invoke(cmd, args);
      }
    };
  });
  await page.getByRole("button", { name: "Refresh", exact: true }).click();
  await page.locator(".section-network").click();
  const network = page.locator(".network-view");
  const map = network.getByRole("region", { name: "Connection map" });
  const nodes = map.locator(".net-node");
  const rows = network.locator(".network-person");
  const retry = network.getByRole("button", { name: "Retry" });
  await retry.waitFor();
  await page.evaluate(() => {
    window.offline = false;
  });
  await retry.click();
  await retry.waitFor({ state: "hidden" });
  await network.getByText("Your connections will appear here").waitFor();
  assert.equal(await nodes.count(), 0);
  assert.equal(await rows.count(), 0);

  await map.getByRole("button", { name: "Find people" }).click();
  await rows.nth(11).waitFor();
  assert.equal(await rows.count(), 12);
  assert.equal(await nodes.count(), 6);
  await map.getByRole("button", { name: "Previous connections" }).click();
  await map.getByText("@friend13.example").waitFor();
  assert.equal(await nodes.count(), 1);
  await map.getByRole("button", { name: "Next connections" }).click();
  await map.getByText("@friend1.example").waitFor();
  await network.getByRole("button", { name: /Show more/ }).click();
  await rows.nth(12).getByText("@friend13.example").waitFor();
  assert.equal(await rows.count(), 13);
}

workspace(async (_, page) => {
  const external = [];
  page.on("request", (request) => {
    const url = new URL(request.url());
    if (/^https?:$/.test(url.protocol) && url.origin !== "https://mdt.test")
      external.push(url.href);
  });
  await checkDirectoryStates(page);
  await page.goto("https://mdt.test/");
  await page.locator(".section-network").waitFor();
  const mine = "mdt1:" + "a".repeat(320);
  const friend = "mdt1:" + "b".repeat(320);
  await page.evaluate(
    async ({ mine, friend }) => {
      const invoke = window.__TAURI_INTERNALS__.invoke;
      const { author, contacts } = await invoke("snapshot");
      const calls = { modes: [], sync: [], discovery: 0, settings: [] };
      window.networkCalls = calls;
      calls.follow = [];
      Object.defineProperty(navigator, "clipboard", {
        value: {
          writeText: async (text) => {
            calls.copied = text;
          },
        },
      });
      const now = Math.floor(Date.now() / 1000);
      const refresh = () => window.dispatchEvent(new Event("mdt-community"));
      const community = {
        author,
        root: "f".repeat(64),
        pinned: null,
        members: [author, "f".repeat(64)],
        available: 2,
        pending: [],
        bluesky: [],
        endorsements: [],
        contributors: 0,
        conflicts: 0,
      };
      const match = (name, handle, last_sync) => {
        const key = contacts.find((contact) => contact.name === name).author;
        return {
          new: true,
          first_seen: now - 3600,
          last_sync,
          binding: {
            author: key,
            platform: "bluesky",
            handle,
            account: "did:plc:" + key.slice(0, 24),
            expires_at: now + 86400,
          },
        };
      };
      const network = {
        config: {
          enabled: true,
          url: "https://tracker.example",
          cache_posts: true,
          sync_connections: true,
          bluesky_fallback: true,
        },
        progress: {
          status: "connected",
          detail: "Connected",
          checked_at: now,
          matched: 0,
          received: 0,
          cached: 0,
        },
        busy: false,
        matches: [],
      };
      let mode = "auto";
      window.__TAURI_INTERNALS__.invoke = async (cmd, args = {}) => {
        if (cmd === "follow") {
          calls.follow.push(args.enabled);
          if (args.enabled)
            contacts.push({ author: args.author, name: args.name });
          else
            contacts.splice(
              contacts.findIndex((c) => c.author === args.author),
              1,
            );
          return;
        }
        if (cmd === "snapshot") {
          calls.filter = args.author;
          return {
            ...(await invoke(cmd, args)),
            contacts: structuredClone(contacts),
          };
        }
        if (cmd === "peer_ticket") return mine;
        if (cmd === "sync_peer") {
          calls.sync.push(args.ticket);
          if (args.ticket !== friend) throw Error("Unexpected ticket");
          const synced = network.matches.find(
            (m) => m.binding.handle === "noa.example",
          );
          synced.last_sync = Math.floor(Date.now() / 1000);
          return {
            author: synced.binding.author,
            peer: { name: "Noa Rivera" },
            received: 4,
            media_received: 2,
            media_pending: 0,
            caught_up: true,
          };
        }
        if (cmd !== "network_request") return invoke(cmd, args);
        const request = args.request;
        switch (request.method) {
          case "onboarding_status": {
            const state = await invoke(cmd, args);
            state.social.settings.accounts.bluesky = {
              handle: "taylor.example",
              id: "did:plc:" + author.slice(0, 24),
            };
            return structuredClone({ ...state, network, community });
          }
          case "network_status":
            return structuredClone(network);
          case "discover":
            calls.discovery++;
            network.matches = [
              match("Mira Chen", "mira.example", now - 120),
              match("Noa Rivera", "noa.example", 0),
            ];
            network.progress.matched = 2;
            refresh();
            return structuredClone(network.progress);
          case "network_seen":
            network.matches.forEach((match) => {
              match.new = false;
            });
            return {};
          case "tracker_configure": {
            const { method, ...config } = request;
            calls.settings.push(config);
            network.config = config;
            refresh();
            return {};
          }
          case "seeding": {
            if (request.mode) {
              mode = request.mode;
              calls.modes.push(mode);
            }
            const on = mode !== "off";
            return {
              config: { mode, network: "unknown" },
              power: "external",
              mobile: false,
              paused_reason: on ? null : "Seeding is turned off",
              limits: {
                connections: on ? 2 : 0,
                session_bytes: 8388608,
                burst_bytes: 8388608,
                bytes_per_minute: 1048576,
                requests_per_minute: 60,
              },
              remaining_burst_bytes: 8388608,
              traffic: {
                uploaded_bytes: 2048,
                downloaded_bytes: 1024,
                ratio: 2,
                checkpoint_error: null,
              },
            };
          }
          case "invite_request":
            if (request.operation.action === "inbox") return { enabled: true };
            if (request.operation.action === "connections")
              return {
                checked: 2,
                next: null,
                failed: 0,
                rows: [
                  {
                    id: "sample",
                    author: "c".repeat(64),
                    handle: "sam.example",
                    relationship: "Mutual follow",
                    intro: "Could I join?",
                    expires: now + 86400,
                    link: "https://mdt.test/request",
                  },
                ],
              };
            throw Error("Unexpected invitation operation");
          default:
            return invoke(cmd, args);
        }
      };
      refresh();
    },
    { mine, friend },
  );

  const network = page.locator(".network-view");
  const button = (name, scope = network) =>
    scope.getByRole("button", { name, exact: true });
  const dialog = (name) => page.getByRole("dialog", { name });
  async function dismiss(sheet) {
    await page.keyboard.press("Escape");
    await sheet.waitFor({ state: "hidden" });
  }
  async function fits(container) {
    assert.ok(
      await container.evaluate(
        (el) =>
          el.scrollWidth <= el.clientWidth &&
          document.documentElement.scrollWidth <= innerWidth,
      ),
      "Network content should fit without horizontal scrolling",
    );
  }

  await page.locator(".section-network").click();
  await network.waitFor();
  await button("Invite friends").click();
  const invites = dialog("Invitations");
  const tab = (name) => invites.getByRole("tab", { name });
  await tab("Invite friends").waitFor();
  await tab("Requests").click();
  await button("Check inbox settings", invites).click();
  await button("Check follows and followers", invites).click();
  await invites.getByText("@sam.example").waitFor();
  await tab("Community").click();
  await invites.getByText("Founding key").waitFor();
  await dismiss(invites);

  await button("Find people").first().click();
  const rows = network.locator(".network-person");
  const mira = rows.filter({ hasText: "mira.example" });
  const noa = rows.filter({ hasText: "noa.example" });
  await mira.waitFor();
  await noa.waitFor();
  assert.equal(await page.evaluate(() => window.networkCalls.discovery), 1);
  assert.match(await mira.innerText(), /Mira Chen/);
  const search = network.getByLabel("Search people");
  await search.fill("CHEN");
  await noa.waitFor({ state: "hidden" });
  await mira.waitFor();
  assert.equal(await network.locator(".net-node").count(), 1);
  await search.fill("noa.example");
  await mira.waitFor({ state: "hidden" });
  await noa.waitFor();
  await search.fill("");
  await mira.waitFor();
  const node = button("Connection details for Noa Rivera");
  await node.hover();
  await node
    .locator(".net-node-status")
    .getByText("Waiting for peer")
    .waitFor();
  await node.click();
  await dismiss(dialog("Connection details"));
  await button(/^Waiting\b/).click();
  await mira.waitFor({ state: "hidden" });
  await noa.click();
  const person = dialog("Connection details");
  await person
    .getByText(/noa\.example/)
    .first()
    .waitFor();
  await dismiss(person);

  const seed = network.getByRole("switch", { name: "Allow seeding" });
  await seed.click();
  await network
    .locator('[aria-label="Allow seeding"][aria-checked="false"]')
    .waitFor();
  await button("Connect peer").click();
  const paused = dialog("Direct connection");
  await paused.getByText(/Turn on Allow seeding/).waitFor();
  assert.equal(await button("Start peer sharing", paused).count(), 0);
  await dismiss(paused);
  await seed.click();
  await network
    .locator('[aria-label="Allow seeding"][aria-checked="true"]')
    .waitFor();
  assert.deepEqual(await page.evaluate(() => window.networkCalls.modes), [
    "off",
    "auto",
  ]);

  await button("Discovery settings").click();
  const settings = dialog("Discovery settings");
  assert.ok(
    await settings
      .getByRole("switch", { name: "Keep public copies online" })
      .isChecked(),
  );
  await button("Pause discovery", settings).click();
  await settings.waitFor({ state: "hidden" });
  assert.deepEqual(
    await page.evaluate(() => window.networkCalls.settings.at(-1)),
    {
      enabled: false,
      url: "https://tracker.example",
      cache_posts: true,
      sync_connections: true,
      bluesky_fallback: true,
    },
  );

  await page.setViewportSize({ width: 360, height: 780 });
  await fits(network);
  await button("Connect peer").click();
  const direct = dialog("Direct connection");
  await button("Start peer sharing", direct).click();
  await button("Copy ticket", direct).click();
  await page.waitForFunction(
    (ticket) => window.networkCalls.copied === ticket,
    mine,
  );
  assert.ok(await button("Sync with peer", direct).isDisabled());
  await direct.locator(".ticket-input").fill(" " + friend + " ");
  await fits(direct);
  await button("Sync with peer", direct).click();
  await direct
    .getByRole("status")
    .filter({ hasText: "Received 4 posts and 2 files." })
    .waitFor();
  assert.deepEqual(await page.evaluate(() => window.networkCalls.sync), [
    friend,
  ]);
  await direct.getByText("Noa Rivera", { exact: true }).waitFor();
  await direct.getByText("Following", { exact: true }).waitFor();
  await button("View posts", direct).waitFor();
  await fits(direct);
  await direct.locator(".ticket-input").fill("another ticket");
  assert.equal(await button("View posts", direct).count(), 0);
  await dismiss(direct);
  await button("All").click();
  await noa.getByText(/Synced/).waitFor();
  assert.equal(await node.getAttribute("data-state"), "synced");
  await node.click();
  const author = await person.locator(".net-key code").textContent();
  await button("Copy key", person).click();
  await button("Copied", person).waitFor();
  assert.equal(await page.evaluate(() => window.networkCalls.copied), author);
  await button("Unfollow", person).click();
  assert.deepEqual(await page.evaluate(() => window.networkCalls.follow), []);
  await button("Confirm unfollow", person).click();
  await button("Follow", person).click();
  await button("Unfollow", person).waitFor();
  assert.deepEqual(await page.evaluate(() => window.networkCalls.follow), [
    false,
    true,
  ]);
  await button("View posts", person).click();
  await network.waitFor({ state: "hidden" });
  await page.waitForFunction((id) => window.networkCalls.filter === id, author);
  assert.deepEqual(external, []);
  console.log(
    "Network invitations, discovery, sharing, direct sync and mobile layout passed",
  );
});
