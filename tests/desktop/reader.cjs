const assert = require("node:assert/strict");
const workspace = require("./workspace.cjs");

workspace(
  async (_, page) => {
    await page.goto("https://mdt.test/");
    const key = (key) => page.keyboard.press(key);
    const rows = page.locator(".feed>.post");
    const pane = page.locator(".reader");
    const current = page.locator(".feed>.post[data-current=true]");
    const check = async (i) => {
      const author = await rows.nth(i).locator("button.byline").innerText();
      assert.equal(
        await current.getAttribute("data-post"),
        await rows.nth(i).getAttribute("data-post"),
      );
      assert.equal(
        await pane.locator(".message strong").first().innerText(),
        author,
      );
    };
    await rows.first().waitFor();
    const snap = async (name) => {
      if (process.env.CAPTURE) {
        await page.waitForTimeout(300);
        await page.screenshot({ path: "/tmp/pwr-" + name + ".png" });
      }
    };
    await snap("feed");
    await key("v");
    await pane.waitFor();
    await check(0);
    await key("j");
    await check(1);
    await key("k");
    await check(0);
    await snap("split");
    await key("d");
    await rows.nth(2).locator(".excerpt").click();
    await check(2);
    assert.equal(await page.locator("dialog[open]").count(), 0);
    await snap("dense");
    await key("Space");
    await page.locator("dialog .conversation").waitFor();
    await key("Escape");
    await page.locator("dialog").waitFor({ state: "detached" });
    await check(2);
    await page.setViewportSize({ width: 900, height: 800 });
    await pane.waitFor({ state: "detached" });
    await page.setViewportSize({ width: 1320, height: 840 });
    await pane.waitFor();
    await check(2);
    for (let i = 0; i < 21; i++) await key("j");
    await check(23);
    const start = await page.evaluate(() => scrollY);
    assert.ok(start > 0);
    await key("/");
    const search = page.locator(".find input");
    await search.fill("ferry");
    await check(0);
    assert.match(await pane.innerText(), /ferry/);
    await key("Escape");
    await page.locator(".find").waitFor({ state: "detached" });
    await check(23);
    await page.waitForFunction((y) => Math.abs(scrollY - y) < 2, start);
    await key("v");
    await pane.waitFor({ state: "detached" });
    assert.equal(
      await rows.nth(23).evaluate((el) => el === document.activeElement),
      true,
    );
    console.log(
      "Reading pane selection, navigation, density, focus and resize passed",
    );
  },
  { viewport: { width: 1320, height: 840 } },
);
