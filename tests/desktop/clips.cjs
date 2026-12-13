// Run with playwright-core, ffmpeg and ffprobe available. Uses two pages, synthetic media,
// simulated IPC and tracker. MDT_SIMULATE_RTC=1 substitutes a local transport.
const { chromium } = require("playwright-core");
const { build } = require("vite");
const { execFileSync } = require("node:child_process");
const fs = require("node:fs");
const path = require("node:path");
const assert = require("node:assert/strict");
async function test() {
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
      ...(process.env.MDT_SINGLE_PROCESS
        ? ["--single-process", "--no-zygote"]
        : []),
    ],
  });
  try {
    const context = await browser.newContext();
    let events = [];
    function relay({ event, action }) {
      if (action === "close") events = [];
      if (event) events.push(event);
      return { base: "https://clips.test", events: [...events] };
    }
    await context.route("**/*", (r) =>
      r.request().method() === "POST"
        ? r.fulfill({ json: relay(r.request().postDataJSON()) })
        : r.fulfill({
            contentType: "text/html",
            body: '<div id="room"></div>',
          }),
    );
    let exported = false;
    await context.exposeFunction("ipc", (cmd, args) => {
      if (cmd === "clip_list") return [];
      if (cmd === "draft_exchange") return relay(args.request);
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

      p.on("pageerror", (e) => console.error(e));
      p.setDefaultTimeout(60000);
      await p.goto(link);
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
          gain.gain.value = 0.001;
          osc.connect(gain).connect(dest);
          osc.start();
          s.addTrack(dest.stream.getAudioTracks()[0]);
          return s;
        }

        navigator.mediaDevices.getUserMedia = async () =>
          demoStream(location.hash ? "Mira" : "Eli");
        if (simulate) {
          window.RTCPeerConnection = class {
            iceGatheringState = "complete";
            addTrack() {}
            createDataChannel() {
              const bus = new BroadcastChannel("test");
              const ch = (this.ch = {
                readyState: "open",
                bufferedAmount: 0,
                send(data) {
                  bus.postMessage(data);
                },
              });
              this.bus = bus;
              bus.onmessage = ({ data }) => {
                if (data === null) ch.onclose();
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
              if (d.type === "answer") this.ch.onopen();
            }
            async setLocalDescription() {
              this.localDescription = {
                type: this.remote ? "answer" : "offer",
              };
              if (this.remote) {
                this.ondatachannel({ channel: this.createDataChannel() });
                this.ch.onopen();
              }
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
      await p.addScriptTag({ type: "module", content: script });
      return p;
    }
    const host = await room("https://clips.test/");
    const click = (page, name) => page.getByRole("button", { name }).click();
    await click(host, "Host a call");
    const guest = await room(
      await host.getByLabel("Private call link").inputValue(),
    );
    await click(guest, "Join call");
    await click(host, "Request recording");
    assert(!fs.existsSync(source));
    await click(guest, "Allow recording");
    await guest.waitForTimeout(2100);
    await click(guest, "Save that bit");
    await host.getByText(/Save that bit · 1/).waitFor();
    await click(host, "Stop recording");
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
