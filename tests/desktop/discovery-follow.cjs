// Run against the built client with the same dependencies as workspace.cjs.
const assert = require("node:assert/strict");
const workspace = require("./workspace.cjs");

workspace(async (_, page) => {
  await page.goto("https://mdt.test/");
  await page.locator(".section-network").waitFor();
  const handle = "a".repeat(50) + "." + "b".repeat(50) + ".example";
  const author = "e".repeat(64);
  await page.evaluate(
    ({ handle, author }) => {
      const api = window.__TAURI_INTERNALS__;
      const invoke = api.invoke;
      let contacts = [];
      window.followCalls = [];
      api.invoke = async (cmd, args = {}) => {
        if (
          cmd === "network_request" &&
          args.request.method === "network_status"
        )
          return {
            config: { enabled: true, url: "https://tracker.example" },
            busy: false,
            progress: { status: "connected" },
            matches: [
              {
                binding: {
                  handle,
                  author,
                  platform: "bluesky",
                  expires_at: Date.now() / 1000 + 3600,
                },
                first_seen: Math.floor(Date.now() / 1000),
              },
            ],
          };
        if (cmd === "snapshot")
          return { ...(await invoke(cmd, args)), contacts };
        if (cmd === "follow") {
          window.followCalls.push(args);
          if (new TextEncoder().encode(args.name).length > 80)
            throw Error("Invalid contact");
          contacts = args.enabled ? [{ author, name: args.name }] : [];
          return;
        }
        return invoke(cmd, args);
      };
    },
    { handle, author },
  );

  await page.locator(".section-network").click();
  await page.locator(".network-person").filter({ hasText: handle }).click();
  const details = page.getByRole("dialog", { name: "Connection details" });
  const click = (scope, name) =>
    scope.getByRole("button", { name, exact: true }).click();
  await click(details, "Follow");
  await click(details, "Unfollow");
  await click(details, "Confirm unfollow");
  await details.getByRole("button", { name: "Follow", exact: true }).waitFor();
  await click(details, "View profile");

  const profile = page.locator(".profile-page");
  await profile.getByRole("heading", { name: "@" + handle }).waitFor();
  await click(profile, "Follow");
  await click(profile, "Following");
  await click(profile, "Confirm unfollow");
  await profile.getByRole("button", { name: "Follow", exact: true }).waitFor();
  const calls = await page.evaluate(() => window.followCalls);
  assert.deepEqual(
    calls.map((c) => c.enabled),
    [true, false, true, false],
  );
  assert.ok(calls.every((c) => c.author === author && c.name.length === 80));
  console.log(
    "Long verified handles can be followed and unfollowed from Network and Profile.",
  );
});
