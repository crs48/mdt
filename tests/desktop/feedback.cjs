const workspace = require("./workspace.cjs");
const assert = require("node:assert/strict");

workspace(async (_, p) => {
  await p.addInitScript(() => {
    const native = window.__TAURI_INTERNALS__,
      invoke = native.invoke;
    window.sent = [];
    native.invoke = async (cmd, args) => {
      if (cmd === "vibe_snapshot")
        return {
          config: {
            provider: "codex",
            model: "",
            include_private: true,
            tools: true,
          },
          workspace: { messages: [], code: "" },
        };
      if (cmd === "vibe_save_workspace") return;
      if (cmd === "vibe_feedback" || cmd === "vibe_cli_chat") {
        window.sent.push({ cmd, args });
        return "Feed freezes on scroll. Mira Chen @someone https://private.example";
      }
      return invoke(cmd, args);
    };
  });
  await p.goto("https://mdt.test/");
  const click = (name) => p.getByRole("button", { name, exact: true }).click();
  await p.locator(".feed>.post").first().focus();
  await click("New AI chat");
  const input = p.getByLabel("Message to AI");
  await input.fill(
    "Help me report a bug. Scrolling freezes for Taylor Lane. me@example.com +1 (415) 555-1212 /Users/taylor/Desktop",
  );
  await input.press("Enter");
  await click("Draft with AI");
  assert.deepEqual(await p.evaluate(() => window.sent), []);
  await click("Send to Codex");
  const field = p.getByLabel("Feedback", { exact: true });
  await field.waitFor();
  const sent = await p.evaluate(() => window.sent);
  assert.equal(sent.length, 1);
  assert.equal(sent[0].cmd, "vibe_feedback");
  assert.deepEqual(Object.keys(sent[0].args).sort(), [
    "id",
    "notes",
    "provider",
  ]);
  assert.match(sent[0].args.notes, /Scrolling freezes/);
  assert.doesNotMatch(
    JSON.stringify(sent),
    /Taylor|Lane|Mira|example|415\)|Users|Desktop|@/i,
  );
  assert.doesNotMatch(await field.inputValue(), /Mira|Chen|someone|private/);
  await field.fill("Feed freezes on scroll. API key: verysecret");
  await click("Review post");
  assert.doesNotMatch(
    await p.locator(".vd-feedback pre").innerText(),
    /verysecret/,
  );
  await click("Edit");
  await field.fill("Feed freezes on scroll. @someone");
  await click("Review post");
  const preview = await p.locator(".vd-feedback pre").innerText();
  assert.match(preview, /^#mdt\.sh\/o\/feedback\n\nFeed freezes/);
  assert.doesNotMatch(preview, /someone|verysecret/);
  assert.equal(await p.evaluate(() => window.requests?.length ?? 0), 0);
  assert.ok(
    await p.getByRole("button", { name: "Publish publicly" }).isDisabled(),
  );
  await p.getByLabel("I checked for private details").check();
  await p.evaluate(() => (window.fail = true));
  await click("Publish publicly");
  await p.locator(".vd-feedback [role=alert]").waitFor();
  await click("Publish publicly");
  await p.locator(".vd-feedback [role=status]").waitFor();
  const posts = await p.evaluate(() => window.requests);
  assert.equal(posts.length, 2);
  assert.deepEqual(posts[0], posts[1]);
  assert.deepEqual(posts[1], {
    body: preview,
    replyTo: null,
    circleId: null,
    attachments: [],
    destinations: [],
    idempotencyKey: posts[0].idempotencyKey,
  });
  await click("#mdt.sh/o/feedback ↗");
  await p
    .locator(".feed>.post")
    .filter({ hasText: "Feed freezes" })
    .first()
    .waitFor();
  await click("New AI chat");
  await click("Give feedback");
  await field.fill("Please add larger captions.");
  await click("Review post");
  assert.equal(await p.evaluate(() => window.sent.length), 1);
  assert.equal(await p.evaluate(() => window.requests.length), 2);
  await p.keyboard.press("Escape");
  await input.waitFor();
  console.log(
    "Feedback privacy, review, retry, tag navigation and manual drafting passed",
  );
});
