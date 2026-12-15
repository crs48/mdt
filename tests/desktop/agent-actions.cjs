const workspace = require("./workspace.cjs");
const assert = require("node:assert/strict");

workspace(async (_, p) => {
  p.setDefaultTimeout(10000);
  await p.addInitScript(() => {
    const native = window.__TAURI_INTERNALS__;
    const invoke = native.invoke;
    window.decisions = [];
    window.turns = [];
    window.pending = [];
    window.modelRequests = [];
    window.createProposal = (id) =>
      window.pending.push({
        id,
        profile_author: "a".repeat(64),
        summary: "Public post",
        expires_at: Date.now() / 1000 + 3600,
        action: {
          kind: "post",
          body: "<b>Review the entire post</b>",
          circle_id: "b".repeat(16),
        },
      });
    native.invoke = async (cmd, a) => {
      if (cmd === "vibe_snapshot")
        return {
          config: {
            provider: location.hash === "#local" ? "local" : "codex",
            model: "test",
            include_private: false,
            tools: true,
          },
          workspace: JSON.parse(
            localStorage.dock || '{"messages":[],"code":""}',
          ),
        };
      if (cmd === "vibe_save_workspace") {
        localStorage.dock = JSON.stringify(a.workspace);
        return;
      }
      if (cmd === "agent_pending") return structuredClone(window.pending);
      if (cmd === "agent_decide") {
        window.decisions.push(a);
        if (window.failDecision) throw Error("Proposal expired.");
        window.pending = window.pending.filter((item) => item.id !== a.id);
        return { id: a.id, approved: a.approve };
      }
      if (cmd === "vibe_cli_chat") {
        const { library, network, proposals, messages } = a;
        window.turns.push({ library, network, proposals, messages });
        if (proposals) window.createProposal("from-vibe");
        return "Done " + window.turns.length;
      }
      if (cmd === "vibe_tools") {
        window.catalogScope = a;
        return [
          {
            name: "catalog_example",
            description: "Test native schema",
            inputSchema: {
              type: "object",
              properties: { count: { type: "integer" } },
              required: ["count"],
              additionalProperties: false,
            },
          },
        ];
      }
      if (cmd === "vibe_tool") {
        window.toolCall = a;
        return { count: 3 };
      }
      if (cmd === "vibe_request") {
        window.modelRequests.push(JSON.parse(a.body));
        const ask = window.modelRequests.length === 1;
        const delta = ask
          ? {
              tool_calls: [
                {
                  index: 0,
                  id: "call1",
                  type: "function",
                  function: {
                    name: "catalog_example",
                    arguments: '{"count":3}',
                  },
                },
              ],
            }
          : { content: "Catalog ready" };
        const chunk = (delta, finish_reason) =>
          "data: " +
          JSON.stringify({
            id: "t",
            model: "test",
            choices: [{ index: 0, delta, finish_reason }],
          }) +
          "\n\n";
        const text =
          chunk(delta, null) +
          chunk({}, ask ? "tool_calls" : "stop") +
          "data: [DONE]\n\n";
        a.channel.onmessage({
          type: "start",
          status: 200,
          content_type: "text/event-stream",
        });
        a.channel.onmessage({
          type: "chunk",
          data: [...new TextEncoder().encode(text)],
        });
        a.channel.onmessage({ type: "end" });
        return;
      }
      return invoke(cmd, a);
    };
  });
  const button = (name) => p.getByRole("button", { name, exact: true });
  const field = p.getByLabel("Message to AI");
  const send = async (prompt) => {
    await field.fill(prompt);
    await field.press("Control+Enter");
  };
  const proposals = p.getByLabel("Allow proposals");
  const network = p.getByLabel("Search tracker");
  await p.goto("https://mdt.test/");
  await button("New AI chat").click();
  await field.waitFor();
  assert.equal(await proposals.count(), 0);
  await send("Help me think");
  await p.getByText("Done 1").waitFor();
  await button("Attach library").click();
  assert(!(await proposals.isChecked()) && !(await network.isChecked()));
  await proposals.check();
  await send("Submit a proposal");
  await button("Review 1 pending action").click();
  await p.locator(".vd-pending-actions summary").click();
  assert.equal(
    await p.locator('[data-field="body"]').innerText(),
    "<b>Review the entire post</b>",
  );
  assert.match(
    await p.locator(".vd-pending-actions").innerText(),
    /Anyone can read/,
  );
  assert.deepEqual(await p.evaluate(() => window.decisions), []);
  await button("Reject").click();
  await p.getByText("Proposal rejected.").waitFor();
  await p.evaluate(() => window.createProposal("external"));
  await button("Refresh pending actions").click();
  await p.locator(".vd-pending-actions summary").click();
  await p.setViewportSize({ width: 390, height: 844 });
  assert(
    await p
      .locator(".vd-pending-actions")
      .evaluate((el) => el.scrollWidth <= el.clientWidth),
  );
  const review = p.locator(".vd-pending-actions");
  const panel = await review.boundingBox();
  const card = await review.locator("details").boundingBox();
  assert(card.width > panel.width * 0.8, "Review cards should fill the panel");
  await button("Publish publicly").click();
  await p.getByText(/Post published locally/).waitFor();
  assert.deepEqual(await p.evaluate(() => window.decisions), [
    { id: "from-vibe", approve: false },
    { id: "external", approve: true },
  ]);
  await button("Pending actions").click();
  await p.setViewportSize({ width: 1240, height: 800 });
  await button("Detach library").click();
  await button("Attach library").click();
  assert(!(await proposals.isChecked()));
  await network.check();
  await send("Search for walks");
  await p.getByText("Done 3").waitFor();
  const turns = await p.evaluate(() => window.turns);
  assert.deepEqual(
    turns.map(({ messages, ...scope }) => scope),
    [
      { library: false, network: false, proposals: false },
      { library: true, network: false, proposals: true },
      { library: true, network: true, proposals: false },
    ],
  );
  assert(!JSON.stringify(turns).includes("Review the entire post"));
  await button("New chat").click();
  await button("Attach library").click();
  assert(!(await proposals.isChecked()) && !(await network.isChecked()));
  await p.evaluate(() => {
    window.createProposal("stale");
    window.failDecision = true;
  });
  await button("Chat options").click();
  await button("Pending actions").click();
  await p.locator(".vd-pending-actions summary").click();
  await button("Reject").click();
  await p
    .locator(".vd-pending-actions [role=alert]")
    .filter({ hasText: /expired/ })
    .waitFor();
  await p.goto("https://mdt.test/#local");
  await p.reload();
  await button("New AI chat").click();
  await button("Attach library").click();
  await proposals.check();
  await network.check();
  await send("Check the catalog");
  await p.getByText("Catalog ready").waitFor();
  const { scope, call, tools } = await p.evaluate(() => ({
    scope: window.catalogScope,
    call: window.toolCall,
    tools: window.modelRequests[0].tools,
  }));
  assert.deepEqual(scope, { proposals: true, network: true });
  assert.deepEqual(call, {
    name: "catalog_example",
    args: { count: 3 },
    ...scope,
  });
  assert.deepEqual(tools.map((t) => t.function.name).sort(), [
    "catalog_example",
    "present_options",
    "set_view",
  ]);
  console.log(
    "Vibe permissions, external proposals, explicit review and native catalog passed",
  );
}).catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
