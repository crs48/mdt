// Run against the built client with the same dependencies as workspace.cjs.
const assert = require("node:assert/strict");
const workspace = require("./workspace.cjs");

workspace(
  async (_, page) => {
    await page.goto("https://mdt.test/");
    await page.locator(".section-transfers").waitFor();
    await page.evaluate(() => {
      const invoke = window.__TAURI_INTERNALS__.invoke;
      const bytes = { uploaded_bytes: 2048, downloaded_bytes: 1024 };
      const peer = "Peer 00000001";
      const row = {
        peer,
        age_ms: 0,
        elapsed_ms: 1000,
        bytes: 1024,
        total_bytes: null,
        content: null,
      };
      window.stats = {
        traffic: {
          ...bytes,
          ratio: 2,
          selection_ratio_milli: 1015,
          checkpoint_error: null,
        },
        activity: {
          ...bytes,
          uptime_ms: 301000,
          active_peers: 1,
          history: [
            ...Array(299).fill({ uploaded_bytes: 0, downloaded_bytes: 0 }),
            bytes,
          ],
          transfers: [
            {
              ...row,
              id: 3,
              kind: "media",
              direction: "upload",
              state: "active",
              total_bytes: 2048,
              content: {
                author: "@noa",
                filename: "shore-" + "x".repeat(175) + ".png",
                mime: "image/png",
                excerpt: "A walk by the water.",
                count: 1,
              },
            },
            {
              ...row,
              id: 2,
              kind: "posts",
              direction: "download",
              state: "complete",
              content: {
                author: "Mira Chen",
                filename: null,
                mime: null,
                excerpt:
                  'Photo notes <img src="https://example.invalid/pixel">',
                count: 1,
              },
            },
            {
              ...row,
              id: 1,
              kind: "proofs",
              direction: "upload",
              state: "interrupted",
              peer: "Peer 00000002",
            },
          ],
        },
        seeding: {
          config: { mode: "auto", network: "unknown" },
          mobile: false,
          power: "battery",
          paused_reason: null,
          limits: {
            connections: 2,
            bytes_per_minute: 1048576,
            burst_bytes: 8388608,
            session_bytes: 8388608,
            requests_per_minute: 60,
          },
          remaining_burst_bytes: 4194304,
        },
      };
      window.polls = [];
      window.previews = [];
      window.__TAURI_INTERNALS__.invoke = async (cmd, args) => {
        if (cmd === "transfer_preview") {
          window.previews.push(args);
          if (window.expired) return new ArrayBuffer(0);
          return invoke(cmd, args);
        }
        if (cmd !== "transfer_snapshot") return invoke(cmd, args);
        window.polls.push(args.includeSaved);
        if (window.failed) throw Error("test disconnect");
        if (window.local)
          return args.includeSaved
            ? { traffic: window.stats.traffic, activity: null, seeding: null }
            : null;
        return structuredClone(window.stats);
      };
    });
    const click = (text) => page.getByText(text, { exact: true }).click();
    const rows = page.locator(".transfer-log tbody tr");
    const rate = page.locator(".transfer-metrics dd").first();
    const pollCount = () => page.evaluate(() => window.polls.length);
    async function expectNoPolling() {
      const count = await pollCount();
      await page.waitForTimeout(1200);
      assert.equal(await pollCount(), count);
    }
    await page.locator(".section-transfers").click();
    await page.locator(".transfer-log").waitFor();
    assert.deepEqual(
      await page
        .locator(".transfer-metrics dd:first-of-type")
        .allTextContents(),
      ["2 KiB/s", "1 KiB/s", "2.00×", "1"],
    );
    assert.equal(
      await page.getByRole("progressbar").getAttribute("value"),
      "50",
    );
    await page.getByLabel("About downloads").focus();
    await page.keyboard.press(workspace.keys.nextControl);
    const tip = page.getByRole("tooltip");
    assert.match(await tip.innerText(), /download at any ratio/);
    assert.ok(await tip.evaluate((el) => el.scrollWidth <= el.clientWidth));
    await page.keyboard.press("Escape");
    await tip.waitFor({ state: "hidden" });
    const content = rows.locator(".transfer-item");
    const previews = () => page.evaluate(() => window.previews);
    const closeTip = async () => {
      await page.keyboard.press("Escape");
      await tip.waitFor({ state: "hidden" });
      // Moving keyboard focus can scroll the next row under a parked pointer.
      await page.mouse.move(2, 2);
    };
    const fits = (locator) =>
      locator.evaluate((el) => el.scrollWidth <= el.clientWidth);
    assert.deepEqual(await previews(), []);
    assert.match(await content.first().innerText(), /@noa/);
    assert.match(await content.first().innerText(), /shore-.*\.png/);
    assert.ok(await fits(page.locator(".transfer-scroll")));
    await content.first().hover();
    await tip.locator("img").waitFor();
    assert.equal(
      await tip.locator("img").evaluate((el) => el.naturalWidth),
      96,
    );
    assert.match(await tip.innerText(), /A walk by the water/);
    assert.ok(await fits(tip));
    assert.deepEqual(await previews(), [{ id: 3 }]);
    await closeTip();
    // Reach a post by keyboard. Text in the excerpt cannot create markup.
    await rows.first().locator(".transfer-peer button").focus();
    await page.keyboard.press(workspace.keys.nextControl);
    await tip.getByText(/Photo notes/).waitFor();
    assert.equal(await tip.locator("img").count(), 0);
    assert.match(await tip.innerText(), /Mira Chen/);
    await closeTip();
    assert.deepEqual(await previews(), [{ id: 3 }]);
    const chart = page.getByRole("slider");
    assert.equal(await chart.getAttribute("max"), "59");
    await click("5 min");
    assert.equal(await chart.getAttribute("max"), "299");
    await chart.press("ArrowLeft");
    assert.match(
      await chart.getAttribute("aria-valuetext"),
      /1s ago, uploaded 0 B/,
    );
    await chart.press("End");
    assert.match(
      await chart.getAttribute("aria-valuetext"),
      /uploaded 2 KiB, downloaded 1 KiB/,
    );
    await click("Active");
    assert.equal(await rows.count(), 1);
    await page.getByLabel("Filter by Peer 00000001").click();
    await click("All");
    assert.equal(await rows.count(), 2);
    assert.match(
      await page.locator(".peer-filter").innerText(),
      /Recent transfers · 2/,
    );
    await page.getByLabel("Clear peer filter").click();
    await click("Uploads");
    assert.equal(await rows.count(), 2);
    assert.match(await rows.last().innerText(), /Interrupted/);
    await click("Downloads");
    assert.equal(await rows.count(), 1);
    assert.match(await rows.first().innerText(), /Mira Chen/);
    await page.evaluate(() => {
      window.previews = [];
      const row = window.stats.activity.transfers[1];
      row.kind = "media";
      row.state = "active";
      row.content = {
        author: "Mira Chen",
        filename: "sky.webm",
        mime: "video/webm",
        count: 1,
        excerpt: null,
      };
    });
    await content.getByText("sky.webm").waitFor();
    await content.first().hover();
    await tip.getByText(/verifies the download/).waitFor();
    assert.deepEqual(await previews(), []);
    await page.evaluate(() => {
      window.transferSample = 2;
      window.stats.activity.transfers[1].state = "complete";
    });
    await tip.locator("video").waitFor();
    assert.ok(
      await tip.locator("video").evaluate((el) => el.muted && el.paused),
    );
    assert.deepEqual(await previews(), [{ id: 2 }]);
    await closeTip();
    await page.evaluate(() => {
      window.transferSample = 1;
      const row = window.stats.activity.transfers[1];
      row.id = 4;
      row.content.mime = "audio/mpeg";
      row.content.filename = "birds.mp3";
    });
    await content.getByText("birds.mp3").waitFor();
    await content.first().hover();
    await tip.getByText(/Audio length · 1s/).waitFor();
    assert.ok(await tip.locator("audio").evaluate((el) => el.paused));
    await closeTip();
    await page.evaluate(() => {
      const row = window.stats.activity.transfers[1];
      row.id = 5;
      row.kind = "posts";
      row.content = {
        author: null,
        filename: null,
        mime: null,
        count: 8,
        excerpt: null,
      };
    });
    await content.getByText("8 posts").waitFor();
    assert.doesNotMatch(await content.first().innerText(), /Mira Chen/);
    await click("All");
    await click("Freeze view");
    await page.evaluate(
      () => (window.stats.activity.history.at(-1).uploaded_bytes = 3072),
    );
    await expectNoPolling();
    assert.equal(await rate.textContent(), "2 KiB/s");
    await click("Resume live");
    await rate.filter({ hasText: "3 KiB/s" }).waitFor();
    const hide = (hidden) =>
      page.evaluate((hidden) => {
        Object.defineProperty(document, "hidden", {
          value: hidden,
          configurable: true,
        });
        document.dispatchEvent(new Event("visibilitychange"));
      }, hidden);
    await hide(true);
    await expectNoPolling();
    await page.evaluate(() => (window.failed = true));
    await hide(false);
    await page.getByText("Reconnecting").waitFor();
    assert.equal(await rows.count(), 3);
    await page.evaluate(() => {
      window.failed = false;
      window.stats.traffic.checkpoint_error = "/private/error";
      window.stats.seeding.limits.connections = 0;
      window.stats.seeding.paused_reason = "Connect to Wi-Fi";
    });
    await page.getByText(/couldn’t save your totals/i).waitFor();
    await page.getByText(/Uploads paused.*Connect to Wi-Fi/).waitFor();
    assert.doesNotMatch(
      await page.locator(".transfers").innerText(),
      /Reconnecting|private\/error/,
    );
    await page.setViewportSize({ width: 360, height: 780 });
    assert.ok(
      await page.evaluate(
        () => document.documentElement.scrollWidth <= innerWidth,
      ),
    );
    assert.ok(
      await page
        .locator(".transfer-scroll")
        .evaluate((el) => el.scrollWidth <= el.clientWidth),
    );
    await page.evaluate(() => (window.expired = true));
    await content.first().tap();
    await tip.getByText(/Preview unavailable/).waitFor();
    assert.ok(await fits(tip));
    await closeTip();
    await page.getByLabel("About uploads").tap();
    assert.match(await tip.innerText(), /seeding/);
    assert.ok(
      await tip.evaluate((el) => {
        const bounds = el.getBoundingClientRect();
        return bounds.left >= 0 && bounds.right <= innerWidth;
      }),
    );
    await page.keyboard.press("Escape");
    await page.locator(".section-feed").click();
    await expectNoPolling();
    await page.evaluate(() => {
      window.local = true;
      window.stats.traffic = {
        ...window.stats.traffic,
        ratio: null,
        downloaded_bytes: 0,
        checkpoint_error: null,
      };
      window.polls = [];
    });
    await page.locator(".section-transfers").click();
    await page.getByText("Local mode").waitFor();
    await page.waitForFunction(() => window.polls.length >= 2);
    assert.deepEqual(await page.evaluate(() => window.polls.slice(0, 2)), [
      true,
      false,
    ]);
    await page.getByText("No downloads yet").waitFor();
    assert.equal(await chart.count(), 0);
    await page.evaluate(() => {
      window.local = false;
      const activity = window.stats.activity;
      activity.transfers = [];
      activity.history.fill({ uploaded_bytes: 0, downloaded_bytes: 0 });
      activity.active_peers = 0;
    });
    await page.getByText(/No transfers yet/).waitFor();
    await page.getByText(/No peer traffic/).waitFor();
    console.log(
      "Transfers, content previews, chart, peer filters, polling, recovery and mobile layout passed",
    );
  },
  { locale: "en-US", hasTouch: true },
);
