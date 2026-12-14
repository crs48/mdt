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
  await btn("Model settings").click();
  const model = p.getByRole("combobox", { name: "Model", exact: true }),
    effort = p.getByRole("combobox", { name: "Reasoning effort", exact: true });
  const option = (name) => p.getByRole("option", { name, exact: true });
  await model.click();
  await model.fill("astra");
  await option("gpt-6.3-astra").waitFor();
  assert.equal(await option("other").count(), 0);
  await model.press("Enter");
  assert.equal(await model.inputValue(), "gpt-6.3-astra");
  await effort.click();
  await option("High").click();
  await model.fill("other");
  await option("other").click();
  assert.equal(await effort.inputValue(), "");
  await effort.click();
  await option("Low").waitFor();
  assert.equal(await option("High").count(), 0);
  await effort.press("Escape");
  await model.fill("custom-model-v1");
  await model.press("Enter");
  assert.equal(await model.inputValue(), "custom-model-v1");
  await model.fill("astra");
  await option("gpt-6.3-astra").click();
  await effort.click();
  await option("Medium").click();
  await btn("Save settings").click();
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
