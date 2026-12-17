const liveRelay =
  process.env.MDT_LIVE_RELAY === "1" && require("./live-relay.cjs");
const assert = require("node:assert/strict");
const path = require("node:path");
const workspace = require("./workspace.cjs");
async function pair(browser, host, options = {}) {
  const events = [];
  let frozen = false,
    post,
    owner;
  function relay(r) {
    if (liveRelay) return liveRelay.exchange(r);
    if (r.action === "create") owner = r.owner;
    if (r.action === "freeze" && r.owner === owner && r.after === events.length)
      frozen = true;
    if (r.action === "publish" && r.owner === owner && frozen) post = r.post;
    if (!frozen && r.event && !events.includes(r.event)) events.push(r.event);
    return {
      base: "https://guest.test",
      after: r.after,
      events: events.slice(r.after),
      post,
      frozen,
    };
  }
  await host.exposeFunction("testRelay", relay);
  await host.goto("https://mdt.test/");
  await host.evaluate(() => {
    localStorage.setItem("mdt-editor", "rich");
    const invoke = window.__TAURI_INTERNALS__.invoke;
    window.__TAURI_INTERNALS__.invoke = async (cmd, a) => {
      if (cmd === "draft_exchange") return window.testRelay(a.request);
      if (cmd === "publish_chain") window.chain = a;
      return invoke(cmd, a);
    };
    Object.defineProperty(navigator, "clipboard", {
      value: {
        writeText: async (text) => {
          window.copied = text;
        },
      },
    });
  });
  await host.locator(".feed>.post").first().waitFor();
  const guest = await host.context().newPage();
  guest.setDefaultTimeout(8000);
  guest.on("pageerror", (e) => {
    throw e;
  });
  if (liveRelay) return guest;
  await guest.route("**/*", (route) => {
    const url = new URL(route.request().url());
    if (url.origin !== "https://guest.test") return route.abort();
    if (url.pathname === "/v1/drafts")
      return route.fulfill({ json: relay(route.request().postDataJSON()) });
    return route.fulfill({
      path: path.join(
        __dirname,
        "../../dist-web",
        url.pathname === "/" ? "index.html" : url.pathname,
      ),
    });
  });
  return guest;
}
module.exports = pair;
if (require.main === module)
  workspace(async (b, p) => {
    const g = await pair(b, p);
    try {
      await p.keyboard.press("c");
      await p.locator(".bn-editor:focus").waitFor();
      await p.keyboard.insertText("Meet by the lake");
      await p.getByText("Write together", { exact: true }).click();
      await p.getByText("Copy invite link", { exact: true }).click();
      await g.goto(await p.evaluate(() => window.copied));
      if (liveRelay)
        await g.getByRole("link", { name: "Open in MDT" }).waitFor();
      await g.getByLabel("Contributor name").fill("Noa");
      await g.getByText("Join draft").click();
      await g
        .locator(".bn-editor")
        .getByText("Meet by the lake")
        .first()
        .waitFor();
      await g
        .locator(".bn-editor")
        .getByText("Meet by the lake")
        .first()
        .click();
      await g.keyboard.press(workspace.keys.lineEnd);
      await g.keyboard.insertText(" at six.");
      await g
        .locator(".bn-editor")
        .getByText("Meet by the lake at six.")
        .first()
        .waitFor();
      await g.keyboard.press("Enter");
      await g.keyboard.insertText("Bring tea.");
      await p.locator(".bn-editor").getByText("Bring tea.").waitFor();
      await p.locator(".composer-footer .primary").click();
      await g.getByText(/Published as/).waitFor();
      const raw = await p.evaluate(() => window.chain.parts[0]);
      const credits = JSON.parse(
        raw.split("-->")[0].slice("<!--mdt-display:".length),
      ).credits;
      assert.deepEqual(credits.authors, ["Taylor Lane", "Noa"]);
      assert.deepEqual(credits.lines, [[0, 1], [], [1]]);
      await p.locator(".feed>.post").first().locator("summary").first().click();
      assert.match(
        await p.locator(".feed>.post").first().innerText(),
        /Taylor Lane, Noa/,
      );
      assert.equal(await g.locator(".bn-editor").count(), 0);
      console.log(
        "Two editors synchronized. Shared and guest-only lines credited. Publication locked the guest.",
      );
    } catch (e) {
      console.log(
        (await p.locator("body").innerText()).slice(-860),
        (await g.locator("body").innerText()).slice(-580),
      );
      throw e;
    } finally {
      await g.close();
    }
  });
