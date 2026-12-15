const assert = require("node:assert/strict");
const workspace = require("./workspace.cjs");

workspace(async (_, page) => {
  await page.goto("https://mdt.test/");
  await page.locator(".section-network").waitFor();
  await page.evaluate(() => {
    let mode = "auto";
    let network = "unknown";
    window.inspections = [];
    const invoke = window.__TAURI_INTERNALS__.invoke;
    window.__TAURI_INTERNALS__.invoke = async (command, args = {}) => {
      if (command === "network_request" && args.request.method === "seeding") {
        mode = args.request.mode ?? mode;
        network = args.request.network ?? network;
        const paused = mode === "off" || mode === "plugged";
        return {
          config: { mode, network },
          mobile: false,
          power: "battery",
          limits: {
            connections: paused ? 0 : 2,
            burst_bytes: 8 * 1024 ** 2,
            session_bytes: 8 * 1024 ** 2,
            bytes_per_minute: 1024 ** 2,
          },
          paused_reason:
            mode === "off"
              ? "Seeding is turned off"
              : "Waiting for external power",
        };
      }
      if (command === "sharing_snapshot") {
        window.inspections.push(args.after);
        return {
          usage: args.after
            ? null
            : {
                posts: 4,
                post_limit: 100,
                post_bytes: 1024,
                post_byte_limit: 4096,
                media_bytes: 0,
                media_byte_limit: 2048,
              },
          entries: [
            {
              name: "Author",
              id: "a".repeat(64),
              author: "b".repeat(64),
              body: args.after ? "Second page" : "Public post",
              files: args.after
                ? []
                : [{ name: "example.md", hash: "c".repeat(64), size: 1024 }],
            },
          ],
          next: args.after ? null : 7,
        };
      }
      return invoke(command, args);
    };
  });
  await page.locator(".section-network").click();
  await page.getByRole("button", { name: "Sharing settings" }).click();
  const panel = page.getByRole("region", { name: "Share with the network" });
  await panel.getByText("1 MiB/min").waitFor();
  await panel.getByRole("switch", { name: "Unmetered internet" }).click();
  await panel
    .locator('[aria-label="Unmetered internet"][aria-checked="true"]')
    .waitFor();
  await panel.getByRole("switch", { name: "Allow seeding" }).click();
  await panel.getByText(/Seeding is turned off/).waitFor();
  const policy = panel.getByRole("combobox", { name: "Peer uploads" });
  assert.equal(await policy.inputValue(), "off");
  await policy.selectOption("plugged");
  await panel.getByText(/Waiting for external power/).waitFor();
  await policy.selectOption("light");
  await panel.getByText("1 MiB/min").waitFor();
  assert.deepEqual(await page.evaluate(() => window.inspections), []);
  await panel.getByText("Storage and public files").click();
  await panel.getByText("example.md").waitFor();
  await panel.getByText("c".repeat(12), { exact: true }).waitFor();
  await panel.getByRole("button", { name: "Next" }).click();
  await panel.getByText("Second page").waitFor();
  await panel.getByText("1 KiB / 4 KiB").waitFor();
  await panel.getByRole("button", { name: "Previous" }).click();
  await panel.getByText("example.md").waitFor();
  assert.deepEqual(await page.evaluate(() => window.inspections), [0, 7, 0]);
  await page.setViewportSize({ width: 360, height: 740 });
  assert(await panel.evaluate((el) => el.scrollWidth <= el.clientWidth));
  console.log(
    "Seeding policy, on-demand storage, paged sharing preview and narrow layout passed",
  );
}).catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
