// Run from the repository root with Node 24 and a desktop session.
// Serve the built renderer only to disposable, loopback-only Tauri instances.
import { execFileSync, spawn } from "node:child_process";
import assert from "node:assert/strict";
import { once } from "node:events";
import {
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { json } from "node:stream/consumers";

const index = readFileSync("dist/index.html", "utf8");
const scenario = readFileSync(
  new URL("./peer-scenario.js", import.meta.url),
  "utf8",
);
const origin = "http://127.0.0.1:18746";
const config = {
  build: { devUrl: origin },
  identifier: "local.mdt.peer-test",
  app: {
    windows: [
      {
        label: "main",
        title: "MDT peer test",
        width: 1240,
        height: 850,
        incognito: true,
        focus: false,
        backgroundThrottling: "disabled",
      },
    ],
  },
};
const env = { ...process.env, TAURI_CONFIG: JSON.stringify(config) };
execFileSync(
  "cargo",
  ["build", "--locked", "-p", "mdt-app", "--no-default-features"],
  { env, stdio: "inherit" },
);
execFileSync(
  "cargo",
  ["build", "--locked", "-p", "mdt-tracker", "--features", "server"],
  { stdio: "inherit" },
);
const binary = (name) =>
  resolve(process.env.CARGO_TARGET_DIR || "target", "debug", name);

const root = mkdtempSync(join(tmpdir(), "mdt-peers-"));
const fixture = join(root, "field notes.txt");
const body = "Exact contents from Ada's attachment.";
writeFileSync(fixture, body);
const apps = new Map();
const events = new Map();
const result = Promise.withResolvers();
const names = ["Ada", "Ben", "Cam"];

const event = (key) => {
  if (!events.has(key)) events.set(key, Promise.withResolvers());
  return events.get(key);
};
const types = {
  js: "text/javascript",
  css: "text/css",
  woff: "font/woff",
  woff2: "font/woff2",
  ttf: "font/ttf",
};
const server = createServer(async (request, response) => {
  try {
    if (request.headers.host !== new URL(origin).host)
      return response.writeHead(403).end();
    const { url } = request;
    if (url === "/") {
      return response
        .writeHead(200, { "content-type": "text/html; charset=utf-8" })
        .end(
          index
            .replace(
              "<head>",
              `<head>
        <script>
          // WebKit suspends animation frames in an occluded window. Keep
          // sheet exit animations moving while the other peers have focus.
          window.requestAnimationFrame = callback => setTimeout(() => callback(performance.now()), 16);
          window.cancelAnimationFrame = clearTimeout;
          const media = window.matchMedia.bind(window);
          window.matchMedia = query => media(query.includes("prefers-reduced-motion") ? "all" : query);
          setInterval(() => {
            for (const animation of document.getAnimations())
              if (animation.effect?.getComputedTiming().endTime < Infinity)
                animation.finish();
          },100);
        </script>`,
            )
            .replace(
              "</body>",
              '<script type="module" src="/peers.js"></script></body>',
            ),
        );
    }
    if (url === "/peers.js") {
      const profiles = Object.fromEntries(
        names.map((name) => [join(root, name), name]),
      );
      return response
        .writeHead(200, { "content-type": "text/javascript" })
        .end("const profiles=" + JSON.stringify(profiles) + ";\n" + scenario);
    }
    if (/^\/assets\/[\w.-]+$/.test(url)) {
      const mime = types[url.split(".").pop()];
      if (mime)
        return response
          .writeHead(200, { "content-type": mime })
          .end(readFileSync("dist" + url));
    }
    if (
      request.method !== "POST" ||
      url !== "/step" ||
      request.headers.origin !== origin
    )
      return response.writeHead(404).end();
    const { name, key, value, error } = await json(request);
    if (!names.includes(name) || error) throw new Error(name + " " + error);
    if (value !== undefined) {
      console.log(name, "·", key);
      event(key).resolve(value);
    }
    response.end(JSON.stringify(await event(key).promise));
  } catch (error) {
    response.writeHead(500).end();
    result.reject(error);
  }
});
function launch(name) {
  const profile = join(root, name);
  // Occluded windows can be put into App Nap during the scheduled check.
  const args =
    process.platform === "darwin" ? ["-NSAppSleepDisabled", "YES"] : [];
  const child = spawn(binary("mdt-app"), args, {
    stdio: "inherit",
    env: {
      ...process.env,
      // Exercise normal background sync without contacting Community Archive.
      MDT_DISCOVER_PILOT: undefined,
      MDT_COMMUNITY_ARCHIVE_START: undefined,
      CA_API_KEY: undefined,
      MDT_PROFILE: profile,
      MDT_EPHEMERAL_PROFILE: profile,
    },
  });
  watch(name, child);
}
function watch(name, child) {
  apps.set(name, child);
  child.on("error", result.reject);
  child.on("exit", (code, signal) => {
    if (apps.get(name) === child)
      result.reject(Error(name + " exited " + (code ?? signal)));
  });
}
async function stop(name) {
  const child = apps.get(name);
  apps.delete(name);
  if (child.exitCode !== null || child.signalCode !== null || !child.pid)
    return;
  const done = once(child, "exit");
  child.kill();
  const force = setTimeout(() => child.kill("SIGKILL"), 5000);
  await done.finally(() => clearTimeout(force));
}
function startTracker() {
  const web = join(root, "web");
  mkdirSync(web);
  const tracker = spawn(binary("mdt-tracker"), ["serve"], {
    cwd: root,
    // Never inherit database, bucket, credential or production tracker settings.
    env: {
      PATH: process.env.PATH,
      HOME: root,
      HOST: "127.0.0.1",
      PORT: "0",
      MDT_TRACKER_DATA: join(root, "tracker"),
      MDT_WEB_DIR: web,
    },
    stdio: ["ignore", "ignore", "pipe"],
  });
  watch("tracker", tracker);
  createInterface({ input: tracker.stderr }).on("line", (line) => {
    const address = line.match(/MDT tracker listening on (127\.0\.0\.1:\d+) /);
    if (address) event("tracker").resolve("http://" + address[1]);
  });
}
const timeout = setTimeout(
  () => result.reject(Error("Peer scenario timed out")),
  200000,
);
process.once("SIGINT", () => result.reject(Error("Interrupted")));
process.once("SIGTERM", () => result.reject(Error("Terminated")));
try {
  server.listen(Number(new URL(origin).port), "127.0.0.1");
  await once(server, "listening");
  event("fixture").resolve(fixture);
  startTracker();
  names.forEach(launch);
  await Promise.race([
    result.promise,
    Promise.all(names.map((name) => event(name + " passed").promise)),
  ]);
  assert.equal(readFileSync(join(root, "Ben", "received.txt"), "utf8"), body);
  await stop("Ben");
  launch("Ben");
  await Promise.race([result.promise, event("Restart passed").promise]);
  console.log("All three native peers passed.");
} finally {
  clearTimeout(timeout);
  server.close();
  server.closeAllConnections();
  await Promise.all([...apps.keys()].map(stop));
  rmSync(root, { recursive: true, force: true });
}
