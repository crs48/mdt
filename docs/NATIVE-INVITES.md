# Joining a call or shared draft

Use **Clips → Host a call** or **Write together → Copy invite link**. Send the HTTPS link privately. Anyone with it can try to join. The first guest to enter takes the call slot. Drafts support multiple writers.

Opening a link loads the tracker's web client. It asks the browser to open MDT. Some browsers require a click on **Open in MDT** or confirmation in a system prompt. The page also supports joining directly in the browser. If the desktop app is already running, it brings the main window forward. You can also paste the complete invitation on the Clips welcome screen.

The desktop app checks the invitation against the configured tracker, pre-fills the local display name and waits for confirmation. Display names are editable labels, not proof of identity. Opening a link alone does not activate the camera or microphone. Choose **Join call** to preview, then **Enter room** to connect. For a draft, choose **Join draft** to start editing. Only the host can publish.

## Deployment and checks

Ship the bundled desktop app with the registered mdt scheme. Deploy the matching web client and POST /v1/drafts together on the same HTTPS tracker origin. The key stays in the URL fragment. Avoid logging invitations. Calls use direct WebRTC with STUN and require a viable network path. The relay stores rooms in memory, so use one process or ensure requests for each room reach the same process.

After building both clients, run these checks with Playwright, ffmpeg and ffprobe available.

- `node tests/desktop/invites.cjs` exercises startup and running app events, pasting, origin checks, editing and publishing with test IPC.
- `node tests/desktop/collab.cjs` exercises the browser guest.
- `MDT_NATIVE_GUEST=1 node tests/desktop/clips.cjs` exercises the desktop guest path. Add `MDT_SIMULATE_RTC=1` for a simulated peer connection.

To exercise the public relay, run the Public invitation smoke test workflow manually. It creates disposable rooms using synthetic media, checks both public domains, and tests native signaling and the deployed browser guest. The native test uses a simulated IPC bridge and real WebRTC. Host-side clip rendering requires FFmpeg on the host Mac.

On two devices, open an invitation with MDT closed, repeat while running, then repeat without MDT installed. Verify the web fallback, camera preview, recording consent, shared review, and host publication.
