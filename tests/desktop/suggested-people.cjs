// Run against the built desktop client with the same dependencies as workspace.cjs.
const assert = require("node:assert/strict");
const workspace = require("./workspace.cjs");

workspace(async (_, page) => {
  await page.goto("https://mdt.test/");
  await page.locator(".feed>.post").first().waitFor();
  await page.evaluate(async () => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    const { contacts } = await invoke("snapshot");
    const calls = (window.suggestionCalls = {
      reads: [],
      follows: [],
      discover: 0,
    });
    const candidate = { name: "Casey", author: "c".repeat(64) };
    const root = "d".repeat(64);
    const post = (id, person, body, reply_to = null) => ({
      id,
      body,
      metadata: { ...person, format: "mdt.post.v4", reply_to, attachments: [] },
    });
    const signals = [
      post(
        "a".repeat(64),
        contacts[0],
        `[Quote](mdt://post/${root})\n\nGreat read.`,
      ),
      post("b".repeat(64), contacts[1], "Agreed!", root),
    ];
    window.__TAURI_INTERNALS__.invoke = async (cmd, args = {}) => {
      if (cmd === "network_request" && args.request.method === "discover")
        calls.discover++;
      if (cmd === "snapshot") {
        const result = await invoke(cmd, args);
        if (args.following) {
          calls.reads.push("following");
          result.feed.posts = signals;
        }
        return { ...result, contacts: structuredClone(contacts) };
      }
      if (cmd === "suggestion_posts") {
        calls.reads.push(args);
        return [
          ...signals,
          post(root, candidate, "Bring tea to the reading group."),
        ].filter((p) => args.ids.includes(p.id));
      }
      if (cmd === "follow") {
        calls.follows.push(args);
        if (args.enabled) contacts.push(candidate);
        return;
      }
      return invoke(cmd, args);
    };
  });
  await page.locator(".section-network").click();
  const view = page.getByRole("region", { name: "Through people you follow" });
  const calls = () => page.evaluate(() => window.suggestionCalls);
  await view.waitFor();
  assert.deepEqual(await calls(), { reads: [], follows: [], discover: 0 });
  await view.getByRole("button", { name: "Show suggestions" }).click();
  const row = view.getByRole("button", { name: /Casey/ });
  await row.waitFor();
  assert.match(await row.innerText(), /Mira Chen quoted this post/);
  assert.deepEqual(await calls(), {
    reads: [
      "following",
      { ids: ["a".repeat(64), "d".repeat(64), "b".repeat(64)] },
    ],
    follows: [],
    discover: 0,
  });
  await page.setViewportSize({ width: 360, height: 740 });
  assert(await view.evaluate((el) => el.scrollWidth <= el.clientWidth));
  await row.click();
  const sheet = page.getByRole("dialog", { name: "Connection details" });
  await sheet.getByText("Bring tea to the reading group.").waitFor();
  assert.deepEqual((await calls()).follows, []);
  await sheet.getByRole("button", { name: "Follow", exact: true }).click();
  await sheet.getByRole("button", { name: "Unfollow", exact: true }).waitFor();
  await page.keyboard.press("Escape");
  await view.getByText(/No new authors found/).waitFor();
  assert.deepEqual((await calls()).follows, [
    { author: "c".repeat(64), name: "Casey", enabled: true },
  ]);
  assert.equal((await calls()).discover, 0);
  console.log(
    "On-device suggestions, local post preview and explicit follow passed",
  );
}).catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
