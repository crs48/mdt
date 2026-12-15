// Run after pnpm build with the same Playwright setup as workspace.cjs.
const workspace = require("./workspace.cjs");
const assert = require("node:assert/strict");

workspace(async (_, page) => {
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await page.addInitScript(() => {
    const api = window.__TAURI_INTERNALS__;
    const invoke = api.invoke;
    const author = "a".repeat(64);
    api.invoke = async (command, args) => {
      if (command === "snapshot") window.lastScope = args;
      const result = await invoke(command, args);
      if (
        command === "network_request" &&
        args.request.method === "onboarding_status"
      ) {
        result.community = {
          root: author,
          author,
          members: [author],
          available: 2,
          pending: [],
          bluesky: [],
          endorsements: [],
          contributors: 0,
          conflicts: 0,
          pinned: null,
        };
      }
      return result;
    };
  });
  await page.goto("https://mdt.test/");
  const tab = (name) => page.getByText(name, { exact: true }).first().click();
  await page.waitForFunction(() => window.lastScope?.community === true);
  await tab("Explore");
  await page.waitForFunction(() => window.lastScope?.community === false);
  await tab("Following");
  await page.waitForFunction(
    () => window.lastScope?.following && !window.lastScope.community,
  );
  await tab("Community");
  await page.waitForFunction(
    () => window.lastScope?.community && !window.lastScope.following,
  );
  await page.getByRole("button", { name: "Network", exact: true }).click();
  await page.getByRole("button", { name: "Invitation requests" }).click();
  const invites = page.getByRole("dialog", { name: "Invitations" });
  await invites
    .getByRole("tab", { name: "Requests", selected: true })
    .waitFor();
  await invites.getByLabel("Request link", { exact: true }).waitFor();
  assert.deepEqual(errors, []);
  console.log("Community, Explore, Following and the invitation inbox passed");
}).catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
