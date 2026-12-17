const liveRelay =
  process.env.MDT_LIVE_RELAY === "1" && require("./live-relay.cjs");
const loopback = process.env.MDT_LOOPBACK_RTC === "1";
// Run with playwright-core, ffmpeg and ffprobe available. Uses two pages, synthetic media,
// simulated IPC and tracker. MDT_SIMULATE_RTC=1 substitutes a local transport.
// MDT_LOOPBACK_RTC=1 uses real WebRTC when only loopback traffic is allowed.
// In a sandbox denying UDP/TCP sockets, MDT_EXPECT_NO_ICE=1 verifies the failure UI.
const { chromium } = require("playwright-core");
const { build } = require("vite");
const { execFileSync } = require("node:child_process");
const fs = require("node:fs");
const path = require("node:path");
const assert = require("node:assert/strict");
async function test() {
  if (loopback && (liveRelay || process.env.MDT_SIMULATE_RTC))
    throw Error(
      "Use MDT_LOOPBACK_RTC without MDT_LIVE_RELAY or MDT_SIMULATE_RTC.",
    );
  const dir = fs.mkdtempSync(path.join(require("node:os").tmpdir(), "clips-"));
  const source = path.join(dir, "recording");
  const clip = path.join(dir, "clip.mp4");
  const result = await build({
    configFile: false,
    logLevel: "error",
    esbuild: { jsx: "automatic" },
    define: { "process.env.NODE_ENV": JSON.stringify("production") },
    plugins: [
      {
        name: "fixture",
        resolveId(id) {
          if (id === "room") return id;
        },
        load(id) {
          if (id === "room")
            return 'import React from "react";import {createRoot} from "react-dom/client";import Clips from "./apps/desktop/src/clips/Clips";createRoot(document.getElementById("room")).render(React.createElement(Clips,{token:location.hash.slice(6)||undefined}));';
        },
      },
    ],
    build: {
      write: false,
      rollupOptions: { input: "room", output: { inlineDynamicImports: true } },
    },
  });
  const script = result.output.find((x) => x.type === "chunk").code;
  const browser = await chromium.launch({
    executablePath: process.env.CHROMIUM_PATH,
    args: [
      "--disable-background-timer-throttling",
      "--disable-renderer-backgrounding",
      "--use-fake-device-for-media-stream",
      "--use-fake-ui-for-media-stream",
      "--autoplay-policy=no-user-gesture-required",
      ...(loopback
        ? [
            "--allow-loopback-in-peer-connection",
            "--disable-features=WebRtcHideLocalIpsWithMdns",
          ]
        : []),
      ...(process.env.MDT_SINGLE_PROCESS
        ? ["--single-process", "--no-zygote"]
        : []),
    ],
  });
  try {
    const context = await browser.newContext();
    if (loopback) {
      // Chromium may still advertise only LAN addresses. Keep its real ICE
      // ports and transport, but route both test pages to the same machine.
      await context.addInitScript(() => {
        window.RTCPeerConnection = class extends RTCPeerConnection {
          constructor(options) {
            super({ ...options, iceServers: [] });
          }
          setRemoteDescription(description) {
            const sdp = description.sdp.replace(
              /^(a=candidate:\S+ \S+ \S+ \S+) \S+ /gm,
              "$1 127.0.0.1 ",
            );
            return super.setRemoteDescription({ ...description, sdp });
          }
        };
      });
    }
    let events = [];
    const pageErrors = [];
    let analyzed = 0,
      captioned = 0;
    let simulateRelayFailure = true;
    function relay(request) {
      const { event, action, after } = request;
      if (action === "sync" && after === 1 && simulateRelayFailure) {
        simulateRelayFailure = false;
        throw Error("Temporary tracker failure");
      }
      if (action === "close") events = [];
      if (event) events.push(event);
      if (liveRelay) return liveRelay.exchange(request);
      return { base: "https://clips.test", events: events.slice(after) };
    }
    await context.route(liveRelay ? "https://clips.test/**" : "**/*", (r) =>
      r.request().method() === "POST"
        ? r.fulfill({ json: relay(r.request().postDataJSON()) })
        : r.fulfill({
            contentType: "text/html",
            body: '<div id="room"></div>',
          }),
    );
    let nativeGuestRequests = 0;
    let exported = false;
    await context.exposeFunction("ipc", (cmd, args) => {
      if (cmd === "caption_check") return;
      if (cmd === "caption_chunk") {
        if (!args.length) return "";
        captioned++;
        return "Keep this moment.";
      }
      if (cmd === "clip_notes") {
        assert.equal(args.consent, true);
        assert.equal(args.provider, "local");
        assert(args.lines.length > 0);
        analyzed++;
        return JSON.stringify({
          notes: ["A test note"],
          posts: ["A draft"],
          quotes: [0],
          clips: [{ first: 0, last: 0, title: "Conversation highlight" }],
        });
      }
      if (cmd === "clip_list") return [];
      if (cmd === "draft_exchange") {
        if (!args.request.owner) nativeGuestRequests++;
        return relay(args.request);
      }
      if (cmd === "clip_append")
        return fs.appendFileSync(source, Buffer.from(args));
      if (cmd === "clip_render") {
        execFileSync("ffmpeg", [
          "-v",
          "error",
          "-y",
          "-i",
          source,
          "-ss",
          String(args.start / 1000),
          "-t",
          String((args.end - args.start) / 1000),
          "-map",
          "0:v",
          "-map",
          "0:a",
          "-c:v",
          "libx264",
          "-pix_fmt",
          "yuv420p",
          "-c:a",
          "aac",
          clip,
        ]);
        return fs.readFileSync(clip).toString("base64");
      }
      if (cmd === "plugin:dialog|save") return clip;
      if (cmd === "clip_export") {
        exported = true;
        return;
      }
      throw Error(cmd);
    });
    async function room(link) {
      const p = await context.newPage();

      p.on("pageerror", (e) => pageErrors.push(e.message));
      p.setDefaultTimeout(30000);
      await p.goto(link);
      if (process.env.MDT_NATIVE_GUEST)
        await p.evaluate(() => {
          window.isTauri = true;
        });
      await p.evaluate((simulate) => {
        function demoStream(name) {
          const c = document.createElement("canvas");
          c.width = 640;
          c.height = 360;
          const ctx = c.getContext("2d");
          const grad = ctx.createLinearGradient(0, 0, 640, 360);
          grad.addColorStop(0, name === "Mira" ? "#263656" : "#523446");
          grad.addColorStop(1, name === "Mira" ? "#597791" : "#a57163");
          setInterval(() => {
            ctx.fillStyle = grad;
            ctx.fillRect(0, 0, 640, 360);
            ctx.fillStyle = "#ffffff1f";
            ctx.beginPath();
            ctx.arc(320, 180, 75, 0, 7);
            ctx.fill();
            ctx.textAlign = "center";
            ctx.fillStyle = "white";
            ctx.font = "500 60px system-ui";
            ctx.fillText(name[0], 320, 201);
            ctx.font = "500 21px system-ui";
            ctx.fillText(name, 320, 300);
          }, 50);
          const s = c.captureStream(15);
          const ac = new AudioContext();
          const dest = ac.createMediaStreamDestination();
          const osc = ac.createOscillator();
          const gain = ac.createGain();
          gain.gain.value = 0.08;
          osc.connect(gain).connect(dest);
          osc.start();
          s.addTrack(dest.stream.getAudioTracks()[0]);
          return s;
        }

        navigator.mediaDevices.getUserMedia = async () =>
          demoStream(location.hash ? "Mira" : "Eli");
        navigator.mediaDevices.enumerateDevices = async () => [
          { deviceId: "default", kind: "audioinput", label: "Test microphone" },
          { deviceId: "default", kind: "videoinput", label: "Test camera" },
        ];
        if (simulate) {
          window.RTCPeerConnection = class {
            iceGatheringState = "complete";
            addTrack() {}
            createDataChannel() {
              const bus = new BroadcastChannel("test");
              const ch = (this.ch = {
                readyState: "connecting",
                bufferedAmount: 0,
                send(data) {
                  bus.postMessage(data);
                },
              });
              this.bus = bus;
              bus.onmessage = ({ data }) => {
                if (data?.connected) {
                  ch.readyState = "open";
                  this.ondatachannel({ channel: ch });
                } else if (data === null) ch.onclose();
                else ch.onmessage({ data });
              };
              return ch;
            }
            async setRemoteDescription(d) {
              this.remote = d;
              for (const track of demoStream(
                location.hash ? "Eli" : "Mira",
              ).getTracks())
                this.ontrack({ track });
              if (d.type === "answer") {
                this.ch.readyState = "open";
                this.bus.postMessage({ connected: true });
                this.ch.onopen();
              }
            }
            async createOffer() {
              return { type: "offer", sdp: "a=candidate:test" };
            }
            async createAnswer() {
              return { type: "answer", sdp: "a=candidate:test" };
            }
            async setLocalDescription(description) {
              this.localDescription = description;
              if (this.remote) this.createDataChannel();
            }
            close() {
              this.bus?.postMessage(null);
              this.bus?.close();
            }
          };
        }
        window.__TAURI_INTERNALS__ = {
          invoke: async (cmd, args) => {
            const output = await window.ipc(
              cmd,
              args instanceof ArrayBuffer
                ? Array.from(new Uint8Array(args))
                : args,
            );
            return cmd === "clip_render"
              ? Uint8Array.from(atob(output), (x) => x.charCodeAt(0)).buffer
              : output;
          },
        };
      }, !!process.env.MDT_SIMULATE_RTC);
      if (liveRelay && link.startsWith(liveRelay.base + "/")) {
        const open = p.getByRole("link", { name: "Open in MDT" });
        assert(
          (await open.getAttribute("href")) ===
            link.replace("https://", "mdt://join/"),
          "Native handoff did not preserve the invitation",
        );
      } else await p.addScriptTag({ type: "module", content: script });
      return p;
    }
    const host = await room("https://clips.test/");
    const click = (page, name) => page.getByRole("button", { name }).click();
    await click(host, "Host a call");
    await host.getByRole("button", { name: "Create invite" }).waitFor();
    assert.equal(events.length, 0, "No invitation before preview confirmation");
    await host.getByLabel("Your name").fill("Eli");
    await click(host, "Turn camera off");
    await click(host, "Turn camera on");
    await click(host, "Create invite");
    if (process.env.MDT_EXPECT_NO_ICE) {
      await host.getByText(/No network route/).waitFor();
      assert.deepEqual(pageErrors, []);
      assert.equal(events.length, 0);
      console.log(
        "No ICE candidates: stopped before publishing an unusable invitation",
      );
      return;
    }
    const guest = await room(
      (await host.getByLabel("Private call link").inputValue()).replace(
        /^https:\/\/tracker\.mdt\.sh\//,
        process.env.MDT_NATIVE_GUEST
          ? "https://clips.test/"
          : "https://tracker.mdt.sh/",
      ),
    );
    await click(guest, "Join call");
    await guest.getByRole("button", { name: "Enter room" }).waitFor();
    assert.equal(events.length, 1, "No answer before guest confirmation");
    await guest.getByLabel("Your name").fill("Mira");
    await click(guest, "Enter room");
    await host.getByText("Mira", { exact: true }).waitFor();
    await guest.getByText("Eli", { exact: true }).waitFor();
    const move = host.getByRole("button", {
      name: "Move self view to another corner",
    });
    await move.press("ArrowLeft");
    assert.match(
      await host.locator(".call-feed").first().getAttribute("data-corner"),
      /-left$/,
    );
    await click(host, "Hide self view");
    assert(
      await host
        .locator(".call-feed")
        .first()
        .evaluate(
          (e) => e.querySelector("video").srcObject.getVideoTracks()[0].enabled,
        ),
    );
    await click(host, "Show self view");
    await click(host, "Side by side");
    assert.equal(await move.count(), 0);
    await click(host, "Spotlight your friend");
    await move.waitFor();
    await click(host, "Focus mode");
    await host.keyboard.press("Escape");
    assert.equal(await host.locator(".take-screen").count(), 0);
    await click(host, "Request recording");
    await click(guest, "Keep off record");
    await click(host, "Transcribe");
    await host.getByText("Transcript on").waitFor();
    assert.equal(captioned, 0);
    await click(host, "Request recording");
    assert(!simulateRelayFailure, "Host recovered from a failed tracker poll");
    assert(!fs.existsSync(source));
    await click(guest, "Allow recording");
    await guest.waitForTimeout(2100);
    await click(guest, "Save that bit");
    await host.getByText(/Save that bit · 1/).waitFor();
    await click(host, "Close transcript");
    assert.equal(await host.locator(".call-journal").count(), 0);
    await host.getByRole("button", { name: "Transcript", exact: true }).click();
    await host.locator(".call-journal").waitFor();
    await click(host, "Stop recording");
    await click(host, "Ask to generate drafts");
    await click(guest, "Decline");
    await host.getByText(/Analysis declined/).waitFor();
    assert.equal(analyzed, 0);
    await click(host, "Ask to generate drafts");
    await click(guest, "Allow analysis");
    await host.getByText("A test note").waitFor();
    assert.equal(analyzed, 1);
    assert(captioned > 0);
    assert.equal(await guest.getByText("A test note").count(), 0);
    await host
      .getByLabel("Account and audience")
      .fill("Both friends · private");
    await click(host, "Apply changes");
    await click(host, "Share preview");
    await click(guest, "Approve this version");
    await click(host, "Approve this version");
    await host.getByText(/2 of 2 approved/).waitFor();
    await guest.getByLabel("Caption and credits").fill("edited");
    await click(guest, "Apply changes");
    await host.getByText("Share preview with guest").waitFor();
    assert.equal(await host.getByText("Export MP4").count(), 0);
    await click(host, "Share preview");
    await guest.getByText(/0 of 2 approved/).waitFor();
    await click(guest, "Approve this version");
    await click(host, "Approve this version");
    await click(host, "Export MP4");
    await host.getByText("Saved MP4").waitFor();
    assert(exported);
    assert.deepEqual(pageErrors, []);
    const streams = JSON.parse(
      execFileSync("ffprobe", [
        "-v",
        "error",
        "-show_streams",
        "-of",
        "json",
        clip,
      ]),
    ).streams;
    assert.deepEqual(
      streams.map((s) => s.codec_name),
      ["h264", "aac"],
    );
    assert.equal(nativeGuestRequests >= 2, !!process.env.MDT_NATIVE_GUEST);
    await click(guest, "End call");
    await host.getByText("Call ended").waitFor();
    console.log(
      "Two-client call, capture, bookmark, review, approval reset, MP4 and hangup passed",
    );
  } finally {
    await browser.close();
    fs.rmSync(dir, { recursive: true, force: true });
  }
}
test().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
