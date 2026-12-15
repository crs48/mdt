const workspace = require("./workspace.cjs");
const assert = require("node:assert/strict");
workspace(async (_, p) => {
  const errors = [];
  p.on("pageerror", (e) => errors.push(e.message));
  const btn = (name) => p.getByRole("button", { name, exact: true });
  const shot = async (name) => {
    if (process.env.MDT_SHOTS)
      await p.screenshot({ path: process.env.MDT_SHOTS + "/" + name + ".png" });
  };
  await p.addInitScript(() => {
    const native = window.__TAURI_INTERNALS__,
      invoke = native.invoke;
    window.requestsAI = [];
    native.invoke = async (cmd, args) => {
      if (cmd === "vibe_snapshot")
        return {
          config: {
            provider: "claude",
            model: "",
            include_private: false,
            tools: true,
            cli_path: "",
          },
          workspace: JSON.parse(
            localStorage.dock || '{"messages":[],"code":""}',
          ),
        };
      if (cmd === "vibe_configure") return;
      if (cmd === "vibe_save_workspace") {
        localStorage.dock = JSON.stringify(args.workspace);
        return;
      }
      if (cmd === "vibe_cli_chat") {
        window.requestsAI.push(args);
        const text = args.messages.at(-1).content;
        if (text.startsWith("Give this conversation")) {
          if (text.includes('"conversation"'))
            return "A quieter social network";
          return text.includes("ferry")
            ? "Ferry notes"
            : text.includes("weekend")
              ? "Weekend plans"
              : "Designing for connection";
        }
        if (text.includes("first idea"))
          await new Promise((resolve) => (window.done = resolve));
        if (text.includes("ferry ride"))
          return "Halfway across the bay, the fog lifted. For a few seconds, even the people who took this ferry every day forgot to look at their phones.";
        if (text.includes("weekend"))
          return "How about a sketchbook walk and a picnic by the water?";
        return "A feed with an ending gives people a natural moment to **step away**. What would you like them to do next?";
      }
      return invoke(cmd, args);
    };
  });
  await p.goto("https://mdt.test/");
  const post = p.locator(".feed>.post").first();
  await post.focus();
  const field = p.getByLabel("Message to AI");
  const send = async (s) => {
    await field.fill(s);
    await field.press("Control+Enter");
  };
  await btn("New AI chat").click();
  await field.waitFor();
  await shot("start");
  await btn("Remove Mira Chen").click();
  await btn("Remove All posts").click();
  await send(
    "My first idea is a social network that helps people close the app.",
  );
  await p.waitForFunction(() => !!window.done);
  await btn("New AI chat").click();
  await send("Suggest a weekend activity.");
  await p.getByText(/sketchbook walk/).waitFor();
  await p.evaluate(() => window.done());
  await btn("Open My first idea is a").hover();
  await p
    .locator(".vd-peek")
    .getByText(/natural moment/)
    .waitFor();
  await btn("Open My first idea is a").click();
  assert(await field.evaluate((n) => document.activeElement === n));
  const calls = await p.evaluate(() => window.requestsAI);
  assert.equal(calls.length, 2, "No automatic chat naming requests");
  assert(calls.every((c) => !c.library));
  assert(
    !calls
      .find((c) => c.messages.at(-1).content.startsWith("My first"))
      .messages[0].content.includes("Attached"),
  );
  assert(calls.some((c) => c.messages[0].content.includes("Attached context")));
  await btn("Chat options").click();
  await btn("Refresh name with AI").click();
  await btn("Open A quieter social network").waitFor();
  await btn("Chat options").click();
  await btn("Rename chat").click();
  await p.getByLabel("Chat name").fill("Quiet design");
  await btn("Save name").click();
  await btn("Open Quiet design").waitFor();
  await btn("New AI chat").click();
  await send("Can we turn the ferry ride into a small story?");
  await btn("Open Can we turn the ferry").waitFor();
  await p.waitForTimeout(400);
  await shot("chat");
  await btn("Minimize chat").click();
  await p.mouse.move(10, 10);
  await p.waitForTimeout(350);
  await shot("stack");
  await btn("Open Quiet design").hover();
  await p.waitForTimeout(300);
  await shot("hover");
  await btn("Open Quiet design").click();
  await btn("Connections & data").click();
  await shot("settings");
  await btn("Minimize chat").click();
  await p.reload();
  await btn("Open Quiet design").click();
  await p
    .locator(".vd-log")
    .getByText(/natural moment/)
    .waitFor();
  await p.setViewportSize({ width: 390, height: 844 });
  await p.waitForTimeout(400);
  await shot("mobile");
  assert(
    await p
      .locator(".vd-panel")
      .evaluate((el) => el.scrollWidth <= el.clientWidth),
  );
  assert.deepEqual(errors, []);
  console.log(
    "Context, overlapping replies, titles, hover, focus, persistence and mobile checks passed",
  );
}).catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
