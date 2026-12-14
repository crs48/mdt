const assert = require("node:assert/strict");
const workspace = require("./workspace.cjs");

workspace(async (_, page) => {
  const id = "abcdefghijklmnop";
  await page.addInitScript((id) => {
    window.testCircles = [
      {
        id,
        handle: "crs.land",
        label: "engineers",
        owner: "owner",
        members: [],
      },
      {
        id: "pendingpending01",
        label: "pending",
        owner: "other",
        pending: true,
        members: [],
      },
    ];
  }, id);
  await page.goto("https://mdt.test/");
  await page.locator(".feed>.post").first().waitFor();
  await page.keyboard.press("c");
  await page.locator(".composer textarea").first().fill("For engineers");
  await page.getByText("+ Add network", { exact: true }).click();
  await page.getByLabel("Post to Bluesky").check();
  const audience = page.getByLabel("Intended audience");
  assert.deepEqual(await audience.locator("option").allTextContents(), [
    "Everyone",
    "crs.land/o/engineers",
  ]);
  await audience.selectOption(id);
  await page.getByText("Public · For crs.land/o/engineers").waitFor();
  assert.equal(await page.getByLabel("Post to Bluesky").count(), 0);
  assert.equal(await page.locator(".add-part").count(), 0);
  await page.locator(".composer-footer .primary").click();
  await page.waitForFunction(() => window.requests?.length);
  const request = await page.evaluate(() => window.requests.at(-1));
  assert.equal(request.circleId, id);
  assert.equal(request.body, "For engineers");
  assert.deepEqual(request.destinations, []);
  await page.locator("dialog.sheet").waitFor({ state: "detached" });
  const post = page
    .locator(".feed>.post")
    .filter({ hasText: "For engineers" })
    .first();
  await post.getByText("Public · For crs.land/o/engineers").waitFor();
  await page.keyboard.press("d");
  await page
    .locator('[aria-label="Compact view"][aria-pressed="true"]')
    .waitFor();
  assert.doesNotMatch(await post.innerText(), /mdt\.audience|abcdefghijklmnop/);
  await page.keyboard.press("c");
  assert.equal(await audience.inputValue(), "");
  const tag = "#crs.land/o/engineers";
  await page.locator(".composer textarea").first().fill(tag);
  await page.locator(".composer-footer .primary").click();
  await page.waitForFunction(() => window.requests.length === 2);
  const tagged = await page.evaluate(() => window.requests.at(-1));
  assert.equal(tagged.body, tag);
  assert.equal(tagged.circleId, null);
  console.log("Circle selection, cross-post exclusion, reset and tags passed");
}).catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
