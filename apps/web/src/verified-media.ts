import { imageSize } from "image-size";
import type { Attachment } from "../../desktop/src/types";

const MiB = 1024 * 1024;

// Enforce the limit on the decoded stream too, including chunked or compressed
// responses. Never construct an unbounded ArrayBuffer from a peer's response.
export async function boundedBody(response: Response, limit: number) {
  const reader = response.body?.getReader();
  if (!reader) throw Error("Missing response body");
  try {
    if (!response.ok || Number(response.headers.get("content-length")) > limit)
      throw Error("Unavailable or oversized response");
    const bytes = new Uint8Array(limit);
    let length = 0;
    for (;;) {
      const { done, value } = await reader.read();
      if (done) return bytes.subarray(0, length);
      if (value.length > limit - length) throw Error("Response exceeds limit");
      bytes.set(value, length);
      length += value.length;
    }
  } finally {
    await reader.cancel().catch(() => {});
    reader.releaseLock();
  }
}

function matches(bytes: Uint8Array, offset: number, text: string) {
  for (let i = 0; i < text.length; i++)
    if (bytes[offset + i] !== text.charCodeAt(i)) return false;
  return true;
}

// Keep in step with mdt-core/preview.rs. Ignore the server's Content-Type.
// Header recognition limits what reaches a native decoder, it cannot certify
// that a file is benign or even complete.
export function canPreview(bytes: Uint8Array, mime: string) {
  if (bytes.length < 32) return false;
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.length);
  if (mime === "video/mp4") {
    const size = view.getUint32(0);
    return (
      size >= 16 &&
      size <= bytes.length - 8 &&
      size % 4 === 0 &&
      matches(bytes, 4, "ftyp") &&
      /^(isom|iso[2-6]|mp4[12v]|avc1|dash)$/.test(
        String.fromCharCode(...bytes.subarray(8, 12)),
      )
    );
  }
  if (mime === "video/webm")
    return (
      bytes.length > 256 &&
      view.getUint32(0) === 0x1a45dfa3 &&
      String.fromCharCode(...bytes.subarray(0, 256)).includes(
        "\x42\x82\x84webm",
      )
    );
  if (mime === "audio/ogg") return matches(bytes, 0, "OggS");
  if (mime === "audio/mpeg")
    return (
      matches(bytes, 0, "ID3") ||
      (bytes[0] === 255 && [251, 243, 242].includes(bytes[1]))
    );
  if (bytes.length > 10 * MiB) return false;
  switch (mime) {
    case "image/png":
      if (
        !matches(bytes, 0, "\x89PNG\r\n\x1a\n\0\0\0\rIHDR") ||
        !matches(bytes, bytes.length - 12, "\0\0\0\0IEND\xaeB\x60\x82") ||
        bytes.some((v, i) => v === 97 && matches(bytes, i, "acTL"))
      )
        return false;
      break;
    case "image/jpeg":
      if (
        view.getUint16(0) !== 0xffd8 ||
        view.getUint16(bytes.length - 2) !== 0xffd9
      )
        return false;
      break;
    case "image/webp":
      if (
        !matches(bytes, 0, "RIFF") ||
        !matches(bytes, 8, "WEBP") ||
        view.getUint32(4, true) !== bytes.length - 8 ||
        (matches(bytes, 12, "VP8X") && bytes[20] & 2)
      )
        return false;
      break;
    default:
      return false;
  }
  try {
    const { width, height, type } = imageSize(bytes.subarray(0, 256 * 1024));
    return (
      mime === "image/" + (type === "jpg" ? "jpeg" : type) &&
      width > 0 &&
      height > 0 &&
      width <= 8192 &&
      height <= 8192 &&
      width * height <= 16_000_000
    );
  } catch {
    return false;
  }
}

export async function verifiedMedia(file: Attachment, signal: AbortSignal) {
  if (
    !/^[a-f0-9]{64}$/.test(file.hash) ||
    !Number.isSafeInteger(file.size) ||
    file.size < 0 ||
    file.size > 50 * MiB
  )
    throw Error("Invalid attachment");
  const response = await fetch("/v1/media/" + file.hash, {
    signal,
    redirect: "error",
    credentials: "omit",
    referrerPolicy: "no-referrer",
  });
  const bytes = await boundedBody(response, file.size);
  if (bytes.length !== file.size) throw Error("Incomplete attachment");
  const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
  if (
    Array.from(digest, (b) => b.toString(16).padStart(2, "0")).join("") !==
    file.hash
  )
    throw Error("Attachment hash mismatch");
  signal.throwIfAborted();
  return new Blob([bytes], {
    type: canPreview(bytes, file.mime) ? file.mime : "application/octet-stream",
  });
}
