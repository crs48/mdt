# From a conversation to a first cut

Enable [live captions](CLIPS-CAPTIONS.md) before recording. Stop the recording and stay in the call. The host can request notes from the transcript. The guest sees the selected provider and can decline. Every new request requires fresh approval. Recording permission alone never starts analysis.

## Choose where the transcript goes

- **Local model** is the default. In Vibe, select a local OpenAI-compatible server and a model with enough context for the conversation. The server needs to support nonstreaming chat completions and JSON object responses. For instance, a server on this machine might use `http://127.0.0.1:11434/v1`. MDT only accepts a loopback endpoint for Clips, even if LAN access is enabled for Vibe. Choose a model that actually runs on the device. A local proxy can forward data or log requests.
- **Codex CLI or Claude CLI** uses a locally installed executable. Sign in to that CLI separately. When Vibe is configured for the selected provider, its CLI path and model settings apply. Otherwise MDT looks for the provider's standard installation and uses its default model. The CLI can send the **full transcript** to its cloud service. Choose this only when both participants agree. There is no automatic fallback from local to cloud.

MDT submits caption text, speaker roles and times, without video, audio, post history or access to MDT tools. The notes prompt is limited to 256 KiB. If the model cannot fit the conversation, choose one with a larger context window. No model needs to be running to record, bookmark or trim manually.

## Review the results

The model suggests private notes, social post drafts, quotes and clip ranges. Quote text, attributed speaker and timestamps are taken from the selected transcript lines. A transcription error can still misquote a speaker. Listen to the audio and confirm wording and credit. Suggestions that refer to nonexistent lines or exceed two minutes are omitted.

Applying a suggested range still requires review. Approval to analyze the transcript grants no permission to publish. Only share the final version everyone agrees on.

Run the output-validation tests with `node --test tests/desktop/notes.mjs` on Node 24.
