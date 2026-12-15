const workspace = require("./workspace.cjs");
const assert = require("node:assert/strict");
workspace(async (_, p) => {
  p.setDefaultTimeout(12000);
  await p.goto("https://mdt.test/");
  const edit = p.locator(".composer textarea").first();
  const budget = p.locator(".composer .text-budget").first();
  await p
    .getByRole("button", { name: "Conversation", exact: true })
    .first()
    .click();
  await p.locator(".message .inline-reply").nth(1).click();
  await p.locator(".message[data-reply-target] .composer").waitFor();
  assert.match(
    await p.locator(".conversation").innerText(),
    /social network.*invitation/s,
  );
  await edit.fill("I'll bring coffee.");
  await p.setViewportSize({ width: 840, height: 760 });
  await p.locator(".composer-footer .primary").click({ trial: true });
  await p.setViewportSize({ width: 1240, height: 800 });
  await edit.fill("x".repeat(280));
  assert.match(await budget.innerText(), /^0 chars/);
  await edit.press("y");
  assert.match(await budget.innerText(), /^1 over/);
  await edit.fill("x".repeat(278) + "👩‍💻");
  assert.match(await budget.innerText(), /^0 chars/);
  await edit.press("Escape");
  await p.locator(".composer").waitFor({ state: "detached" });
  await p.keyboard.press("Escape");
  await p.locator("dialog.sheet").waitFor({ state: "detached" });
  await p.locator(".feed>.post .repost-action").first().click();
  await p.locator('.share-options :text-is("Quote post")').click();
  await edit.fill("This is the feed I want to read.");
  const quoted = p.locator(".composer .reference.quote");
  assert.match(await quoted.innerText(), /social network/);
  await p.getByRole("tab", { name: "Preview" }).click();
  await p.locator(".composer .preview .markdown").waitFor();
  assert.ok(
    (await quoted.boundingBox()).y >
      (await p.locator(".composer .preview").boundingBox()).y,
  );

  await p.keyboard.press("Escape");
  await p.locator("dialog.sheet").waitFor({ state: "detached" });
  await p.locator(".feed>.post").first().focus();
  await p.keyboard.press("v");
  await p.locator(".reader .inline-reply").first().click();
  await p.locator(".reader .composer").waitFor();
  assert.equal(await p.locator("dialog.sheet").count(), 0);
  await edit.press("Escape");
  await p.locator(".reader .composer").waitFor({ state: "detached" });
  await p.getByLabel("Close reading pane").click();
  await p.keyboard.press("c");
  await edit.fill("z".repeat(279) + "👩‍💻" + "after");
  await edit.press("Control+Enter");
  const card = p.locator(".feed>.post").first();
  const more = card.getByRole("button", { name: "Show more", exact: true });
  await more.waitFor();
  assert.equal(
    (await card.locator(".markdown").first().innerText()).trim(),
    "z".repeat(279) + "…",
  );
  await more.click();
  assert.match(await card.innerText(), /👩‍💻after/);
  console.log(
    "Inline replies, thread context, counter, nested quote and reading pane passed",
  );
});
