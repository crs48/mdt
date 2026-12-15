import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { test } from "node:test";
import { boundedBody, verifiedMedia } from "../apps/web/src/verified-media.ts";

const png = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=",
  "base64",
);
const file = (bytes) => ({
  name: "picture.png",
  hash: createHash("sha256").update(bytes).digest("hex"),
  size: bytes.length,
  mime: "image/png",
});
const download = (t, bytes, overrides = {}) => {
  const props = { ...file(bytes), ...overrides };
  t.mock.method(globalThis, "fetch", async (url, init) => {
    assert.equal(url, "/v1/media/" + props.hash);
    assert.equal(init.redirect, "error");
    assert.equal(init.credentials, "omit");
    return new Response(bytes, { headers: { "Content-Type": "text/html" } });
  });
  return verifiedMedia(props, new AbortController().signal);
};
test("a verified image uses its signed media type", async (t) => {
  const blob = await download(t, png);
  assert.equal(blob.type, "image/png");
  assert.deepEqual(Buffer.from(await blob.arrayBuffer()), png);
});
test("recognized bytes with a different signed type remain download-only", async (t) => {
  assert.equal(
    (await download(t, png, { mime: "video/mp4" })).type,
    "application/octet-stream",
  );
});
test("oversized canvas remains download-only", async (t) => {
  const big = Buffer.from(png);
  big.writeUInt32BE(8193, 16);
  assert.equal((await download(t, big)).type, "application/octet-stream");
});
test("active content never gets an inline MIME type", async (t) => {
  assert.equal(
    (
      await download(
        t,
        Buffer.from("<svg xmlns='http://www.w3.org/2000/svg'/>"),
        { mime: "image/svg+xml" },
      )
    ).type,
    "application/octet-stream",
  );
});
test("same-length substitution fails before issuing a blob", async (t) => {
  await assert.rejects(
    download(t, png, { hash: "0".repeat(64) }),
    /hash mismatch/,
  );
});
test("truncated media fails closed", async (t) => {
  await assert.rejects(
    download(t, png, { size: png.length + 1 }),
    /Incomplete/,
  );
});
test("chunked responses cannot exceed the signed length", async () => {
  let cancelled = false;
  const stream = new ReadableStream({
    pull(controller) {
      controller.enqueue(new Uint8Array(4));
    },
    cancel() {
      cancelled = true;
    },
  });
  await assert.rejects(boundedBody(new Response(stream), 6), /exceeds limit/);
  assert.equal(cancelled, true);
});
test("oversized declarations are rejected without reading", async () => {
  await assert.rejects(
    boundedBody(
      new Response(png, {
        headers: { "content-length": String(png.length + 1) },
      }),
      png.length,
    ),
    /oversized/,
  );
});
