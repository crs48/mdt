// A direct sync can add people and tags without changing the visible feed.
const assert = require("node:assert/strict");
const workspace = require("./workspace.cjs");

workspace(async (_, page) => {
  await page.addInitScript(() => {
    const { invoke } = window.__TAURI_INTERNALS__;
    const author = "f".repeat(64);
    const name = "Fern Diaz";
    window.scans = 0;
    window.previewPosts = ({ posts, make }) => {
      window.receive = () => {
        // The new peer's older post is beyond the first page.
        const post = make(0, "Look up. #fern.test/o/stargazing", 3600);
        posts.push({ ...post, metadata: { ...post.metadata, author, name } });
      };
    };
    window.__TAURI_INTERNALS__.invoke = async (cmd, args) => {
      if (cmd === "sync_peer") {
        window.receive();
        return {
          author,
          peer: { name },
          received: 1,
          media_received: 0,
          media_pending: 0,
          caught_up: true,
        };
      }
      if (cmd === "directory") window.scans++;
      const result = await invoke(cmd, args);
      // Native IPC returns fresh objects even for an unchanged feed.
      return cmd === "snapshot" ? structuredClone(result) : result;
    };
  });
  await page.goto("https://mdt.test/");
  const rail = page.locator(".directory-rail");
  await rail.getByText("Mira Chen").waitFor();
  assert.equal(await rail.getByText("Fern Diaz").count(), 0);
  const before = await page.evaluate(() => window.scans);
  const rows = page.locator(".feed > .post");
  const count = await rows.count();
  await page.getByRole("button", { name: /Load older posts/ }).click();
  await rows.nth(count).waitFor();
  assert.equal(await page.evaluate(() => window.scans), before);
  await page.locator(".section-network").click();
  await page.getByRole("button", { name: "Connect peer" }).click();
  const dialog = page.getByRole("dialog", { name: "Direct connection" });
  await dialog.locator(".ticket-input").fill("mdt1:" + "a".repeat(320));
  await dialog.getByRole("button", { name: "Sync with peer" }).click();
  await dialog.getByText(/Received 1 post/).waitFor();
  await page.keyboard.press("Escape");
  await dialog.waitFor({ state: "hidden" });
  await rail.getByText("Fern Diaz").waitFor();
  await rail.getByText("stargazing").waitFor();
  const scans = await page.evaluate(() => window.scans);
  await page.getByLabel("Browse all people").click();
  await page.getByLabel("Search all people").fill("fern");
  await page.locator(".directory-results").getByText("Fern Diaz").waitFor();
  assert.equal(await page.evaluate(() => window.scans), scans);
  console.log("Older peer posts update People and Tags after sync.");
});
