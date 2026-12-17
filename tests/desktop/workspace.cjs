// Run after pnpm build with playwright-core available on NODE_PATH and ffmpeg on PATH.
const { chromium, webkit } = require("playwright-core");
const assert = require("node:assert/strict");
const path = require("node:path");
async function workspace(scenario, options = {}) {
  const b = process.env.MDT_WEBKIT
    ? await webkit.launch()
    : await chromium.launch({
        args: process.env.MDT_SINGLE_PROCESS
          ? ["--single-process", "--no-zygote"]
          : [],
      });
  try {
    const context = await b.newContext({
      viewport: { width: 1240, height: 800 },
      reducedMotion: "reduce",
      ...options,
    });
    const p = await context.newPage();
    p.setDefaultTimeout(5000);
    const external = [];
    await p.route("**/*", (route) => {
      const url = new URL(route.request().url());
      // WebKit routes object URLs for media through this handler. The browser
      // owns the bytes, and the embedded origin is not a path in dist.
      if (url.protocol === "blob:") return route.continue();
      if (url.origin !== "https://mdt.test") {
        external.push(url.href);
        return route.fulfill({ contentType: "text/html", body: "provider" });
      }
      return route.fulfill({
        path: path.join(
          __dirname,
          "../../dist",
          url.pathname === "/" ? "index.html" : url.pathname,
        ),
      });
    });
    const sample = (mime, ...args) =>
      "data:" +
      mime +
      ";base64," +
      require("node:child_process")
        .execFileSync("ffmpeg", [
          "-v",
          "error",
          "-f",
          "lavfi",
          "-i",
          ...args,
          "pipe:1",
        ])
        .toString("base64");
    const samples = [
      sample(
        "image/png",
        "testsrc=size=96x64",
        "-frames:v",
        "1",
        "-c:v",
        "png",
        "-f",
        "image2pipe",
      ),
      sample("audio/mpeg", "sine=duration=1", "-f", "mp3"),
      sample(
        "video/webm",
        "testsrc2=size=96x64:duration=1",
        "-c:v",
        "libvpx",
        "-f",
        "webm",
      ),
      "data:text/plain;base64,SGVsbG8=",
    ];
    p.on("pageerror", (e) => {
      throw e;
    });
    await p.addInitScript((samples) => {
      if (window.top !== window) return;
      window.isTauri = true;
      let names = [
        "Mira Chen",
        "Eli Brooks",
        "Noa Rivera",
        "Alex Kim",
        "Rae Morgan",
        "Taylor Lane",
      ];
      let author = (i) =>
        ("82ea" + i + "bc9511f390" + i + "a7d").padEnd(64, "0");
      let make = (i, body, age, reply_to = null) => ({
        body,
        id: crypto.randomUUID().replaceAll("-", "").repeat(2),
        metadata: {
          name: names[i],
          author: author(i),
          attachments: [],
          reply_to,
          created_at: Date.now() / 1000 - age * 60,
        },
      });
      let posts = [
        make(
          0,
          "What would a social network feel like if it was designed to help you **close the app**? I keep coming back to a feed with an ending.",
          4,
        ),
        make(
          1,
          "Took the ferry across the bay this morning. Halfway to the city the fog lifted and everyone on deck stopped talking at once.",
          17,
        ),
        make(
          2,
          "# Notes from a quieter internet\n\nWe tried a tiny experiment last week. Six friends, one shared journal, no likes. By Friday we’d made plans to see each other twice.",
          42,
        ),
        make(
          3,
          "Open studio this Sunday. Bring a sketchbook and something you want to finish. I’ll put the kettle on.",
          63,
        ),
        make(
          4,
          "I’d love a place to leave a voice note for the people I miss. Something they can listen to on a walk.",
          134,
        ),
        make(
          0,
          "The best part of our reading group is the walk home together.",
          205,
        ),
      ];
      posts.push(
        make(
          2,
          "Maybe the last thing you see is an invitation to take a walk with someone nearby.",
          3,
          posts[0].id,
        ),
      );
      posts.push(make(0, "I’ll bring the field recorder.", 7, posts.at(-1).id));
      posts[6].metadata.created_at = posts[0].metadata.created_at + 65;
      posts[0].metadata.created_at = posts[6].metadata.created_at + 65;
      posts.push(
        make(
          3,
          "The studio has a spare projector. Has anyone tried projecting live code on the sails of a boat?",
          263,
        ),
      );
      posts.push(
        make(
          1,
          "This week in small tools: a hand-drawn map of the books my friends keep recommending.",
          312,
        ),
      );
      posts.push(make(2, "It takes a village to remember a URL.", 367));
      posts.push(
        make(
          0,
          "My favorite kind of conference is a kitchen with an endless supply of tea.",
          423,
        ),
      );
      posts.push(
        make(
          3,
          "What if the unit of an archive was a question instead of a post?",
          487,
        ),
      );
      posts.push(
        make(
          4,
          "The good parts of the internet are a lot like a neighborhood library.",
          590,
        ),
      );
      posts.push(
        make(
          1,
          "A weird observation about gardens. Every thriving one has at least one broken chair.",
          630,
        ),
      );
      for (let i = 15; i < 100; i++)
        posts.push(
          make(
            i % 5,
            i === 72
              ? "Text in an article. ".repeat(120) + "needleinthehaystack"
              : i === 82
                ? "https://example.com/notes"
                : "Field note " + i + " — " + posts[i % 6].body,
            640 + i * 5,
          ),
        );
      posts[69].metadata.name = "Very long name ".repeat(10);
      posts[77].metadata.attachments = [
        { name: "notes.csv", hash: "sample", mime: "text/csv", size: 742 },
      ];
      posts[88].metadata.name = "Mira Chen";
      let contacts = [0, 2, 3].map((i) => ({
        name: names[i],
        author: author(i),
      }));
      let social = {
        connections: [],
        settings: {
          accounts: {
            bluesky: { handle: "chris.example" },
            x: { handle: "chris" },
          },
          jobs: {},
          x_client_id: "",
        },
        busy: false,
      };
      const stats = {};
      const media = {};
      let initialized = false;
      const files = ["image/png", "audio/mpeg", "video/webm", "text/plain"].map(
        (mime, i) => ({
          mime,
          hash: String(i).repeat(64),
          name: ["Image.png", "Tone.mp3", "Movie.webm", "Hello.txt"][i],
          size: 112,
        }),
      );
      localStorage.setItem("mdt-editor", "markdown");
      window.alertHandlers = {};
      window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
      window.__TAURI_INTERNALS__ = {
        transformCallback: (callback) => callback,
        convertFileSrc: (path) => path,
        invoke: async (cmd, a = {}) => {
          if (!initialized) {
            initialized = true;
            window.previewPosts?.({ posts, make, stats, media });
          }
          if (cmd === "background_config")
            return (
              window.backgroundConfig ?? {
                upload: "default",
                connections: "default",
                sync: "default",
                release_previews: false,
              }
            );
          if (cmd === "save_background_config") {
            window.backgroundConfig = a.config;
            return;
          }
          if (cmd === "plugin:deep-link|get_current")
            return window.testLinks ?? null;
          if (
            cmd === "network_request" &&
            a.request.method === "network_status"
          )
            return {
              config: { url: "https://guest.test" },
              matches: [],
              progress: {},
            };
          if (
            cmd === "network_request" &&
            a.request.method === "verify_circle_identity"
          ) {
            window.circleVerification = a.request;
            window.testVerificationPending = false;
            return { handle: "chris.example", verified: true };
          }
          if (cmd === "network_request" && a.request.method === "seeding") {
            return {
              config: { mode: "auto", network: "unknown" },
              limits: { connections: 4 },
            };
          }
          if (cmd === "draft_exchange") return window.testRelay(a.request);
          if (cmd === "preview_link")
            return {
              title: "Saved preview",
              description: "Sample description",
            };
          if (cmd === "plugin:dialog|open")
            return window.selectedPaths ?? ["0", "1", "2", "3"];
          if (cmd === "plugin:dialog|save") return "saved.txt";
          if (cmd === "transfer_preview")
            return sampleBytes(window.transferSample ?? 0);
          if (cmd === "preview_media") {
            assertScoped(a);
            return sampleBytes(
              files.findIndex((f) => f.hash === a.attachment.hash),
            );
          }
          function sampleBytes(index) {
            return Uint8Array.from(atob(samples[index].split(",")[1]), (c) =>
              c.charCodeAt(0),
            ).buffer;
          }
          function assertScoped({ id, attachment }) {
            if (!media[id + "/" + attachment.hash])
              throw Error("Missing post scope");
          }
          if (cmd === "export_media") {
            assertScoped(a);
            window.saved = a;
            return;
          }
          if (cmd === "attach") {
            if (a.stripMetadata === true && a.path === "0")
              return {
                attachment: { ...files[0], name: "photo.png" },
                path: samples[0],
              };
            if (a.stripMetadata !== false) throw Error("Unsupported copy");
            return { attachment: files[a.path], path: samples[a.path] };
          }
          if (cmd === "conversation")
            return {
              posts: posts.filter(
                (p) =>
                  a.ids.includes(p.id) ||
                  (a.related && a.ids.includes(p.metadata.reply_to)),
              ),
              media: {},
            };
          if (cmd === "plugin:event|listen") {
            window.alertHandlers[a.event] = a.handler;
            return 1;
          }
          if (cmd === "alert_preferences") {
            if (a.preferences) window.alertPreferences = a.preferences;
            return (
              window.alertPreferences ?? {
                replies: "banner",
                likes: "banner",
                quotes: "banner",
                reposts: "banner",
                bookmarks: "banner",
                following_only: false,
                private_banners: false,
                while_focused: false,
                quiet: false,
                start: 1320,
                end: 480,
                paused_until: 0,
              }
            );
          }
          if (cmd === "desktop_alerts") {
            if (a.enabled !== undefined) window.alertsEnabled = a.enabled;
            if (a.test) window.testRequested = true;
            return !!window.alertsEnabled;
          }
          if (cmd === "connect_state")
            return {
              settings: {
                card: null,
                requests: "mutuals",
                automatic: false,
                calls: "mutuals",
                selected: [],
              },
              contacts: [],
              invitations: [],
              pending: 0,
              enabled: true,
              problem: null,
            };
          if (cmd === "activity")
            return [posts.find((p) => p.metadata.reply_to)];
          if (cmd === "reactions")
            return Object.fromEntries(a.ids.map((id) => [id, stats[id] ?? {}]));
          if (cmd === "set_reaction") {
            window.reactionsWritten = (window.reactionsWritten ?? 0) + 1;
            const target = posts.find((p) => p.id === a.id);
            const row = (stats[a.id] ??= {});
            const flag =
              a.kind === "like"
                ? "liked"
                : a.kind === "bookmark"
                  ? "bookmarked"
                  : "reposted";
            row[flag] = a.enabled;
            row[a.kind + "s"] = (row[a.kind + "s"] ?? 0) + (a.enabled ? 1 : -1);
            const body =
              a.kind === "like"
                ? "[Like](mdt://post/" +
                  a.id +
                  "/" +
                  target.metadata.author +
                  "/" +
                  a.id +
                  ")"
                : (a.kind === "bookmark" ? "[Bookmark]" : "[Repost]") +
                  "(mdt://post/" +
                  a.id +
                  ")";
            if (a.enabled) {
              const item = make(5, body, 0);
              posts.unshift(item);
              return [item];
            }
            const [old] = posts.splice(
              posts.findIndex((p) => p.body === body),
              1,
            );
            return [{ metadata: { withdrawal: { root: old.id } } }];
          }
          if (cmd === "publish_chain") {
            let parent = a.parent;
            return a.parts.map((text, i) => {
              const post = make(5, text, 0, parent);
              parent = post.id;
              posts.unshift(post);
              post.metadata.attachments = a.attachments[i];
              if (!i && a.ai) post.metadata.ai = a.ai;
              return post;
            });
          }
          if (cmd === "network_request" && a.request.method === "circles")
            return window.testCircles ?? [];
          if (cmd === "network_request")
            return {
              setup: { completed: true, imports: "complete" },
              social,
              network: {
                busy: false,
                config: { enabled: true },
                progress: { status: "connected" },
              },
            };
          if (cmd === "public_profile") {
            const authored = posts.filter(
              (p) => p.metadata.author === a.author && !p.metadata.reply_to,
            );
            return {
              id: null,
              name: authored[0]?.metadata.name ?? null,
              bio: "",
              now: "",
              url: "",
              theme: "dusk",
              interests: [],
              featured: [],
              following: null,
              posts: authored,
              next: null,
            };
          }
          if (cmd === "profile_connections")
            return {
              following: a.author === author(5) ? contacts : null,
              followers: [],
              mutuals: a.author === author(5) ? [] : null,
              follows_you: null,
            };
          if (cmd === "question_page")
            return { items: [], total: 0, next: null };
          if (cmd === "directory") {
            const people = new Map(),
              tags = new Map();
            for (const p of posts) {
              if (
                !people.has(p.metadata.author) &&
                p.metadata.author !== author(5)
              )
                people.set(p.metadata.author, p.metadata.name);
              for (const tag of p.body.match(/#[a-z0-9.-]+\/o\/[a-z0-9-]+/g) ??
                [])
                tags.set(tag.slice(1), (tags.get(tag.slice(1)) || 0) + 1);
            }
            return {
              people: [...people],
              tags: [...tags].sort((a, b) => b[1] - a[1]),
            };
          }
          if (cmd === "tag_invite")
            return (
              "mdt-tag-v1:chris.example/o/" +
              a.slug +
              ":" +
              author(5) +
              ":" +
              a.recipient +
              ":sample"
            );
          if (cmd === "verify_tag_invite") {
            if (a.token.split(":")[3] !== author(5))
              throw new Error("Wrong identity");
            return a.token.split(":")[1];
          }
          if (cmd === "tag_activity")
            return posts.filter((p) =>
              a.invites.some((t) => p.body.includes("#" + t.split(":")[1])),
            );
          if (cmd === "vibe_excerpts") {
            return Object.fromEntries(
              posts
                .filter((post) => a.ids.includes(post.id))
                .map((post) => [
                  post.id,
                  { author: post.metadata.name, text: post.body },
                ]),
            );
          }
          if (cmd === "snapshot") {
            const current = a.following
              ? posts.filter((pt) =>
                  contacts.some((c) => c.author === pt.metadata.author),
                )
              : posts;
            const all = current.filter(
              (p) =>
                (!a.author || a.author === p.metadata.author) &&
                (!a.tag || p.body.includes("#" + a.tag)),
            );
            const start = a.cursor
              ? all.findIndex((p) => p.id === a.cursor.id) + 1
              : 0;
            const page = all.slice(start, start + 34);
            return {
              author: author(5),
              name: names[5],
              mobile: false,
              circles: window.testCircles ?? [],
              circle_identity: window.testDisconnected
                ? null
                : {
                    handle: "chris.example",
                    verified: !window.testVerificationPending,
                  },
              draft: "",
              contacts,
              media,
              deliveries: [],
              feed: {
                posts: page,
                next: start + 34 < all.length ? { id: page.at(-1).id } : null,
              },
            };
          }
          if (cmd === "social_snapshot") return social;
          if (cmd === "delivery_preview") {
            let text = a.body.replaceAll("**", "");
            return {
              platform: a.platform,
              limit: 300,
              count: text.length,
              text,
              issues:
                text.length > 300
                  ? ["Shorten by " + (text.length - 300) + " characters"]
                  : [],
            };
          }
          if (cmd === "deliver_post") return [{ status: "sent" }];
          if (cmd === "social_outbox") return window.outbox || [];
          if (cmd === "publish") {
            (window.requests ??= []).push(a);
            if (window.fail) {
              window.fail = false;
              throw Error("Device storage full");
            }
            if (a.destinations.length)
              window.outbox = a.destinations.map((platform) => ({
                platform,
                status: "sent",
              }));
            const audience = a.circleId
              ? `<!-- mdt.audience ${JSON.stringify({ id: a.circleId })} -->\n\n`
              : "";
            let post = make(5, audience + a.body, 0, a.replyTo);
            post.metadata.attachments = a.attachments;
            for (const file of a.attachments)
              media[post.id + "/" + file.hash] = "post:" + post.id;
            if (a.ai) post.metadata.ai = a.ai;
            for (const file of a.attachments)
              post.body +=
                "\n\n" +
                (file.mime.startsWith("image/") ? "!" : "") +
                "[" +
                file.name +
                "](media/" +
                file.hash +
                ")\n";
            window.outbox?.forEach((d) => (d.post_id = post.id));
            posts.unshift(post);
            return { post, unresolved_mentions: [] };
          }
          if (cmd === "peer_ticket") return "demo";
          return [];
        },
      };
    }, samples);
    if (scenario) return await scenario(b, p);
    await p.goto("https://mdt.test/");
    const key = (k) => p.keyboard.press(k),
      first = (s) => p.locator(s).first(),
      click = (s) => first(s).click();
    const editor = first(".composer textarea");
    async function closeSheet() {
      await key("Escape");
      await p.waitForSelector("dialog.sheet", { state: "detached" });
    }
    await first(".feed>.post").waitFor();
    await key("/");
    await first(".find input").fill("needleinthehaystack");
    await click(".next-page");
    await p.waitForSelector(".find input:focus");
    await click(".next-page");
    await p.waitForSelector(".find input:focus");
    await first("mark").waitFor();
    await key("Enter");
    await first(".conversation").waitFor();
    await closeSheet();
    await p.waitForSelector(".find input:focus");
    await key("Escape");
    await click("[aria-label=Conversation]");
    const nested = p.locator(".message .inline-reply").nth(1);
    await nested.click();
    await editor.fill("Reply for Noa");
    await key("Escape");
    await nested.click();
    assert.equal(await editor.inputValue(), "Reply for Noa");
    await key("ArrowLeft");
    const offset = await editor.evaluate((el) => el.selectionStart);
    await key("Escape");
    await editor.waitFor({ state: "detached" });
    assert.ok(
      await nested.evaluate((button) => button.closest("dialog").open),
      "Dismissing a reply twice must leave the conversation open",
    );
    await nested.click();
    await editor.waitFor();
    assert.equal(await editor.evaluate((el) => el.selectionStart), offset);
    await p.evaluate(() => (window.fail = true));
    await key("Control+Enter");
    await first(".compose-error").waitFor();
    assert.equal(await editor.inputValue(), "Reply for Noa");
    await key("Control+Enter");
    await first(".conversation").waitFor();
    assert.match(await first(".conversation").innerText(), /Reply for Noa/);
    await closeSheet();
    await key("Meta+k");
    await first(".quick-actions-input").fill("search");
    await key("Enter");
    const field = 'input[aria-label="Search loaded posts"]';
    await p.waitForSelector(field + ":focus");
    await p.keyboard.type("walk");
    assert.equal(await first(field).inputValue(), "walk");
    await key("Escape");
    await key("Meta+k");
    await first(".quick-actions-input").fill("compose");
    await key("Enter");
    await p.waitForSelector(".composer textarea:focus");
    for (let i = 0; i < 2; i++) {
      if (i) await key("c");
      await editor.fill("Same post");
      await key("Control+Enter");
      await p.waitForSelector("dialog.sheet", { state: "detached" });
    }
    const keys = await p.evaluate(() =>
      window.requests.map((r) => r.idempotencyKey),
    );
    assert.equal(keys.length, 4);
    assert.ok(keys.every(Boolean));
    assert.equal(keys[0], keys[1]);
    assert.notEqual(keys[2], keys[3]);
    console.log("Workspace regression checks passed");
    const shot = async (name) => {
      if (process.env.MDT_SHOTS)
        await p.screenshot({
          path: process.env.MDT_SHOTS + "/" + name + ".jpg",
        });
    };
    const waiting = first('[aria-label="Save notes.csv"]');
    assert.equal(await waiting.isDisabled(), true);
    await click('[aria-label="Activity"]');
    await click(".activity-list button");
    await first(".conversation").waitFor();
    await closeSheet();
    const original = await first(".feed>.post").getAttribute("data-post");
    const row = '.feed>.post[data-post="' + original + '"]';
    await click(row + ' [aria-label="Bookmark"]');
    await click(".saved-filter");
    assert.equal(await p.locator(".feed>.post").count(), 1);
    assert.equal(
      await first(".feed>.post").getAttribute("data-post"),
      original,
    );
    assert.deepEqual(
      await p.evaluate(() => [
        window.requests.length,
        window.reactionsWritten ?? 0,
      ]),
      [4, 0],
    );
    assert.deepEqual(
      await p.evaluate(() =>
        JSON.parse(
          localStorage.getItem(
            Object.keys(localStorage).find((k) => k.startsWith("saved:")),
          ),
        ),
      ),
      [original],
    );
    await click(".saved-filter");
    await click(row + ' [aria-label="Like publicly"]');
    await p.waitForSelector(row + ' [aria-label="Unlike"]');
    assert.equal(await first(row + " .like-action").innerText(), "1");
    await first(".reference.like").waitFor();
    assert.equal(await p.evaluate(() => window.reactionsWritten), 1);
    await click(row + ' [aria-label="Unlike"]');
    await p.waitForSelector(".reference.like", { state: "detached" });
    const share = () => click(row + " .repost-action");
    await share();
    await click('.share-options :text-is("Repost publicly")');
    await first(".reference.repost").waitFor();
    await share();
    await click('.share-options :text-is("Undo repost")');
    await p.waitForSelector(".reference.repost", { state: "detached" });
    await share();
    await click('.share-options :text-is("Quote post")');
    await editor.fill("My own take");
    await key("Control+Enter");
    await first(".conversation .reference.quote").waitFor();
    await click(".conversation .reference-text");
    assert.match(await first(".message").innerText(), /Same post/);
    await click('[aria-label="Back to previous post"]');
    await first(".conversation .reference.quote").waitFor();
    assert.match(await first(".message").innerText(), /My own take/);
    await closeSheet();
    await key("c");
    await editor.fill("First post");
    await click(".add-part");
    await first(".thread-part textarea").fill("Second post");
    await click(".add-part");
    await p.locator(".thread-part textarea").last().fill("Third post");
    await key("Control+Enter");
    await first(".conversation").waitFor();
    await first(".conversation .message:nth-child(2)").waitFor();
    assert.match(await first(".conversation").innerText(), /Third post/);
    await p.waitForTimeout(230);
    await shot("thread");
    await closeSheet();
    console.log("Reaction, quote and chain checks passed");
    await key("c");
    await editor.fill("**A day by the lake**");
    await click('.composer-footer :text-is("Attach")');
    await first(".attachment-privacy").waitFor();
    await key("Escape");
    await editor.waitFor();
    await click('.composer-footer :text-is("Attach")');
    await click('.attachment-privacy :text-is("Remove common metadata")');
    await first(".compose-error").waitFor();
    assert.match(await first(".compose-error").innerText(), /Unsupported copy/);
    assert.equal(await p.locator(".composer .gallery").count(), 0);
    await p.evaluate(() => (window.selectedPaths = ["0"]));
    await click('.composer-footer :text-is("Attach")');
    await click('.attachment-privacy :text-is("Remove common metadata")');
    await click('.composer [aria-label="Remove photo.png"]');
    await p.evaluate(() => delete window.selectedPaths);
    await click('.composer-footer :text-is("Attach")');
    await click('.attachment-privacy :text-is("Keep originals")');
    await first(".composer .picture img").waitFor();
    await p.waitForFunction(
      () =>
        document.querySelector(".composer .picture img")?.naturalWidth === 96,
    );
    for (const tag of ["audio", "video"]) {
      await first(".composer " + tag).evaluate((el) => el.play());
      await p.waitForFunction(
        (t) => document.querySelector(".composer " + t)?.currentTime > 0.04,
        tag,
      );
    }
    await click(".composer .picture");
    await first(".viewer[open]").waitFor();
    await key("Escape");
    await editor.waitFor();
    await shot("draftmedia");
    await click(".composer-footer .primary");
    await first(".post .gallery").waitFor();
    assert.equal(
      await p
        .locator(".feed>.post:first-child video,.feed>.post:first-child audio")
        .count(),
      0,
    );
    await click('.feed>.post:first-child :text-is("Show more")');
    for (const name of ["Image.png", "Tone.mp3", "Movie.webm"])
      await first(".feed>.post")
        .getByRole("button", { name: "Preview " + name, exact: true })
        .click();
    await click('[aria-label="Save Hello.txt"]');
    await p.waitForFunction(() => window.saved);
    assert.equal(
      await p.evaluate(() => window.saved.attachment.hash),
      "3".repeat(64),
    );
    assert.equal(await p.locator(".feed>.post:first-child audio").count(), 1);
    assert.equal(await p.locator(".feed>.post:first-child video").count(), 1);
    assert.equal(
      await p.locator(".feed>.post:first-child .picture").count(),
      1,
    );
    assert.ok(!(await first(".feed>.post").innerText()).includes("](media/"));
    await shot("postmedia");
    await click(".post [aria-label=Conversation]");
    await first(".conversation .gallery")
      .getByRole("button", { name: "Preview Tone.mp3" })
      .click();
    await first(".conversation .gallery audio").waitFor();
    await p.setViewportSize({ width: 360, height: 730 });
    await p.waitForTimeout(300);
    await shot("narrowmedia");
    assert.ok(
      await first("dialog.sheet").evaluate(
        (el) => el.scrollWidth <= el.clientWidth,
      ),
    );
    await closeSheet();
    await shot("narrowfeed");
    await key("c");
    await editor.fill("Media on the second post");
    await click(".add-part");
    await click('[aria-label="Attach to post 2"]');
    assert.ok(
      await first(".attachment-privacy").evaluate(
        (el) => el.scrollWidth <= el.clientWidth,
      ),
    );
    await click('.attachment-privacy :text-is("Keep originals")');
    await first(".thread-part .gallery").waitFor();
    await click('.thread-part [aria-label="Remove Tone.mp3"]');
    await click(".composer-footer .primary");
    await p.waitForSelector(".conversation .message:nth-child(2) .asset");
    assert.equal(
      await p.locator(".conversation .message:first-child .asset").count(),
      0,
    );
    assert.equal(
      await p.locator(".conversation .message:nth-child(2) .asset").count(),
      3,
    );
    await closeSheet();
    assert.ok(
      await p.evaluate(
        () => document.documentElement.scrollWidth <= innerWidth,
      ),
    );
    console.log(
      "Image zoom, media playback, file export request and narrow layout passed",
    );
    await p.setViewportSize({ width: 1000, height: 800 });
    await key("c");
    await click('.rich-tools :text-is("Rich text")');
    await click("[aria-label=Bold]");
    await p.keyboard.type("Listen", { delay: 55 });
    await click(".rich-tools [aria-label=Bold]");
    await key("Enter");
    await p.keyboard.insertText("https://youtu.be/dQw4w9WgXcQ");
    await first(".link-option .link-card").waitFor();
    await click(".link-option input");
    assert.equal(await p.locator(".composer .link-card").count(), 0);
    await click(".link-option input");
    await first("[aria-label='Post layout']").selectOption("poem");
    await click(".composer-footer .primary");
    const top = first(".feed>.post");
    await top.locator(".layout-poem .link-card").waitFor();
    assert.match(await top.innerText(), /Saved preview/);
    assert.match(
      await p.evaluate(() => window.requests.at(-1).body),
      /\*\*Listen\*\*/,
    );
    assert.equal(await p.locator("iframe").count(), 0);
    assert.deepEqual(external, []);
    await click('.link-card :text-is("Load YouTube")');
    assert.equal(
      await top.locator("iframe").getAttribute("src"),
      "https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ",
    );
    await click('.link-card :text-is("Close YouTube")');
    assert.equal(await top.locator("iframe").count(), 0);
    await key("c");
    await first(".bn-editor:focus").waitFor();
    await p.keyboard.type("Opening", { delay: 45 });
    await click('.composer-footer :text-is("Attach")');
    await click('.attachment-privacy :text-is("Keep originals")');
    await click('.rich-tools :text-is("Movie.webm")');
    await p.keyboard.type("Middle", { delay: 45 });
    await click('.rich-tools :text-is("Image.png")');
    await p.keyboard.type("Closing", { delay: 45 });
    await click(".composer-footer .primary");
    await top.getByRole("button", { name: "Preview Movie.webm" }).click();
    await top.locator(".markdown video").waitFor();
    assert.equal(await top.locator(".picture").count(), 0);
    await click('.feed>.post:first-child :text-is("Show more")');
    await top.getByRole("button", { name: "Preview Image.png" }).click();
    await top.locator(".markdown .picture").waitFor();
    assert.match(
      await p.evaluate(() => window.requests.at(-1).body),
      /Opening!.*Movie.webm.*Middle!.*Image.png.*Closing/s,
    );
    for (const [url, label, src] of [
      [
        "https://open.spotify.com/track/4uLU6hMCjMI75M1A2tKUQC?si=abc",
        "Spotify",
        "https://open.spotify.com/embed/track/4uLU6hMCjMI75M1A2tKUQC",
      ],
      [
        "https://x.com/example/status/1234567890?s=20",
        "X post",
        "https://platform.twitter.com/embed/Tweet.html?dnt=true&id=1234567890",
      ],
      [
        "https://vimeo.com/123456789",
        "Vimeo",
        "https://player.vimeo.com/video/123456789?dnt=1",
      ],
      ["https://youtube.com.example.org/watch?v=dQw4w9WgXcQ", null, null],
    ]) {
      await key("c");
      await first(".ProseMirror").waitFor();
      await p.keyboard.insertText(url);
      await click(".composer-footer .primary");
      await top.locator(".link-card").waitFor();
      assert.equal(await p.locator("iframe").count(), 0);
      if (label) {
        await top.getByRole("button", { name: "Load " + label }).click();
        assert.equal(await top.locator("iframe").getAttribute("src"), src);
        await top.getByRole("button", { name: "Close " + label }).click();
      } else assert.equal(await top.locator(".link-card button").count(), 0);
    }
    console.log(
      "Rich composer, signed display, link settings and click-to-load passed",
    );
  } finally {
    await b.close();
  }
}
// On macOS, WebKit uses Option+Tab to include buttons in keyboard navigation.
// End scrolls the document instead of moving the caret to the end of a line.
const macWebKit = process.platform === "darwin" && process.env.MDT_WEBKIT;
workspace.keys = {
  nextControl: macWebKit ? "Alt+Tab" : "Tab",
  lineEnd: macWebKit ? "Meta+ArrowRight" : "End",
};
module.exports = workspace;
if (require.main === module) workspace();
