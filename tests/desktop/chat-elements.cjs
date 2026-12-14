const workspace = require("./workspace.cjs");
const assert = require("node:assert/strict");
workspace(async (_, p) => {
  await p.addInitScript(() => {
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText: async (s) => (window.copied = s) },
    });
    const api = window.__TAURI_INTERNALS__,
      invoke = api.invoke;
    api.invoke = async (cmd, args) => {
      if (cmd === "vibe_snapshot")
        return {
          config: { provider: "codex", model: "", include_private: false },
          workspace: { messages: [], code: "", chats: [] },
        };
      if (cmd === "vibe_configure" || cmd === "vibe_save_workspace") return;
      if (cmd === "vibe_cli_chat") {
        const q = args.messages.at(-1).content;
        if (q.startsWith("Give this conversation")) return "Sunday walks";
        args.progress.onmessage("waiting");
        args.progress.onmessage("thinking");
        await new Promise((r) => (window.done = r));
        return q.endsWith("Code")
          ? "Here is an example.\n\n```js\nconsole.log('hello')\n```\n" +
              "\n\nmore ".repeat(48)
          : "Which feels more like you?\n```mdt-ui\n" +
              JSON.stringify({
                suggestions: ["Try a warmer tone"],
                choices: [
                  {
                    title: "An open invitation",
                    text: "lake loop this sunday at 10. i’d love some company.",
                  },
                  {
                    title: "A little experiment",
                    text: "what if the last post in your feed was an invitation to go outside? i’m walking around the lake on sunday at 10. join me?",
                  },
                ],
              }) +
              "\n```";
      }
      return invoke(cmd, args);
    };
  });
  await p.goto("https://mdt.test/");
  const b = (name) => p.getByRole("button", { name, exact: true }),
    input = p.getByLabel("Message to AI");
  await b("New AI chat").click();
  await input.waitFor();
  await input.fill("First line");
  await input.press("Shift+Enter");
  assert.equal(await input.inputValue(), "First line\n");
  await input.fill("invite friends to walk around the lake on sunday at 10");
  await input.press("Enter");
  await p.locator(".vd-task summary").click();
  await p.locator(".vd-task-content").getByText("Preparing context").waitFor();
  await p.evaluate(() => window.done());
  await b("Use option 1").waitFor();
  assert.equal(await b("Copy response").count(), 0);
  await b("Copy draft").last().click();
  assert.match(await p.evaluate(() => window.copied), /last post/);
  await p.setViewportSize({ width: 390, height: 760 });
  await b("Use option 1").click();
  await b("Continue in editor").waitFor();
  await b("Keep chatting").click();
  await input.fill("Code");
  await input.press("Enter");
  await p.locator(".vd-activity").waitFor();
  await p.evaluate(() => window.done());
  await b("Copy code").waitFor();
  await b("Copy code").click();
  assert.equal(await p.evaluate(() => window.copied), "console.log('hello')");
  await b("Jump to latest message").click();
  await b("Jump to latest message").waitFor({ state: "hidden" });
  console.log(
    "Vibe activity, draft options, keyboard input, code copy and scroll checks passed",
  );
}).catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
