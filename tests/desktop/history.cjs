const workspace = require("./workspace.cjs");
const assert = require("node:assert/strict");
workspace(async (_, p) => {
  await p.addInitScript(() => {
    const api = window.__TAURI_INTERNALS__,
      invoke = api.invoke;
    api.invoke = async (cmd, args) => {
      if (cmd === "vibe_snapshot")
        return {
          config: JSON.parse(
            localStorage.settings || '{"provider":"codex","model":""}',
          ),
          codex_models: [
            { slug: "gpt-6.3-astra", efforts: ["medium", "high"] },
            { slug: "other", efforts: ["low"] },
          ],
          workspace: JSON.parse(localStorage.historyTest || "null") || {
            messages: [],
            code: "",
            chats: [
              {
                name: "Lake walk",
                id: "lake",
                code: "",
                updated_at: Date.now(),
                messages: [
                  { role: "user", content: "Look for a shady path" },
                  ...Array.from({ length: 105 }, () => ({
                    role: "assistant",
                    content: "Try the trail by the lake.",
                  })),
                ],
              },
              {
                name: "Feed changes",
                id: "feed",
                code: "",
                messages: [
                  { role: "user", content: "Reduce repetition in Morning" },
                ],
              },
            ],
          },
        };
      if (cmd === "vibe_models") return ["local-llama"];
      if (cmd === "vibe_configure") {
        localStorage.settings = JSON.stringify(args.config);
        return;
      }
      if (cmd === "vibe_save_workspace") {
        localStorage.historyTest = JSON.stringify(args.workspace);
        return;
      }
      return invoke(cmd, args);
    };
  });
  const btn = (name) => p.getByRole("button", { name, exact: true });
  await p.goto("https://mdt.test/");
  await btn("Open Feed changes").click();
  const picker = p.locator(".vd-provider");
  const search = p.getByRole("combobox", {
    name: "Search models and reasoning",
  });
  const option = (name) => p.getByRole("option", { name, exact: true });
  const draft = p.getByLabel("Message to AI");
  await draft.fill("My unsent message");
  const layout = p.getByLabel("Chat layout");
  const checkLayout = async (width, docked) => {
    await p.setViewportSize({ width, height: 800 });
    await p.waitForFunction(
      (expected) => {
        const feed = document.querySelector("main").getBoundingClientRect();
        const chat = document
          .querySelector(".vd-panel")
          .getBoundingClientRect();
        return feed.right <= chat.left === expected && chat.right <= innerWidth;
      },
      docked,
      { timeout: 3000 },
    );
  };
  assert.equal(await layout.inputValue(), "auto");
  await checkLayout(1120, true);
  await checkLayout(1119, false);
  await layout.selectOption("dock");
  await checkLayout(1000, true);
  await checkLayout(999, false);
  await checkLayout(1050, true);
  await layout.selectOption("float");
  await checkLayout(1240, false);
  assert.equal(await draft.inputValue(), "My unsent message");
  await picker.click();
  await search.waitFor();
  if (process.env.MDT_SHOTS)
    await p.screenshot({ path: process.env.MDT_SHOTS + "/one.png" });
  await search.fill("astra");
  assert.equal(await option("Codex · other · Low").count(), 0);
  await option("Codex · gpt-6.3-astra · High").click();
  await p.waitForFunction(
    () => JSON.parse(localStorage.settings || "{}").reasoning_effort === "high",
  );
  await picker.click();
  await search.fill("other");
  assert.equal(await option("Codex · other · High").count(), 0);
  await search.press("Escape");
  await search.waitFor({ state: "hidden" });
  await picker.click();
  await search.fill("claude custom-model-v1");
  await option("Claude · custom-model-v1 · Medium").click();
  await p.waitForFunction(
    () => JSON.parse(localStorage.settings).provider === "claude",
  );
  await picker.click();
  await btn("Find local models").click();
  await option("Local · local-llama").click();
  await p.waitForFunction(
    () => JSON.parse(localStorage.settings).provider === "local",
  );
  assert.equal(
    await p.evaluate(() => JSON.parse(localStorage.settings).reasoning_effort),
    "",
  );
  await picker.click();
  await search.fill("astra codex medium");
  await option("Codex · gpt-6.3-astra · Medium").waitFor();
  await search.press("Enter");
  await p.waitForFunction(
    () => JSON.parse(localStorage.settings).provider === "codex",
  );
  assert.equal(await draft.inputValue(), "My unsent message");
  assert.equal(await p.locator(".vibe-settings").count(), 0);
  assert.match(
    await p.locator(".vd-provider").innerText(),
    /gpt-6.3-astra.*medium/is,
  );
  await btn("Chat history").click();
  await p.getByLabel("Search chat history").fill("shady");
  await btn("Archive Lake walk").click();
  await p.waitForFunction(
    () => JSON.parse(localStorage.historyTest || "null")?.chats[0]?.archived,
  );
  assert.equal(
    await p.evaluate(
      () => JSON.parse(localStorage.historyTest).chats[0].messages.length,
    ),
    106,
  );
  await p.reload();
  await btn("Open Feed changes").click();
  assert.equal(await layout.inputValue(), "float");
  await checkLayout(1240, false);
  await layout.selectOption("auto");
  await checkLayout(1240, true);
  assert.equal(await btn("Open Lake walk").count(), 0);
  assert.match(
    await p.locator(".vd-provider").innerText(),
    /gpt-6.3-astra.*medium/is,
  );
  await btn("Chat history").click();
  assert.ok(
    (await p.locator(".vd-history-row strong").first().boundingBox()).width >
      100,
  );
  if (process.env.MDT_SHOTS)
    await p
      .locator(".vd-panel")
      .screenshot({ path: process.env.MDT_SHOTS + "/history.png" });
  await p.locator(".vd-filters button").last().click();
  await btn("Restore Lake walk").click();
  await btn("Open Lake walk").click();
  assert.match(await p.locator(".vd-log").innerText(), /shady path/);
  console.log("Reasoning, history search, archive, restore and restart passed");
});
