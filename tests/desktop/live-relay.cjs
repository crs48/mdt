// Opt-in smoke check. Only synthetic media and disposable drafts touch production.
const assert = require("node:assert/strict");
const base = "https://tracker.mdt.sh";
async function exchange(request) {
  const response = await fetch(base + "/v1/drafts", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(request),
    signal: AbortSignal.timeout(10000),
  });
  assert.equal(
    response.status,
    200,
    "Live draft exchange failed: " + request.action,
  );
  return { ...(await response.json()), base };
}
module.exports = { base, exchange };
