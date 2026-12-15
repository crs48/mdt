const workspace = require("./workspace.cjs");
const assert = require("node:assert/strict");
workspace(async (_, p) => {
  await p.addInitScript(() => {
    const api = window.__TAURI_INTERNALS__,
      invoke = api.invoke;
    window.ai = [];
    api.invoke = async (cmd, args) => {
      if (cmd === "vibe_snapshot")
        return {
          config: {
            provider: "claude",
            model: "alias",
            include_private: false,
          },
          workspace: { messages: [], code: "", chats: [] },
        };
      if (cmd === "vibe_configure" || cmd === "vibe_save_workspace") return;
      if (cmd === "vibe_cli_chat") {
        const q = args.messages.at(-1).content;
        if (q.startsWith("Give this conversation")) return "Walk";
        window.ai.push(args);
        if (window.ai.length === 1) {
          args.progress.onmessage("thinking");
          await new Promise((resolve) => (window.finishTurn = resolve));
        }
        if (q.endsWith("Draft a post"))
          return "What would you like to write about?";
        if (q.endsWith("Post about walking"))
          return 'Two possible directions.\n```mdt-ui\n{"suggestions":["Try a playful tone"],"choices":[{"title":"Casual","text":"A walk sounds great."},{"title":"Specific","text":"Lake walk at ten?"}]}\n```';
        return {
          text:
            window.ai.length === 1 ? "Count me in." : "A walk sounds great.",
          attribution: {
            provider: "claude",
            reported: true,
            model: "claude-test-" + window.ai.length,
          },
        };
      }
      return invoke(cmd, args);
    };
  });
  await p.goto("https://mdt.test/");
  const button = (name) => p.getByRole("button", { name, exact: true });
  const click = (name) => button(name).click();
  const chat = p.getByLabel("Message to AI");
  const send = async (text) => {
    await chat.fill(text);
    await chat.press("Enter");
  };
  const editor = p.locator(".composer textarea").first();
  await p.locator("[aria-label=Conversation]").first().click();
  await p.locator(".message .inline-reply").nth(1).click();
  await editor.fill("My own words");
  await editor.press("Escape");
  await click("Reply with Vibe to Noa Rivera");
  await chat.waitFor();
  assert.match(await chat.inputValue(), /My own words/);
  await send("Say yes. me@example.com");
  const status = p.locator(".vd-activity");
  await status.getByText("Thinking…").waitFor();
  assert.match(await status.innerText(), /Claude.*in thread/);
  assert.equal(
    await status
      .locator("> span")
      .evaluate((el) => getComputedStyle(el).animationName),
    "none",
  );
  await p.emulateMedia({ reducedMotion: "no-preference" });
  assert.equal(
    await status
      .locator("> span")
      .evaluate((el) => getComputedStyle(el).animationName),
    "vd-glint",
  );
  await p.emulateMedia({ reducedMotion: "reduce" });
  await p.evaluate(() => window.finishTurn());
  await status.waitFor({ state: "detached" });
  await button("Use in reply").waitFor();
  const req = await p.evaluate(() => window.ai[0]);
  assert.equal(req.library, false);
  assert.match(req.messages[0].content, /invitation to take a walk/);
  assert.match(req.messages[0].content, /close the app/);
  assert.doesNotMatch(req.messages[0].content, /ferry across/);
  await click("Make it shorter");
  await button("Use in reply").waitFor();
  assert.equal(await chat.inputValue(), "");
  assert.equal(await p.evaluate(() => window.ai.length), 2);
  assert.match(
    await p.evaluate(() => window.ai[1].messages.at(-1).content),
    /Make it shorter$/,
  );
  await click("Use in reply");
  const badge = p.locator(".vd-log .ai-badge").last();
  await badge.hover();
  await p.getByRole("tooltip").filter({ hasText: "claude-test-2" }).waitFor();
  assert.match(
    await p
      .getByRole("tooltip")
      .evaluate((el) => getComputedStyle(el).backgroundColor),
    /^rgb\(/,
  );
  await click("Hide model");
  assert.doesNotMatch(await badge.getAttribute("data-tip"), /claude-test/);
  await click("Credit the model");
  await click("Include chat history");
  const preview = await p.locator(".vd-log pre").last().innerText();
  assert.match(preview, /My own words/);
  assert.doesNotMatch(preview, /claude-test|Assisted by/);
  assert.doesNotMatch(preview, /Me:|Vibe:|Conversation excerpt/);
  await badge.click();
  const details = p.getByRole("dialog", { name: "Post metadata" });
  const excerpt = await details.innerText();
  assert.match(excerpt, /Me: Say yes/);
  assert.match(excerpt, /Vibe: Count me in/);
  assert.doesNotMatch(excerpt, /example.com|Attached context/);
  await details.getByLabel("Close metadata").click();
  assert.doesNotMatch(
    preview,
    /example|close the app|invitation|Attached context|claude-test-1/,
  );
  await click("Replace current draft");
  await click("Continue in editor");
  assert.doesNotMatch(await editor.inputValue(), /My own words/);
  assert.match(await editor.inputValue(), /A walk sounds great/);
  assert.equal(await p.evaluate(() => window.requests?.length ?? 0), 0);
  const tab = (name) => p.getByRole("tab", { name, exact: true });
  await tab("Preview").click();
  const previewBadge = p.locator(
    ".composer .preview .preview-byline .ai-badge",
  );
  // The asynchronous Markdown preview can change the byline's position.
  await p.locator(".composer .preview .markdown").first().waitFor();
  await previewBadge.evaluate((el) =>
    el.scrollIntoView({ block: "center", behavior: "instant" }),
  );
  // A pending scroll event dismisses tooltips, even after the badge is visible.
  await p.evaluate(
    () =>
      new Promise((resolve) =>
        requestAnimationFrame(() => requestAnimationFrame(resolve)),
      ),
  );
  // Playwright's locator.hover() may scroll the sheet again after entering
  // the badge. A scroll event dismisses control tips, so move the pointer
  // directly to the already visible badge instead.
  const box = await previewBadge.boundingBox();
  await p.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await p.getByRole("tooltip").filter({ hasText: "claude-test-2" }).waitFor();
  assert.doesNotMatch(
    await p.locator(".composer .preview").innerText(),
    /claude-test-2/,
  );
  const tooltipBox = await p.getByRole("tooltip").boundingBox();
  assert.ok(
    tooltipBox.y + tooltipBox.height < (await previewBadge.boundingBox()).y,
  );
  await tab("Write").click();
  await editor.press("Control+Enter");
  await p.locator(".conversation").waitFor();
  const published = await p.evaluate(() => window.requests[0]);
  assert.ok(published.replyTo);
  assert.doesNotMatch(published.body, /claude-test|Assisted by/);
  assert.doesNotMatch(published.body, /Say yes|Count me in/);
  const chat_history = published.ai[0].chat_history;
  assert.match(chat_history, /Me: Say yes/);
  assert.deepEqual(published.ai, [
    {
      provider: "claude",
      reported: true,
      model: "claude-test-2",
      chat_history,
    },
  ]);
  await p.locator(".conversation .ai-badge").first().hover();
  await p.getByRole("tooltip").filter({ hasText: "claude-test-2" }).waitFor();
  await p.keyboard.press("Escape");
  await p.waitForSelector("dialog.sheet", { state: "detached" });
  await click("New AI chat");
  await click("Draft a post");
  await p.getByText("What would you like to write about?").waitFor();
  await send("Post about walking");
  await p.locator(".vd-choices").getByText("Lake walk at ten?").waitFor();
  assert.equal(await button("Try a playful tone").count(), 1);
  assert.doesNotMatch(await p.getByRole("log").innerText(), /mdt-ui/);
  const badges = p.locator(".vd-choices .ai-badge");
  assert.equal(await badges.count(), 2);
  await badges.first().hover();
  await p
    .getByRole("tooltip")
    .filter({ hasText: "requested model alias" })
    .waitFor();
  await click("Use option 1");
  await click("Continue in editor");
  await editor.waitFor();
  assert.equal(await editor.inputValue(), "A walk sounds great.");
  assert.equal(await p.evaluate(() => window.requests.length), 1);
  console.log(
    "Nested reply, chat privacy, model attribution and standalone post passed",
  );
});
