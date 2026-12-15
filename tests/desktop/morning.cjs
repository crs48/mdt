// Run after pnpm build with the same Playwright setup as workspace.cjs.
const workspace = require("./workspace.cjs");
const assert = require("node:assert/strict");
workspace(async (_, page) => {
  await page.addInitScript(() => {
    const native = window.__TAURI_INTERNALS__;
    const invoke = native.invoke;
    let plan = '[1,"following",1000,[["take",20]]]';
    let previous = null;
    let revision = 1;
    const entry = (id) => ({ id, group: 0, score: 2, reasons: ["Music +2"] });
    native.invoke = async (cmd, args) => {
      if (cmd === "vibe_snapshot")
        return {
          config: {
            provider: "codex",
            model: "",
            tools: false,
            cli_path: "",
            endpoint: "",
          },
          workspace: { messages: [], code: "" },
          instructions: "",
        };
      if (cmd === "vibe_configure" || cmd === "vibe_save_workspace") return;
      if (cmd === "vibe_cli_chat") {
        window.feedRequest = args.messages.at(-1).content;
        return '```mdt-feed\n[1,"following",1000,[["boost","reciprocal",3],["take",1]]]\n```';
      }
      if (cmd === "morning_recipe") return { plan, previous, revision };
      if (cmd === "morning_preview") {
        const snap = await invoke("snapshot", {});
        const post = snap.feed.posts[0];
        return [
          { proposed: [entry(post.id)], current: [], evaluated: 2 },
          [post],
        ];
      }
      if (cmd === "morning_compare") {
        const size = JSON.parse(args.plan)[3].at(-1)[1];
        if (size <= 0) throw Error("Step 1: expected a positive limit");
        return {
          evaluated: 2,
          current: [entry("a"), entry("b")],
          proposed: [entry("a"), entry("b")].slice(0, size),
          titles: { a: "Music", b: "Garden" },
        };
      }
      if (cmd === "morning_apply") {
        previous = plan;
        plan = args.plan;
        revision++;
        window.appliedMorning = plan;
        return { plan, previous, revision };
      }
      if (cmd === "morning_status")
        return { generation: "next", first: ["new"], removed: [] };
      const value = await invoke(cmd, args);
      if (cmd === "snapshot" && args.morning) {
        value.feed.posts = value.feed.posts.slice(
          0,
          JSON.parse(plan)[3].at(-1)[1],
        );
        value.morning = {
          first: value.feed.posts.map((p) => p.id),
          entries: value.feed.posts.map((p) => entry(p.id)),
          generation: "initial",
          updated: 1,
        };
      }
      return value;
    };
  });
  await page.goto("https://mdt.test/");
  await page.getByText("Morning", { exact: true }).first().click();
  await page.getByText("Why this post?").first().click();
  await page
    .getByText(/Music \+2/)
    .first()
    .waitFor();
  const customize = page.getByRole("button", {
    name: "Customize",
    exact: true,
  });
  await customize.click();
  await page.getByRole("button", { name: "Code", exact: true }).click();
  const input = page.getByLabel("Morning feed plan");
  await input.fill('[1,"following",1000,[["take",0]]]');
  await page.getByText(/positive limit/).waitFor();
  const apply = page.getByRole("button", { name: "Apply changes" });
  assert(await apply.isDisabled());
  await input.fill('[1,"following",1000,[["take",1]]]');
  await page.getByText(/1 left the first group/).waitFor();
  assert.equal(await page.evaluate(() => window.appliedMorning), undefined);
  await apply.click();
  await page.waitForFunction(
    () => document.querySelectorAll(".feed>.post").length === 1,
  );
  await customize.click();
  await page.getByRole("button", { name: "Preview undo" }).click();
  await apply.click();
  await page.waitForFunction(
    () => document.querySelectorAll(".feed>.post").length > 1,
  );
  await customize.click();
  await page.getByRole("button", { name: "Edit in Vibe" }).click();
  const chat = page.getByLabel("Message to AI");
  await chat.fill(
    "Show one at a time and prioritize people I’ve traded replies with",
  );
  await chat.press("Control+Enter");
  await page.getByText("Morning preview", { exact: true }).waitFor();
  assert.equal(await page.locator(".feed>.post").count(), 1);
  await page.getByRole("button", { name: "Review & apply" }).click();
  await page.getByText(/1 left the first group/).waitFor();
  await page
    .getByText(/People you’ve exchanged replies with \(\+3\)/)
    .first()
    .waitFor();
  assert.match(
    await page.evaluate(() => window.feedRequest),
    /Show one at a time/,
  );
  assert.equal(
    JSON.parse(await page.evaluate(() => window.appliedMorning))[3][0][1],
    20,
  );
  await apply.click();
  await page.waitForFunction(
    () => document.querySelectorAll(".feed>.post").length === 1,
  );
  assert.deepEqual(
    JSON.parse(await page.evaluate(() => window.appliedMorning))[3][0],
    ["boost", "reciprocal", 3],
  );
  await page.getByText("All posts", { exact: true }).first().click();
  await page.waitForFunction(() => !document.querySelector(".morning-bar"));
  console.log("Morning preview, apply, undo, and return to chronology passed");
}).catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
