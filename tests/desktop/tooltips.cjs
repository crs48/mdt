const assert = require("node:assert/strict");
const workspace = require("./workspace.cjs");
workspace(async (_, page) => {
  page.setDefaultTimeout(12000);
  await page.goto("https://mdt.test/");
  await page.locator(".feed>.post").first().waitFor();
  const tip = page.locator("#mdt-control-tip");
  async function check(selector, key) {
    const el = page.locator(selector).first();
    await el.hover();
    await tip.waitFor();
    const label = await tip.textContent();
    console.log(selector, label);
    if (key) assert.ok(label.endsWith(key), label);
    const box = await tip.boundingBox();
    assert.ok(
      box.x >= 0 &&
        box.x + box.width <= page.viewportSize().width &&
        box.y >= 0 &&
        box.y + box.height <= page.viewportSize().height,
    );
  }
  async function audit() {
    const unnamed = await page
      .locator("button:visible,[role=button]:visible")
      .evaluateAll((nodes) =>
        nodes
          .filter(
            (el) =>
              !(
                el.dataset.tip ||
                el.getAttribute("aria-label") ||
                el.title ||
                el.innerText.trim() ||
                // WebKit reports an empty innerText inside collapsed drawers.
                (el.closest("[inert]") && el.textContent.trim()) ||
                el.getAttribute("aria-labelledby") ||
                el.querySelector("[aria-label],img[alt]")
              ),
          )
          .map((el) => el.outerHTML.slice(0, 135)),
      );
    assert.deepEqual(unnamed, []);
  }
  await audit();
  await check(".write-button", "C");
  await check(".side-search", "/");
  await check(".quick-actions-trigger", "K");
  await check("[aria-label=Activity]");
  await check(".feed .like-action", "L");
  await check(".feed .bookmark-action", "B");
  await page.keyboard.press("c");
  await page.locator("dialog.sheet .composer").waitFor();
  await check("dialog.sheet [aria-label=Close]", "Esc");
  await check(".composer-footer .primary", "Enter");
  await page.getByText("Rich text", { exact: true }).first().click();
  await check("[aria-label=Bold]", "B");
  await audit();
  await page.keyboard.press(workspace.keys.nextControl);
  await tip.waitFor();
  await page.keyboard.press("Escape");
  await tip.waitFor({ state: "hidden" });
  console.log("Toolbar and dialog tooltip checks passed");
}).catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
