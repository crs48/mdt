const workspace = require("./workspace.cjs"),
  assert = require("node:assert/strict");
workspace(async (_, p) => {
  const errors = [];
  p.on("pageerror", (e) => errors.push(e.message));
  await p.addInitScript(() => {
    const api = window.__TAURI_INTERNALS__,
      invoke = api.invoke;
    api.invoke = async (cmd, a) => {
      if (cmd === "vibe_snapshot")
        return {
          config: { provider: "codex", model: "", tools: false },
          workspace: JSON.parse(
            localStorage.savedChats || '{"messages":[],"code":""}',
          ),
        };
      if (cmd === "vibe_save_workspace") {
        localStorage.savedChats = JSON.stringify(a.workspace);
        return;
      }
      if (cmd === "vibe_cli_chat") {
        const prompt = a.messages.at(-1).content;
        (window.prompts ??= []).push(prompt);
        if (prompt.startsWith("Give this"))
          return prompt.includes("replies") ? "Reply list" : "Bay crossing";
        if (prompt.endsWith("Show replies")) {
          await new Promise((r) => (window.release = r));
          return "```mdt-search\nis:reply\n```\nShowing replies.";
        }
        return "```mdt-search\nferry\n```\nHere are posts about the ferry.";
      }
      return invoke(cmd, a);
    };
  });
  const btn = (name) => p.getByRole("button", { name, exact: true }),
    field = p.getByLabel("Message to AI");
  const send = async (q) => {
    await field.fill(q);
    await field.press("Enter");
  };
  const posts = p.locator(".feed>.post");
  await p.goto("https://mdt.test/");
  await posts.first().waitFor();
  const all = await posts.count();
  await btn("New AI chat").waitFor();
  await p.waitForTimeout(500);
  await p.evaluate(() => scrollTo(0, 340));
  await p.waitForTimeout(200);
  await btn("New AI chat").click();
  await send("Show replies");
  await p.waitForFunction(() => !!window.release);
  assert((await posts.count()) < all);
  await btn("New chat").click();
  await send("What did my friends write about the ferry?");
  await p.locator(".live-strip").getByText(/ferry/).waitFor();
  assert.doesNotMatch(
    await p.evaluate(() => window.prompts.at(-1)),
    /Current query:/,
  );
  await p.evaluate(() => window.release());
  await p.waitForTimeout(400);
  assert((await posts.allTextContents()).every((s) => s.includes("ferry")));
  await btn("Open Show replies").hover();
  await p.waitForTimeout(300);
  assert((await p.locator(".live-strip").innerText()).includes("ferry"));
  await btn("Open Show replies").click();
  await p
    .locator(".live-strip")
    .getByText(/is:reply/)
    .waitFor();
  await btn("Close and return to All posts").click();
  await p.waitForTimeout(250);
  assert.equal(await posts.count(), all);
  assert(Math.abs((await p.evaluate(() => scrollY)) - 340) < 5);
  await p.reload();
  await btn("Open What did my friends write").click();
  await p.locator(".live-strip").getByText(/ferry/).waitFor();
  await btn("Minimize chat").click();
  await btn("Return to original context").click();
  assert.equal(await posts.count(), all);
  assert.deepEqual(errors, []);
  console.log(
    "Live filters, delayed response, hover isolation, context restoration and reload passed",
  );
}).catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
