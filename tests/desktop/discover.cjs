// Run after pnpm build with the same browser setup as workspace.cjs.
const assert = require("node:assert/strict");
const workspace = require("./workspace.cjs");

workspace(async (_, page) => {
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await page.addInitScript(() => {
    const api = window.__TAURI_INTERNALS__;
    const invoke = api.invoke;
    window.provider = {
      provider: "local",
      endpoint: "http://localhost:11434/v1",
      model: "example",
    };
    api.invoke = async (cmd, args) => {
      if (cmd === "vibe_snapshot")
        return {
          config: window.provider,
          workspace: { messages: [], code: "" },
        };
      if (cmd === "vibe_configure") {
        window.provider = args.config;
        return;
      }
      if (cmd === "vibe_save_workspace") {
        window.savedWorkspace = args.workspace;
        return;
      }
      return invoke(cmd, args);
    };
  });
  await page.goto("https://mdt.test/");
  await page.locator(".section-discover").waitFor();
  await page.evaluate(() => {
    const original = window.__TAURI_INTERNALS__.invoke;
    window.discoveryCalls = [];
    const sample = (n, name, body, author = n) => ({
      body,
      id: n.toString(16).padStart(64, "0"),
      metadata: {
        name,
        author: author.toString(16).padStart(64, "0"),
        created_at: Math.floor(Date.now() / 1000) - n * 400,
        attachments: [],
        source: null,
      },
    });
    const room = sample(
      12,
      "Suki Park",
      "Our house meetings got shorter when we moved them into the kitchen. Somehow it’s easier to admit you’re annoyed while you’re peeling potatoes.",
    );
    const publicPosts = [
      sample(
        10,
        "Noor Ali",
        "Could anyone lend us a projector on Friday? We’ve got a white wall, speakers and a very long extension cord for a courtyard film night.",
      ),
      room,
      sample(
        13,
        "Otis Lane",
        "Come sing in the tunnel under the tracks on Sunday. No set list. We’ll find the note the tunnel likes and start there.",
      ),
      sample(
        14,
        "Nina Rivera",
        "I can teach you how to repair a bike at the library this weekend.",
      ),
      sample(
        16,
        "Suki Park",
        "We tried a lottery for our spare room this month. Two people finally asked for it. What’s worked at your house?",
        12,
      ),
    ];
    const mine = [
      sample(18, "You", "a private film night"),
      sample(19, "You", "another private film"),
    ];
    const cached = new Set();
    let preferences = null;
    window.__TAURI_INTERNALS__.invoke = async (command, args = {}) => {
      if (
        command.startsWith("discover_") ||
        command.startsWith("community_archive_")
      )
        window.discoveryCalls.push({ command, args });
      switch (command) {
        case "snapshot":
          return {
            ...(await original(command, args)),
            discover_pilot: window.pilot,
          };
        case "discover_origin":
          return "https://tracker.example";
        case "community_archive_start":
          return window.startCommunity;
        case "discover_settings":
          return preferences;
        case "discover_save_settings":
          preferences = args.settings;
          return;
        case "discover_reset":
          preferences = null;
          return;
        case "discover_provider":
          return window.provider;
        case "discover_annotations":
          return {};
        case "discover_save_annotations":
          return;
        case "discover_local":
          return { posts: args.archive ? mine : publicPosts, next: null };
        case "discover_likes":
          return {
            posts: [sample(3, "Saved on X", "a private favorite")],
            next: null,
          };
        case "discover_network":
          return { posts: publicPosts, next: null };
        case "community_archive_page": {
          if (args.refresh && window.failRefresh)
            throw Error("Archive offline");
          const hit = !args.refresh && cached.has(args.query);
          if (!hit && window.missingKey)
            throw Error(
              "Set CA_API_KEY and restart MDT to read Community Archive.",
            );
          if (!args.cursor) cached.add(args.query);
          return {
            posts: args.cursor
              ? [sample(2, "Older sample", "A show last night")]
              : [sample(1, "Live sample", "A band practicing here")],
            next: args.cursor ? null : "older",
            cache: args.cursor ? "unavailable" : hit ? "hit" : "stored",
            fetched_at: Math.floor(Date.now() / 1000) - (hit ? 300 : 0),
          };
        }
        case "community_archive_clear":
          cached.clear();
          return;
        case "discover_draft":
          return { more: ["music"], less: ["promotion"] };
        case "discover_classify":
          return {
            intents: ["ask"],
            topics: ["projector"],
            evidence: { ask: "Could anyone" },
          };
        default:
          return original(command, args);
      }
    };
  });
  const by = (sel) => page.locator(sel);
  const btn = (name) => by(".dc").getByRole("button", { name, exact: true });
  const source = (name) => by(".dc-source select").selectOption(name);
  const shot = async (name) => {
    if (process.env.CAPTURE)
      await page.screenshot({ path: "/tmp/mdt-discover-" + name + ".png" });
  };
  await by(".section-discover").click();
  await by(".dc-post").first().waitFor();
  const calls = (name) =>
    page.evaluate(
      (name) =>
        window.discoveryCalls
          .filter((c) => c.command === name)
          .map((c) => c.args),
      name,
    );
  assert.deepEqual(await calls("community_archive_start"), []);
  await shot("desktop");
  const newChat = page.getByRole("button", { name: "New AI chat" });
  const minimize = page.getByRole("button", { name: "Minimize chat" });
  assert.equal(await by(".section-vibe").count(), 0);
  await newChat.click();
  await page.getByLabel("Message to AI").fill("An unsent thought");
  await by(".vd-panel").getByText("Discover", { exact: true }).waitFor();
  await minimize.click();
  await by(".dc-reason").first().click();
  await btn("Analyze this post").click();
  await by(".dc-inspect")
    .getByText(/Original rules/)
    .waitFor();
  await by(".dc-reason").first().click();
  await by(".dc").getByRole("button", { name: "Tune feed" }).click();
  await btn("Suggest interests").click();
  await by(".dc-block .dc-tags button").first().click();
  await by('[aria-label="Interest"]').fill("housing");
  await by(".dc-add button").first().click();
  await by('[aria-label="Feed instruction"]').fill("More music");
  await btn("Choose model").click();
  await page
    .getByRole("option", { name: "Claude · Default", exact: true })
    .click();
  await by(".dc-block")
    .getByText(/will be sent to Claude/)
    .waitFor();
  assert.equal(
    await by('[aria-label="Feed instruction"]').inputValue(),
    "More music",
  );
  await minimize.click();
  await btn("Preview changes").click();
  await btn("Apply").click();
  await shot("tune");
  await btn("Close preferences").click();
  await btn("People").click();
  await by(".dc-person").first().waitFor();
  assert.equal(await by(".dc-person strong").first().innerText(), "Suki Park");
  await source("archive");
  await by(".dc-post").first().waitFor();
  await by(".dc-reason").first().click();
  assert.equal(await btn("Analyze this post").count(), 0);
  await by(".dc-search input").fill("secret");
  await source("community");
  assert.equal(await by(".dc-search input").inputValue(), "");
  assert.equal(
    await page.evaluate(
      () =>
        window.discoveryCalls.filter(
          (c) => c.command === "community_archive_page",
        ).length,
    ),
    0,
  );
  await by(".dc-search input").fill("public query");
  await btn("Search").click();
  await by(".dc-post").first().waitFor();
  await by(".dc-cache").getByText("Saved on device").waitFor();
  await newChat.click();
  await page.getByLabel("Message to AI").waitFor();
  await shot("archive-dock");
  await page.getByRole("button", { name: "Chat options" }).click();
  await page.getByRole("button", { name: "Rename chat" }).click();
  await page.getByLabel("Chat name").fill("Discover tools");
  await page.getByRole("button", { name: "Save name" }).click();
  await page.waitForFunction(() =>
    window.savedWorkspace?.chats?.some(
      (chat) => chat.name === "Discover tools",
    ),
  );
  const location = JSON.parse(
    await page.evaluate(() => window.savedWorkspace.chats.at(-1).location),
  );
  assert.equal(location.origin.view, "discover");
  assert.deepEqual(location.sample, []);
  assert.doesNotMatch(
    JSON.stringify(await page.evaluate(() => window.savedWorkspace)),
    /private film|public query|band practicing|secret/,
  );
  await minimize.click();
  assert.equal(await by(".dc-search input").inputValue(), "public query");
  await source("network");
  await btn("Load recent").click();
  await by(".dc-post").first().waitFor();
  const sends = await page.evaluate(() =>
    window.discoveryCalls.filter((c) =>
      [
        "discover_network",
        "discover_classify",
        "discover_draft",
        "community_archive_page",
      ].includes(c.command),
    ),
  );
  assert.equal(sends.length, 4);
  assert.doesNotMatch(JSON.stringify(sends), /private|secret|housing/);
  assert.deepEqual(sends[2].args, { query: "public query", cursor: null });
  assert.deepEqual(sends[3].args, {
    text: "",
    cursor: null,
    origin: "https://tracker.example",
  });
  await source("community");
  await by(".dc-search input").fill("public query");
  await btn("Search").click();
  await by(".dc-cache").getByText("From device · 5m ago").waitFor();
  await by(".dc")
    .getByText(/Accessed /)
    .waitFor();
  await btn("Request next page").click();
  await by(".dc-cache")
    .getByText(/Couldn’t save this page/)
    .waitFor();
  assert.equal(await by(".dc-post").count(), 2);

  // Refresh only the submitted query's first page, never the edited input.
  await by(".dc-search input").fill("private draft");
  await page.evaluate(() => (window.failRefresh = true));
  await btn("Refresh from Archive").click();
  await by(".dc")
    .getByRole("alert")
    .filter({ hasText: "Archive offline" })
    .waitFor();
  assert.equal(await by(".dc-post").count(), 2);
  await page.evaluate(() => (window.failRefresh = false));
  await btn("Refresh from Archive").click();
  await by(".dc-cache").getByText("Saved on device").waitFor();
  assert.equal(await by(".dc-post").count(), 1);
  await by(".dc").getByRole("button", { name: "Tune feed" }).click();
  await btn("Clear cache…").click();
  await btn("Cancel").click();
  assert.deepEqual(await calls("community_archive_clear"), []);
  await btn("Clear cache…").click();
  await btn("Clear Community Archive cache").click();
  await by(".dc-panel").getByText("Community Archive cache cleared.").waitFor();
  await by(".dc-panel").getByRole("button", { name: "housing" }).waitFor();
  assert.deepEqual(await calls("community_archive_clear"), [{}]);
  assert.deepEqual(await calls("discover_reset"), []);
  assert.equal(await by(".dc-search input").inputValue(), "");
  assert.equal(await by(".dc-post").count(), 0);
  assert.equal(await btn("Refresh from Archive").count(), 0);
  assert.deepEqual(await calls("community_archive_page"), [
    { query: "public query", cursor: null },
    { query: "public query", cursor: null },
    { query: "public query", cursor: "older" },
    { query: "public query", cursor: null, refresh: true },
    { query: "public query", cursor: null, refresh: true },
  ]);
  await btn("Close preferences").click();
  await btn("Load recent").click();
  await by(".dc-cache").getByText("Saved on device").waitFor();
  assert.deepEqual((await calls("community_archive_page")).at(-1), {
    query: "",
    cursor: null,
  });
  await source("local");
  await by(".dc-post").first().waitFor();
  for (const width of [900, 701, 390, 320]) {
    await page.setViewportSize({ width, height: 844 });
    assert(
      await page.evaluate(
        () => document.documentElement.scrollWidth <= innerWidth,
      ),
      `overflow at ${width}`,
    );
    if (width === 390) await shot("mobile");
  }

  // A cached pilot page remains available without checking a credential.
  await page.setViewportSize({ width: 1240, height: 800 });
  await by(".section-feed").click();
  await page.evaluate(() => {
    window.discoveryCalls = [];
    window.pilot = true;
    window.missingKey = true;
    window.startCommunity = new Promise(
      (resolve) => (window.confirmLaunch = resolve),
    );
  });
  await page.getByRole("button", { name: "Refresh", exact: true }).click();
  await page.waitForFunction(() =>
    window.discoveryCalls.some((c) => c.command === "community_archive_start"),
  );
  assert.deepEqual(await calls("community_archive_page"), []);
  await page.evaluate(() => window.confirmLaunch(true));
  await by(".dc-post").getByText("A band practicing here").waitFor();
  await by(".dc-cache").getByText("From device · 5m ago").waitFor();
  assert.equal(await by(".dc-source select").inputValue(), "community");
  assert.deepEqual(await calls("community_archive_start"), [{}]);
  assert.deepEqual(await calls("community_archive_page"), [
    { query: "", cursor: null },
  ]);
  assert.deepEqual(await calls("discover_likes"), []);

  assert.deepEqual(await calls("community_archive_status"), []);
  await btn("Refresh from Archive").click();
  await by(".dc")
    .getByRole("alert")
    .filter({ hasText: /Set CA_API_KEY/ })
    .waitFor();
  await by(".dc-post").getByText("A band practicing here").waitFor();

  await by(".section-feed").click();
  await page.evaluate(() => {
    window.discoveryCalls = [];
    window.startCommunity = false;
    window.missingKey = false;
  });
  await by(".section-discover").click();
  await by(".dc-post").getByText("a private favorite").waitFor();
  assert.equal(await by(".dc-source select").inputValue(), "likes");
  assert.deepEqual(await calls("community_archive_page"), []);

  await by(".section-feed").click();
  await page.evaluate(() => {
    window.missingKey = true;
    window.startCommunity = new Promise(
      (resolve) => (window.confirmLaunch = resolve),
    );
  });
  await by(".section-discover").click();
  await source("archive");
  await by(".dc-search input").fill("private draft");
  await page.evaluate(() => window.confirmLaunch(true));
  await by(".dc-post").getByText("a private film night").waitFor();
  assert.equal(await by(".dc-source select").inputValue(), "archive");
  assert.equal(await by(".dc-search input").inputValue(), "private draft");
  assert.deepEqual(await calls("community_archive_page"), []);
  assert.deepEqual(errors, []);
  console.log(
    "Discover sources, private scan, provider inputs, local ranking, people, mobile layouts, Community Archive cache and pilot launch passed.",
  );
}).catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
