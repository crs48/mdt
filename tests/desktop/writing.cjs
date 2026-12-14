// Run after the desktop build, alongside workspace.cjs.
const assert = require("node:assert/strict");
const workspace = require("./workspace.cjs");
workspace(
  async (_, page) => {
    await page.goto("https://mdt.test/");
    await page.evaluate(() => localStorage.setItem("mdt-editor", "rich"));
    await page.locator(".feed > .post").first().waitFor();
    const key = (key) => page.keyboard.press(key);
    const sheet = page.locator("dialog.sheet");
    const editor = sheet.locator(".bn-editor");
    const focus = () => sheet.locator(".bn-editor:focus").waitFor();
    const checkWidth = async () => {
      assert.ok(
        await page.evaluate(
          () =>
            document.documentElement.scrollWidth <= innerWidth &&
            [...document.querySelectorAll("dialog[open], .sidebar")].every(
              (el) => el.scrollWidth <= el.clientWidth + 1,
            ),
        ),
        "Page or controls overflow",
      );
    };
    for (const width of [1440, 1024, 720, 390, 320]) {
      await page.setViewportSize({ width, height: 800 });
      await checkWidth();
    }
    await key("c");
    await focus();
    await checkWidth();
    const controls = sheet.locator(".block-editor .rich-tools").first();
    assert.ok(
      await controls
        .locator("button")
        .evaluateAll((buttons) =>
          buttons.every(
            (button) =>
              button.offsetTop === buttons[0].offsetTop &&
              button.offsetWidth >= 24,
          ),
        ),
      "Formatting buttons fit on one row",
    );
    await page.keyboard.type("/");
    await page.locator(".bn-suggestion-menu").waitFor();
    await key("Escape");
    await page.locator(".bn-suggestion-menu").waitFor({ state: "hidden" });
    await focus();
    await key("Backspace");
    const bold = sheet.getByRole("button", { name: "Bold", exact: true });
    await bold.click();
    assert.equal(await bold.getAttribute("aria-pressed"), "true");
    await page.keyboard.type("The kettle is on.");
    await bold.click();
    assert.equal(await bold.getAttribute("aria-pressed"), "false");
    await sheet.getByText("Preview", { exact: true }).click();
    await sheet.locator(".preview strong").waitFor();
    await sheet.getByText("Write", { exact: true }).click();
    await focus();
    await key("Escape");
    await sheet.waitFor({ state: "detached" });
    await key("c");
    await focus();
    assert.match(await editor.innerText(), /The kettle is on/);
    console.log(
      "Narrow controls, slash menu, formatting, preview focus and draft resume passed",
    );
  },
  { reducedMotion: "no-preference" },
);
