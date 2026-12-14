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
  await p.locator("[role=log] .vd-feedback").waitFor();
  await input.waitFor();
  assert.doesNotMatch(
    await p.locator(".vd-feedback").innerText(),
    /example.com|Taylor Lane/,
  );
  await click("Add expected result");
  assert.equal(await input.inputValue(), "I expected ");
  await input.fill("I expected the feed to scroll normally.");
  await input.press("Enter");
  await p.locator(".vd-feedback pre").waitFor();
  assert.deepEqual(await p.evaluate(() => window.sent), []);
  await click("Send to Codex");
  const field = input;
  await p.locator('.vd-feedback [data-speaker="assistant"]').waitFor();
  const sent = await p.evaluate(() => window.sent);
  assert.equal(sent.length, 1);
  assert.equal(sent[0].cmd, "vibe_feedback");
  assert.deepEqual(Object.keys(sent[0].args).sort(), [
    "id",
    "notes",
    "provider",
  ]);
  assert.match(sent[0].args.notes, /Scrolling freezes/);
  assert.match(sent[0].args.notes, /scroll normally/);
  assert.doesNotMatch(
    JSON.stringify(sent),
    /Taylor|Lane|Mira|example|415\)|Users|Desktop|@/i,
  );
  assert.doesNotMatch(
    await p.locator('.vd-feedback [data-speaker="assistant"]').innerText(),
    /Mira|Chen|someone|private/,
  );
  await click("Edit");
  await field.fill("Feed freezes on scroll. API key: verysecret");
  await field.press("Enter");
  await click("Review post");
  assert.doesNotMatch(
    await p.locator(".vd-feedback pre").innerText(),
    /verysecret/,
  );
  await click("Edit");
  await field.fill("Feed freezes on scroll. @someone");
  await field.press("Enter");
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
  await click("Suggest a feature");
  assert.match(await input.inputValue(), /love to/);
  await field.fill("Please add larger captions.");
  await field.press("Enter");
  await click("Review post");
  assert.equal(await p.evaluate(() => window.sent.length), 1);
  assert.equal(await p.evaluate(() => window.requests.length), 2);
  await p.keyboard.press("Escape");
  await input.waitFor();
  await p.locator(".vd-feedback").waitFor({ state: "detached" });
  await input.fill("A private chat about hiking.");
  await input.press("Enter");
  await p.getByRole("button", { name: "Shorter" }).waitFor();
  await input.fill("Keep this unfinished thought");
  await click("Chat options");
  await click("Give feedback");
  await input.fill("Let me pin my favorite feeds.");
  await input.press("Enter");
  await p.getByRole("button", { name: "Send to Codex" }).waitFor();
  assert.match(
    await p.getByRole("log").innerText(),
    /private chat about hiking/,
  );
  await click("Send to Codex");
  await p.locator('.vd-feedback [data-speaker="assistant"]').waitFor();
  assert.equal(
    await p.evaluate(() => window.sent.at(-1).args.notes),
    "Let me pin my favorite feeds.",
  );
  await click("End feedback");
  assert.equal(await input.inputValue(), "Keep this unfinished thought");
  await input.fill("Continue the original conversation");
  await input.press("Enter");
  await p.getByRole("button", { name: "Shorter" }).waitFor();
  assert.doesNotMatch(
    await p.evaluate(() => JSON.stringify(window.sent.at(-1))),
    /pin my favorite/,
  );
  console.log(
    "Feedback privacy, review, retry, tag navigation and manual drafting passed",
  );
});
