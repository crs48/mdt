const assert = require("node:assert/strict");
const workspace = require("./workspace.cjs");
const pair = require("./collab.cjs");

workspace(async (browser, host) => {
  const web = await pair(browser, host);
  await host.keyboard.press("c");
  await host.locator(".bn-editor:focus").waitFor();
  await host.keyboard.insertText("Shared note");
  await host.getByText("Write together", { exact: true }).click();
  await host.getByText("Copy invite link", { exact: true }).click();
  const url = await host.evaluate(() => window.copied);
  await web.goto(url);
  const handoff = await web
    .getByRole("link", { name: "Open in MDT" })
    .getAttribute("href");
  assert.equal(handoff, url.replace("https://", "mdt://join/"));
  await web.close();

  await workspace(async (_, guest) => {
    const send = (link) =>
      guest.evaluate(
        (link) =>
          window.alertHandlers["deep-link://new-url"]({ payload: [link] }),
        link,
      );
    await guest.exposeFunction("testRelay", (req) =>
      host.evaluate((req) => window.testRelay(req), req),
    );
    await guest.addInitScript(
      (link) => {
        window.testLinks = [link];
      },
      handoff.replace("#compose=", "#call="),
    );
    await guest.goto("https://mdt.test/");
    await guest.getByRole("button", { name: "Join call" }).waitFor();
    await guest.getByRole("button", { name: "Back to Clips" }).click();
    await guest.evaluate(
      (link) => {
        const clipboardData = new DataTransfer();
        clipboardData.setData("text/plain", link);
        document.body.dispatchEvent(
          new ClipboardEvent("paste", { clipboardData, bubbles: true }),
        );
      },
      url.replace("#compose=", "#call="),
    );
    await guest.getByRole("button", { name: "Join call" }).waitFor();
    await guest.getByRole("button", { name: "Back to Clips" }).click();
    await send(handoff.replace("guest.test", "untrusted.test"));
    await guest.getByText(/different tracker/).waitFor();
    assert.equal(await guest.getByLabel("Contributor name").count(), 0);
    await send(handoff);
    const name = guest.getByLabel("Contributor name");
    assert.equal(await name.inputValue(), "Taylor Lane");
    await name.fill("Noa");
    await guest.getByText("Join draft").click();
    const editor = guest.locator(".bn-editor").getByText("Shared note").first();
    await editor.click();
    await guest.keyboard.press("End");
    await guest.keyboard.insertText(" edited in MDT");
    await host.locator(".bn-editor").getByText("edited in MDT").waitFor();
    await host.locator(".composer-footer .primary").click();
    await guest.getByText(/Published as/).waitFor();
    console.log(
      "Native startup, warm link, tracker rejection, co-edit and publish passed",
    );
  });
});
