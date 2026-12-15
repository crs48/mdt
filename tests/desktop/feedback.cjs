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
      if (cmd === "vibe_save_workspace") {
        window.saved = args.workspace;
        return;
      }
      if (cmd === "vibe_feedback" || cmd === "vibe_cli_chat") {
        window.sent.push({ cmd, args });
        if (args.task === "question") return "What should work better?";
        return {
          text: "Feed freezes on scroll. Mira Chen @someone https://private.example",
          attribution: {
            provider: "codex",
            model: "test-model",
            reported: true,
          },
        };
      }
      return invoke(cmd, args);
    };
  });
  await p.goto("https://mdt.test/");
  const click = (name) => p.getByRole("button", { name, exact: true }).click();
  await p.locator(".feed>.post").first().focus();
  await click("New AI chat");
  const input = p.getByLabel("Message to AI");
  const log = p.getByRole("log");
  const ask = async (text) => {
    await input.fill(text);
    await input.press("Enter");
  };
  const prompt = async (label) => {
    const group = p.getByRole("group", { name: "Suggested messages" });
    const el = group.getByRole("button", { name: label, exact: true });
    await el.click();
    await log
      .locator("article[data-speaker=user]")
      .filter({ hasText: label })
      .last()
      .waitFor();
    assert.equal(await input.inputValue(), "");
  };
  await ask(
    "Help me report a bug. Scrolling freezes for Taylor Lane. me@example.com +1 (415) 555-1212 /Users/taylor/Desktop",
  );
  await p.getByText("Send to Codex", { exact: true }).waitFor();
  assert.doesNotMatch(await log.innerText(), /Taylor Lane|example.com|Users/);
  await ask(
    'I expected the feed to scroll normally.\n{"access_token":"canaryOne"}\nCookie: sid=canaryTwo\nrecovery phrase: canaryThree',
  );
  assert.deepEqual(await p.evaluate(() => window.sent), []);
  await prompt("Send to Codex");
  await log.locator("pre").last().filter({ hasText: "Feed freezes" }).waitFor();
  const sent = await p.evaluate(() => window.sent);
  assert.equal(sent.length, 1);
  assert.equal(sent[0].cmd, "vibe_feedback");
  assert.equal(sent[0].args.task, "draft");
  assert.match(sent[0].args.notes, /Scrolling freezes/);
  assert.match(sent[0].args.notes, /scroll normally/);
  assert.doesNotMatch(
    JSON.stringify(sent),
    /Taylor|Lane|Mira|example|415\)|Users|Desktop|canary|@/i,
  );
  assert.doesNotMatch(await log.innerText(), /Mira|someone|private.example/);
  await prompt("Edit feedback");
  await ask("Feed freezes on scroll. API key: verysecret");
  await prompt("Add stack trace");
  await ask("at loadFeed /Users/taylor/Desktop");
  await prompt("Review post");
  const preview = await log.locator("pre").last().innerText();
  assert.match(preview, /^#mdt\.sh\/o\/feedback\n\nFeed freezes/);
  assert.doesNotMatch(preview, /verysecret|MDT |loadFeed|Desktop/);
  assert.doesNotMatch(
    JSON.stringify(await p.evaluate(() => window.sent)),
    /loadFeed/,
  );
  await log.locator(".ai-badge").last().click();
  const metadata = p.getByRole("dialog", { name: "Post metadata" });
  assert.match(await metadata.innerText(), /at loadFeed.*path/);
  await metadata.getByLabel("Close metadata").click();
  assert.equal(
    await p.getByRole("button", { name: "Publish publicly" }).count(),
    0,
  );
  await prompt("I checked for private details");
  assert.equal(await p.evaluate(() => window.requests?.length ?? 0), 0);
  await p.evaluate(() => (window.fail = true));
  await prompt("Publish publicly");
  await log.getByText(/couldn’t confirm publication/).waitFor();
  await prompt("Publish publicly");
  await log.getByText(/Posted to #mdt/).waitFor();
  const posts = await p.evaluate(() => window.requests);
  assert.equal(posts.length, 2);
  assert.deepEqual(posts[0], posts[1]);
  assert.deepEqual(posts[1], {
    body: preview,
    feedback: {
      version: require("../../package.json").version,
      area: "Desktop · feed",
      stack_trace: "at loadFeed [path]",
    },
    ai: [{ provider: "codex", model: "test-model", reported: true }],
    replyTo: null,
    circleId: null,
    attachments: [],
    destinations: [],
    idempotencyKey: posts[0].idempotencyKey,
  });
  await prompt("Back to chat");
  await ask("A private chat about hiking.");
  await p.getByRole("button", { name: "Make it shorter" }).waitFor();
  await input.fill("Keep this unfinished thought");
  await click("Chat options");
  await click("Give feedback");
  await prompt("Suggest a feature");
  await log.getByText("What should work better?").nth(1).waitFor();
  await ask("Let me pin my favorite feeds.");
  await prompt("Send to Codex");
  await p.getByRole("button", { name: "Review post" }).waitFor();
  assert.equal(
    await p.evaluate(() => window.sent.at(-1).args.notes),
    "Let me pin my favorite feeds.",
  );
  await click("End feedback");
  assert.equal(await input.inputValue(), "Keep this unfinished thought");
  await ask("Continue the original conversation");
  await p.getByRole("button", { name: "Make it shorter" }).waitFor();
  assert.doesNotMatch(
    await p.evaluate(() => JSON.stringify(window.sent.at(-1))),
    /pin my favorite|Scrolling freezes/,
  );
  assert.match(await log.innerText(), /private chat about hiking/);
  console.log("Feedback turns, privacy, review and retry passed");
});
