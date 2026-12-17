// This module runs in each native WebView. Only the three test profiles may act.
const invoke = (cmd, args) => window.__TAURI_INTERNALS__.invoke(cmd, args);
const rpc = (method, args) =>
  invoke("network_request", { request: { method, ...args } });
const snapshot = (args) => invoke("snapshot", { following: false, ...args });
const send = async (message) => {
  const response = await fetch("/step", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ name, ...message }),
  });
  if (!response.ok) throw Error("Runner error");
  return response.json();
};
const record = (key, value = true) => send({ key, value });
const receive = (key) => send({ key });
const check = (ok, message) => {
  if (!ok) throw Error(message);
};
const wait = async (read, label, timeout = 12000) => {
  const start = Date.now();
  while (Date.now() - start < timeout) {
    const value = await read();
    if (value) return value;
    await new Promise((resolve) => setTimeout(resolve, 60));
  }
  throw Error("Timed out waiting for " + label);
};
const find = (selector, text) =>
  [...document.querySelectorAll(selector)].find(
    (el) => !el.disabled && (!text || el.textContent.trim() === text),
  );
const element = (selector, text) =>
  wait(() => find(selector, text), text || selector);
const click = async (selector, text) => (await element(selector, text)).click();
const button = (text) => click("button", text);
const fill = async (selector, value) => {
  const input = await element(selector);
  Object.getOwnPropertyDescriptor(
    Object.getPrototypeOf(input),
    "value",
  ).set.call(input, value);
  input.dispatchEvent(new Event("input", { bubbles: true }));
};
const close = async () => {
  await click('dialog[open] [aria-label="Close"]');
  await wait(() => !document.querySelector("dialog[open]"), "close sheet");
};
async function direct() {
  await click(".section-network");
  await button("Connect peer");
  await element(".ticket-input");
}
async function ticket() {
  if (!find(".ticket-output")) await button("Start peer sharing");
  const ticket = (await element(".ticket-output")).value;
  check(ticket.startsWith("mdt1:"), "Invalid ticket");
  return ticket;
}
async function sync(ticket, expected) {
  await fill(".ticket-input", ticket);
  await button("Sync with peer");
  const result = await element(
    ".peer-connection section:first-child .peer-feedback",
  );
  check(
    expected.test(result.textContent),
    "Sync returned " + result.textContent,
  );
}
async function post(text, reply) {
  await click(reply ? reply + ' [aria-label="Reply"]' : ".write-button");
  await fill(".composer textarea", text);
  await click(".composer-footer .primary");
  await wait(
    async () =>
      (await snapshot()).feed.posts.some((p) => p.body.includes(text)),
    "persist " + text,
  );
  await wait(() => !find(".composer"), "dismiss composer");
}
async function discover() {
  await rpc("tracker_configure", {
    url: await receive("tracker"),
    enabled: true,
    sync_connections: true,
    cache_posts: false,
    bluesky_fallback: false,
  });
  const result = await rpc("discover");
  check(result.status === "connected", result.detail);
}
let name;
try {
  const info = await rpc("status");
  name = profiles[info.profile];
  check(info.local_only && name, "Requires isolated profiles");
  localStorage.setItem("mdt-editor", "markdown");
  const existing = (await rpc("onboarding_status")).setup.completed;
  if (!existing) {
    await invoke("save_setting", { key: "name", value: name });
    await click(".onboarding-footer button");
  }
  await element(".profile-button strong", name);
  const tab = (text) => click('[aria-label="Feed filter"] *', text);
  if (existing) {
    check(
      name === "Ben" && info.author === (await receive("Ben key")),
      "Identity changed after restart",
    );
    const ada = await receive("Ada key");
    const data = await snapshot({ following: true });
    check(
      data.contacts[0]?.author === ada &&
        data.feed.posts.some((p) => p.metadata.author === ada),
      "Missing follow after restart",
    );
    await receive("Ada advertised");
    await discover();
    await tab("Following");
    await wait(
      () => find(".feed-tabs")?.dataset.following === "true",
      "Following tab after restart",
    );
    await record("Waiting for scheduled delivery");
    // The automatic worker checks after 45–75s. Allow a further onboarding poll.
    await wait(
      () => find(".feed")?.innerText.includes("Scheduled delivery"),
      "scheduled post in the open feed",
      110000,
    );
    await record("Automatic delivery passed");
    await click(".section-network");
    await click(".network-person");
    await button("Unfollow");
    check(
      (await snapshot()).contacts.length === 1,
      "Unfollow skipped confirmation",
    );
    await button("Confirm unfollow");
    await wait(async () => !(await snapshot()).contacts.length, "unfollow");
    check(
      !(await snapshot({ following: true })).feed.posts.some(
        (p) => p.metadata.author === ada,
      ),
      "Unfollowed author in Following",
    );
    check(
      (await snapshot()).feed.posts.some((p) => p.metadata.author === ada),
      "Unfollow lost saved posts",
    );
    await record("Restart passed");
  } else {
    await record(name + " key", info.author);
    if (name === "Ada") {
      await post("First note #ada.test/o/fieldwork");
      const first = (await snapshot()).feed.posts[0];
      await record("First post", first.id);
      await rpc("post", {
        body: "Attachment",
        attachments: [await receive("fixture")],
        resolve_mentions: false,
      });
      await direct();
      await record("Ada ticket", await ticket());
      const ben = await receive("Ben ticket");
      await sync(ben, /Received 2 posts/);
      const stats = async () =>
        (await invoke("reactions", { ids: [first.id] }))[first.id];
      const counts = await stats();
      check(
        counts.likes === 1 && counts.replies === 1 && !counts.bookmarks,
        "Remote counts or private save mismatch",
      );
      await close();
      await click(".section-feed");
      await click('[data-tip="Activity"]');
      await wait(
        () => find(".activity-list")?.innerText.includes("Reply from Ben"),
        "reply in Activity",
      );
      await close();
      await record("Reply and like received");
      await receive("Unlike signed");
      await direct();
      await sync(ben, /Received 1 post/);
      check((await stats()).likes === 0, "Withdrawn like still visible");
      await close();
      await record("Ada passed");
      await discover();
      await record("Ada advertised");
      await receive("Waiting for scheduled delivery");
      await post("Scheduled delivery");
      await record("New post after restart");
    } else if (name === "Ben") {
      await direct();
      await sync("invalid", /Couldn’t sync/);
      const ada = await receive("Ada ticket");
      await sync(ada, /Received 2 posts and 1 file/);
      const data = await snapshot();
      check(
        data.feed.posts.length === 2 && !data.contacts.length,
        "Unexpected first sync",
      );
      const file = data.feed.posts.find((p) => p.metadata.attachments.length);
      await invoke("export_media", {
        id: file.id,
        attachment: file.metadata.attachments[0],
        path: info.profile + "/received.txt",
      });
      await record("Attachment downloaded");
      await sync(ada, /up to date/);
      await element(".directory-line span", "Ada");
      await element(".directory-line span", "fieldwork");
      await click(".peer-result button", "Follow");
      await element(".peer-result span", "Following");
      await button("View posts");
      const row =
        '.feed>.post[data-post="' + (await receive("First post")) + '"]';
      await element(row);
      await tab("Following");
      await wait(
        () => find(".feed-tabs")?.dataset.following === "true",
        "Following tab",
      );
      await click(row + ' [aria-label="Bookmark"]');
      await element(row + ' [aria-label="Bookmark"][aria-pressed="true"]');
      await click(row + ' [aria-label="Like publicly"]');
      await element(row + ' [aria-label="Unlike"]');
      await post("Reply from Ben", row);
      if (find("dialog[open]")) await close();
      await direct();
      await record("Ben ticket", await ticket());
      await receive("Reply and like received");
      await receive("Cam passed");
      await close();
      await click(".section-feed");
      await click(row + ' [aria-label="Unlike"]');
      await element(row + ' [aria-label="Like publicly"]');
      await record("Unlike signed");
      await record("Ben passed");
    } else {
      await direct();
      await sync(await ticket(), /own peer ticket/);
      await sync(await receive("Ben ticket"), /Received 2 posts/);
      const ben = await receive("Ben key");
      const ada = await receive("Ada key");
      // A reply with an unknown parent can be hidden in the general feed.
      check(
        (await snapshot({ author: ben })).feed.posts.length === 2,
        "Missing Ben's signed events",
      );
      check(
        !(await snapshot({ author: ada })).feed.posts.length,
        "Sync unexpectedly copied another author",
      );
      await sync(await receive("Ada ticket"), /Received 2 posts and 1 file/);
      check(
        (await snapshot()).feed.posts.some((p) => p.body === "Reply from Ben"),
        "Reply unavailable after loading parent",
      );
      await record("Cam passed");
    }
  }
} catch (error) {
  await send({
    error:
      String(error) +
      " " +
      (error.stack || "") +
      " " +
      document.body.innerText.replace(/mdt1:\S+/g, "[ticket]").slice(-700),
  });
}
