// Run with the built desktop client and the same dependencies as workspace.cjs.
// Set RECORD=1 to capture the mixed-media interactions.
const workspace = require("./workspace.cjs");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const out = path.resolve(__dirname, "../../output");
const record = !!process.env.RECORD;
const viewport = { width: 1440, height: 944 };
const clip = path.join(__dirname, "media/tide.webm");
fs.mkdirSync(out, { recursive: true });
workspace(
  async (_, p) => {
    await p.addInitScript(
      ({ video, audio }) => {
        window.previewPosts = ({ posts, stats, media, make }) => {
          localStorage.setItem("mdt-reader", "on");
          // Draw a plot locally so the fixture never contacts an image host.
          const art = (thumb = false) => {
            const c = document.createElement("canvas");
            c.width = thumb ? 400 : 1440;
            c.height = thumb ? 250 : 520;
            const ctx = c.getContext("2d");
            ctx.fillStyle = "#080c1b";
            ctx.fillRect(0, 0, c.width, c.height);
            ctx.translate(c.width / 2, c.height / 2);
            if (thumb) ctx.scale(0.43, 0.43);
            ctx.globalCompositeOperation = "lighter";
            for (let i = 0; i < 152; i++) {
              const t = i / 151;
              ctx.strokeStyle = thumb
                ? "hsla(" + (160 + 100 * t) + ",80%,59%,.39)"
                : "hsla(" + (177 + 185 * t) + ",88%,60%,.58)";
              ctx.lineWidth = thumb ? 1.7 : 1.2;
              ctx.beginPath();
              for (let x = -730; x < 731; x += 2) {
                const u = x / 141;
                const y =
                  Math.sin(u + 5 * t) * 165 * Math.cos(u * 0.25) +
                  Math.sin(u * 2 - 5 * t) * 53 +
                  Math.cos(u * 3 + 3 * t) * 18;
                ctx.lineTo(x, y);
              }
              ctx.stroke();
            }
            return c.toDataURL("image/jpeg", 0.92);
          };
          const attach = (p, n, name, mime, data) => {
            const hash = String(n).repeat(64);
            media[p.id + "/" + hash] = data;
            p.metadata.attachments.push({
              hash,
              name,
              mime,
              size: atob(data.split(",")[1]).length,
            });
          };
          const a = make(
            0,
            "Three sine waves, 152 passes. Only the phase changes. #mira.art/o/sketches",
            3,
          );
          attach(a, 1, "Phase study 04.jpg", "image/jpeg", art());
          const link = "https://en.wikipedia.org/wiki/Fourier_series";
          const b = make(
            3,
            "<!--mdt-display:" +
              JSON.stringify({
                cards: [
                  {
                    url: link,
                    title: "Fourier series",
                    description:
                      "Building a periodic signal from a sum of simple waves.",
                    image: art(true),
                  },
                ],
              }) +
              "-->\n\nThe math behind Mira’s sketch, if you want to try it yourself.\n\n" +
              link,
            6,
          );
          const root = make(
            1,
            "What if we used those same curves to animate the water?",
            24,
          );
          const film = make(
            2,
            "First motion test. Watch the reflection as the birds cross the frame.",
            14,
            root.id,
          );
          attach(film, 2, "Tide study.webm", "video/webm", video);
          const reply = make(
            4,
            "Here’s the sound of the water on its own. Try it with headphones.",
            8,
            film.id,
          );
          attach(reply, 3, "Shoreline.webm", "audio/webm", audio);
          const last = make(
            0,
            "The little pause before the last bird leaves is my favorite part.",
            5,
            film.id,
          );
          const rows = [
            a,
            b,
            make(
              4,
              "Does anyone have the source for the wave sketch?",
              9,
              a.id,
            ),
            film,
            root,
            reply,
            last,
          ];
          rows.forEach((p, i) => {
            stats[p.id] = {
              likes: [128, 57, 4, 86, 19, 13, 6][i],
              reposts: [21, 9, 0, 12, 3, 1, 0][i],
              bookmarks: [46, 32, 1, 18, 6, 9, 2][i],
            };
          });
          posts.unshift(...rows);
          const tags = [
            "mira.art/o/sketches",
            "noa.studio/o/motion",
            "rae.fm/o/sound",
            "alex.dev/o/tools",
            "eli.photo/o/walks",
            "mira.art/o/crit",
            "noa.studio/o/film",
            "alex.dev/o/web",
            "rae.fm/o/live",
            "eli.photo/o/prints",
          ];
          posts
            .slice(12, 65)
            .forEach((p, i) => (p.body += " #" + tags[i % tags.length]));
          [
            "Iris Hall",
            "Kai Singh",
            "Jules Park",
            "Sol Diaz",
            "Avery Reed",
          ].forEach((name, i) => {
            const p = posts[17 + i];
            p.metadata.name = name;
            p.metadata.author = String(i + 1).repeat(64);
          });
          localStorage.setItem("mdt-editor", "rich");
        };
      },
      {
        video:
          "data:video/webm;base64," + fs.readFileSync(clip).toString("base64"),
        audio:
          "data:audio/webm;base64," +
          require("node:child_process")
            .execFileSync("ffmpeg", [
              "-loglevel",
              "error",
              "-i",
              clip,
              "-vn",
              "-c:a",
              "copy",
              "-f",
              "webm",
              "pipe:1",
            ])
            .toString("base64"),
      },
    );
    await p.goto("https://mdt.test/");
    const rows = p.locator(".feed>.post");
    const film = p.locator(".reader video");
    const key = (k) => p.keyboard.press(k);
    const wait = (ms) => p.waitForTimeout(record ? ms : 80);
    await rows.first().locator(".picture img").first().waitFor();
    await rows.nth(1).locator(".link-card").waitFor();
    for (let i = 0; i < 3; i++) await key("j");
    await film.waitFor();
    // Media is lazy by default. Load the first frame for this visual check.
    await film.evaluate((v) => v.load());
    await p.evaluate(() => scrollTo(0, 0));
    await p.waitForFunction(
      () => document.querySelector(".reader video")?.readyState >= 2,
    );
    await p.mouse.move(10, 10);
    await p.waitForTimeout(1350);
    await p.screenshot({ path: path.join(out, "MDT-rich.png") });
    assert.equal(
      await p.locator(".reader .message[aria-current=true]").count(),
      1,
    );
    await wait(2200);
    await film.evaluate((v) => v.play());
    if (record) console.log("Playback", Date.now());
    await p.waitForFunction(
      () => document.querySelector(".reader video").currentTime > 0.1,
    );
    await wait(7100);
    await rows.first().locator(".picture").click();
    await p.locator(".viewer[open]").waitFor();
    await wait(2100);
    await key("Escape");
    await wait(500);
    await rows
      .nth(1)
      .locator(".markdown")
      .click({ position: { x: 15, y: 9 } });
    await wait(2200);
    await key("d");
    await wait(1300);
    await key("j");
    await wait(1000);
    await key("j");
    await wait(1600);
    if (record) {
      await p.getByLabel("Browse all tags").click();
      await wait(1500);
      await p.screenshot({ path: path.join(out, "MDT-tags.png") });
      await p
        .getByLabel("Search all tags")
        .pressSequentially("sketch", { delay: 135 });
      await wait(800);
      await key("Enter");
      await wait(1850);
      await p.getByLabel("Browse all people").click();
      await wait(1500);
      await p
        .getByLabel("Search all people")
        .pressSequentially("Noa", { delay: 160 });
      await wait(700);
      await key("Enter");
      await wait(2000);
      console.log("End", Date.now());
      const v = p.video();
      await p.close();
      await v.saveAs(path.join(out, "MDT-rich.webm"));
      return;
    }
    await key("d");
    const first = rows.first();
    await first.locator(".bookmark-action").click();
    assert.equal(await first.locator(".bookmark-action").innerText(), "46");
    assert.equal(await p.evaluate(() => window.reactionsWritten), undefined);
    await first.locator(".repost-action").click();
    await p.getByText("Bookmark publicly", { exact: true }).click();
    await p.locator(".reference.bookmark").first().waitFor();
    await rows.nth(1).locator('.bookmark-action:has-text("47")').waitFor();
    await rows.nth(1).locator(".repost-action").click();
    await p.getByText("Withdraw public bookmark", { exact: true }).click();
    await first.locator('.bookmark-action:has-text("46")').waitFor();
    assert.equal(
      await first.locator(".bookmark-action").getAttribute("aria-pressed"),
      "true",
    );
    await p.getByLabel("Dismiss notification").last().click();
    await p.locator(".notification").waitFor({ state: "hidden" });
    await p.getByLabel("Browse all tags").click();
    const search = p.getByLabel("Search all tags");
    await search.fill("prints");
    await key("Enter");
    await rows
      .first()
      .getByText(/#eli.photo\/o\/prints/)
      .first()
      .waitFor();
    await key("c");
    await p
      .locator(".bn-editor")
      .getByText(/#eli.photo\/o\/prints/)
      .waitFor();
    await p.keyboard.insertText("A new edition");
    await p.locator('.rich-tools :text-is("Markdown")').click();
    assert.equal(
      (await p.locator(".composer textarea").first().inputValue()).trim(),
      "#eli.photo/o/prints A new edition",
    );
    await key("Escape");
    await p.locator("dialog.sheet").waitFor({ state: "detached" });
    await key("Escape");
    await p.getByLabel("Browse all people").click();
    await p.getByLabel("Search all people").fill("Avery");
    await key("Enter");
    const profile = p.locator(".profile-page");
    await profile
      .getByRole("heading", { name: "Avery Reed", exact: true })
      .waitFor();
    await profile.getByRole("button", { name: "Posts", exact: true }).click();
    await profile
      .getByRole("button", { name: "Open in feed with replies" })
      .click();
    await rows
      .first()
      .locator("button.byline")
      .getByText("Avery Reed")
      .waitFor();
    await key("Escape");
    await p.getByLabel("Browse all tags").click();
    await p.getByText("Create a tag or invite someone").click();
    await p.getByLabel("Tag slug").fill("meetups");
    await p.getByText("Add tag", { exact: true }).click();
    await p.getByText(/Activity alerts on/).waitFor();
    await key("Escape");
    await rows.first().locator(".picture").waitFor();
    await p.setViewportSize({ width: 390, height: 844 });
    await p.evaluate(() => window.scrollTo(0, 0));
    await p.waitForTimeout(250);
    await p.screenshot({ path: path.join(out, "MDT-rich-mobile.png") });
    assert.ok(
      await p.evaluate(
        () => document.documentElement.scrollWidth <= innerWidth,
      ),
    );
    console.log(
      "Rich thread, link, video, zoom and public/private bookmark counts passed",
    );
  },
  {
    viewport,
    ...(record ? { recordVideo: { dir: out, size: viewport } } : {}),
  },
);
