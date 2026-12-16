const assert = require("node:assert/strict");
const workspace = require("./workspace.cjs");

workspace(async (_, page) => {
  // All links are fixture data. The native browser handoff is intercepted too.
  await page.addInitScript(() => {
    window.previewPosts = ({ posts, make }) => {
      const target = posts[0];
      const mine = make(5, "Where do you feel most at home?", 6000);
      posts.push(mine); // Outside the first page, resolved by conversation ID.
      const { name, author } = posts[2].metadata;
      const card = { service: "telegram", link: "https://t.me/noa_demo" };
      const { invoke } = window.__TAURI_INTERNALS__;
      window.connectActions = [];
      window.connectOpens = [];
      Object.defineProperty(navigator, "clipboard", {
        value: { writeText: async (link) => (window.copied = link) },
      });
      // Single host. Echo the encrypted draft update without opening a socket.
      window.testRelay = ({ after, event }) => ({
        base: "https://guest.test",
        after,
        events: event ? [event] : [],
        frozen: false,
      });
      // No hardware, network discovery or real peer. Only test the handoff.
      window.previews = 0;
      Object.defineProperty(navigator, "mediaDevices", {
        value: {
          getUserMedia: async () => {
            window.previews++;
            return new MediaStream();
          },
          enumerateDevices: async () => [],
        },
      });
      Object.defineProperty(HTMLMediaElement.prototype, "srcObject", {
        value: null,
        writable: true,
      });
      window.RTCPeerConnection = class {
        iceGatheringState = "complete";
        createDataChannel() {
          return {};
        }
        async createOffer() {
          return { type: "offer", sdp: "a=candidate:test" };
        }
        async setLocalDescription(offer) {
          this.localDescription = offer;
        }
        close() {}
      };
      window.target = { author: target.metadata.author, post: target.id };
      window.friend = { author, expected: card };
      const inbox = {
        settings: {
          card: { service: "telegram", link: "https://t.me/taylor_demo" },
          requests: "mutuals",
          automatic: false,
          calls: "mutuals",
          selected: [],
        },
        contacts: [{ name, author, card }],
        invitations: [
          {
            id: "a".repeat(64),
            kind: "talk",
            name,
            author,
            card,
            post: mine.id,
            link: null,
            expires: Math.floor(Date.now() / 1000) + 3600,
          },
        ],
        pending: 0,
        enabled: true,
        problem: null,
      };
      window.__TAURI_INTERNALS__.invoke = async (cmd, args) => {
        if (cmd === "connect_open") {
          window.connectOpens.push(args);
          return;
        }
        if (cmd === "connect_action") {
          const { action } = args;
          window.connectActions.push(action);
          if (action.type === "dismiss")
            inbox.invitations = inbox.invitations.filter(
              (i) => i.id !== action.id,
            );
          if (action.type === "settings") inbox.settings = action.settings;
          if (action.kind === "call")
            inbox.invitations.push({
              id: "b".repeat(64),
              author,
              name,
              kind: "call",
              link: "https://guest.test/#call=" + "c".repeat(64),
              expires: action.expires,
              post: null,
              card: null,
            });
        }
        if (cmd === "connect_action" || cmd === "connect_state")
          return structuredClone(inbox);
        return invoke(cmd, args);
      };
    };
  });
  await page.goto("https://mdt.test/");
  const button = (name) => page.getByRole("button", { name, exact: true });
  const actions = () => page.evaluate(() => window.connectActions);
  const target = page.locator(".feed>.post").first();
  const include = page.getByRole("checkbox", {
    name: /Include my Telegram link/,
  });
  const close = async () => {
    await page.keyboard.press("Escape");
    await page.locator("dialog.sheet").waitFor({ state: "detached" });
  };
  // Consent is per invitation, including on a repeat visit to the same post.
  for (const share of [true, false]) {
    await target.getByRole("button", { name: /More actions for Mira/ }).click();
    await page.getByText("Want to talk about this?", { exact: true }).click();
    assert.equal(await include.isChecked(), false);
    assert.equal((await actions()).length, share ? 0 : 1);
    if (share) await include.check();
    await button("Send invitation").click();
    await page.getByText(/Sent to the relay/).waitFor();
    assert.deepEqual((await actions()).at(-1), {
      type: "send",
      kind: "talk",
      ...(await page.evaluate(() => window.target)),
      share,
    });
    await close();
  }
  assert.equal(await page.evaluate(() => window.requests), undefined);

  const bell = page.getByRole("button", { name: /^Activity(, new updates)?$/ });
  await bell.click();
  const activity = page.getByRole("dialog", { name: "Activity" });
  const excerpt = activity.getByText("Where do you feel most at home?");
  await excerpt.waitFor();
  await page.setViewportSize({ width: 360, height: 740 });
  assert.ok(await activity.evaluate((el) => el.scrollWidth <= el.clientWidth));
  await page.setViewportSize({ width: 1240, height: 800 });
  assert.deepEqual(await page.evaluate(() => window.connectOpens), []);
  await activity.getByRole("button", { name: "Open Telegram" }).click();
  assert.deepEqual(await page.evaluate(() => window.connectOpens), [
    await page.evaluate(() => window.friend),
  ]);
  await button("Call now").click();
  await button("Host a call").waitFor();
  assert.equal(await page.evaluate(() => window.previews), 0);
  await button("Host a call").click();
  await button("Create invite").click();
  const caller = page.getByLabel("Invite an MDT contact");
  assert.equal(
    await caller.inputValue(),
    await page.evaluate(() => window.friend.author),
  );
  assert.equal((await actions()).length, 2, "No auto-send from preview");
  const link = await page.getByLabel("Private call link").inputValue();
  assert.match(link, /^https:\/\/guest\.test\/#call=[0-9a-f]{64}$/);
  await button("Send invite").click();
  await button("Invited").waitFor();
  const call = (await actions()).at(-1);
  assert.equal(call.kind, "call");
  assert.equal(call.author, await caller.inputValue());
  assert.equal(call.link, link);
  assert.ok(call.expires > Date.now() / 1000);
  assert.ok(call.expires <= Date.now() / 1000 + 180);
  await page
    .locator(".clips")
    .getByRole("button", { name: "Close", exact: true })
    .click();
  await button("Home").click();
  await bell.click();
  await activity.getByRole("button", { name: "Join call" }).click();
  await button("Back to Clips").waitFor();
  await button("Join call").waitFor();
  assert.equal(
    await page.evaluate(() => window.previews),
    1,
    "Guest must confirm before preview",
  );
  await button("Back to Clips").click();
  await button("Home").click();
  await bell.click();
  await activity
    .getByRole("article")
    .filter({ hasText: "Where do you feel most at home?" })
    .getByRole("button", { name: "Dismiss" })
    .click();
  await excerpt.waitFor({ state: "detached" });
  assert.deepEqual((await actions()).at(-1), {
    type: "dismiss",
    id: "a".repeat(64),
  });
  await close();

  await target.getByRole("button", { name: "Repost or quote" }).click();
  const friend = await page.evaluate(() => window.friend);
  await page.getByLabel("Share privately").selectOption(friend.author);
  await button("Copy post link and open Telegram").click();
  await page.getByText(/Post link copied/).waitFor();
  assert.equal(
    await page.evaluate(() => window.copied),
    "https://guest.test/p/" + (await page.evaluate(() => window.target.post)),
  );
  assert.deepEqual(await page.evaluate(() => window.connectOpens), [
    friend,
    friend,
  ]);
  assert.equal(await page.evaluate(() => window.reactionsWritten), undefined);
  await close();

  await target.getByRole("button", { name: /More actions for Mira/ }).click();
  await page.getByText("Connect privately", { exact: true }).click();
  const author = await page.evaluate(() => window.target.author);
  await button("Request contact link").click();
  await page.getByText(/Sent to the relay/).waitFor();
  assert.deepEqual((await actions()).at(-1), {
    type: "send",
    kind: "request",
    author,
  });
  await button("Share my Telegram link").click();
  assert.deepEqual((await actions()).at(-1), {
    type: "send",
    kind: "card",
    author,
  });
  const before = (await actions()).length;
  await button("Write together").click();
  await button("Write with Mira Chen").click();
  const recipient = page.getByLabel("Invite an MDT contact");
  assert.equal(await recipient.inputValue(), author);
  assert.equal((await actions()).length, before);
  await button("Send invite").click();
  await button("Invited").waitFor();
  const writing = (await actions()).at(-1);
  assert.equal(writing.kind, "write");
  assert.equal(writing.author, author);
  assert.match(writing.link, /^https:\/\/guest\.test\/#compose=[0-9a-f]{64}$/);
  assert.ok(writing.expires > Date.now() / 1000);
  assert.ok(writing.expires <= Date.now() / 1000 + 4 * 3600);
  await button("End session").click();
  await recipient.waitFor({ state: "detached" });
  await close();

  await page.locator(".profile-button").click();
  await page.getByRole("button", { name: "Account", exact: true }).click();
  const automatic = page.getByRole("checkbox", { name: /automatically/ });
  assert.equal(await automatic.isChecked(), false);
  await automatic.check();
  await page.getByLabel("Preferred messenger").selectOption("x");
  await page.getByLabel(/X \(Twitter\) handle/).fill("@taylor_demo");
  assert.equal(await automatic.isChecked(), false);
  await button("Save connection settings").click();
  await page.waitForFunction(
    () => window.connectActions.at(-1)?.type === "settings",
  );
  assert.deepEqual((await actions()).at(-1).settings, {
    card: { service: "x", link: "@taylor_demo" },
    requests: "mutuals",
    calls: "mutuals",
    automatic: false,
    selected: [],
  });
  assert.doesNotMatch(
    await page.evaluate(() => JSON.stringify(localStorage)),
    /taylor_demo|noa_demo/,
  );
  console.log(
    "Talk invite, private Activity, call host and guest handoff, shared writing, Telegram and consent reset passed",
  );
}).catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
