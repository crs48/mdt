// Run with the same Playwright setup as morning.cjs. No provider or network required.
const workspace = require("./workspace.cjs");
const assert = require("node:assert/strict");
workspace(async (_, page) => {
  await page.addInitScript(() => {
    const api = window.__TAURI_INTERNALS__,
      invoke = api.invoke;
    const plan = '[1,"following",1000,[["take",20]]]';
    window.calls = [];
    api.invoke = async (cmd, args) => {
      if (cmd === "vibe_snapshot")
        return {
          config: { provider: sessionStorage.provider, cli_path: "/test" },
          workspace: {
            messages: [{ role: "user", content: "private history" }],
          },
        };
      if (cmd === "morning_recipe")
        return { plan, previous: null, revision: "one" };
      if (cmd === "morning_chat") {
        window.calls.push(args);
        const prompt = args.messages.at(-1).content;
        if (prompt.startsWith("Describe")) return "Groups of twenty.";
        if (prompt.endsWith("wait"))
          await new Promise((resolve) => (window.release = resolve));
        const n = prompt.endsWith("invalid")
          ? 0
          : prompt.endsWith("again")
            ? 5
            : 10;
        return (
          "Here is your update.\n```mdt-feed\n" +
          plan.replace("20", n) +
          "\n```"
        );
      }
      if (cmd === "vibe_cancel") {
        window.cancelled = args.id;
        return;
      }
      if (cmd === "morning_compare") {
        const n = JSON.parse(args.plan)[3][0][1];
        if (!n) throw Error("Invalid group size");
        const current = Array.from({ length: 20 }, (_, i) => ({
          id: String(i),
          group: 0,
          score: 0,
          reasons: [],
        }));
        return {
          current,
          proposed: current.slice(0, n),
          titles: { 0: "private post" },
          evaluated: 20,
        };
      }
      if (cmd === "morning_apply") {
        window.applied = args;
        return;
      }
      if (cmd === "morning_status")
        return { generation: "g", removed: [], first: [] };
      const data = await invoke(cmd, args);
      if (cmd === "snapshot" && args.morning)
        data.morning = { first: [], entries: [], generation: "g", updated: 1 };
      return data;
    };
  });
  for (const provider of ["claude", "codex"]) {
    await page.goto("https://mdt.test/");
    await page.evaluate((p) => (sessionStorage.provider = p), provider);
    const btn = (name) => page.getByRole("button", { name, exact: true });
    await page.getByText("Morning", { exact: true }).first().click();
    await btn("Customize").click();
    await btn("Summarize rules").waitFor();
    assert.deepEqual(await page.evaluate(() => window.calls), []);
    await btn("Summarize rules").click();
    await page.getByText("Groups of twenty.").waitFor();
    const field = page.getByLabel("Ask about Morning");
    const send = async (text) => {
      await field.fill(text);
      await btn("Send message").click();
    };
    await send("invalid");
    await page.getByText(/Invalid group size/).waitFor();
    assert(await btn("Apply changes").isDisabled());
    await send("ten");
    await page.getByText(/10 left the first group/).waitFor();
    await send("again");
    await page.getByText(/15 left the first group/).waitFor();
    const calls = await page.evaluate(() => window.calls);
    assert(!JSON.stringify(calls).includes("private"));
    assert.match(calls.at(-1).messages.at(-1).content, /"take",\s*10/);
    assert.match(calls.at(-1).messages.at(-1).content, /"reciprocal"/);
    assert.equal(calls.at(-1).messages.length, 3);
    await send("wait");
    await page.waitForFunction(() => !!window.release);
    await btn("Rules").click();
    await btn("Increase take").click();
    await page.evaluate(() => window.release());
    await page.getByText(/14 left the first group/).waitFor();
    assert(await page.evaluate(() => !!window.cancelled));
    assert.equal(await page.evaluate(() => window.applied), undefined);
    await page.setViewportSize({ width: 390, height: 844 });
    await btn("Preview").click();
    await btn("Changes").click();
    assert(
      await page
        .locator(".morning-editor")
        .evaluate((el) => el.scrollWidth <= el.clientWidth),
    );
    await btn("Edit").click();
    await btn("Close").click();
    await btn("Keep editing").click();
    await btn("Apply changes").click();
    assert.equal(
      JSON.parse(await page.evaluate(() => window.applied.plan))[3][0][1],
      6,
    );
    await page.setViewportSize({ width: 1240, height: 800 });
    console.log(provider, "editor checks passed");
  }
}).catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
