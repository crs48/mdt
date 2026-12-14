# Vibe

Open **New AI chat** in the bottom right or from Quick actions. Each conversation has its own messages, composer, generated HTML and pending reply. Hover over the stack to spread the avatars apart. Hover over an avatar to read recent messages, then click or tap to continue. Minimize a chat to leave it running.

The selected model receives a separate naming request with the first prompt. Open the title menu to rename the chat, ask the model to refresh its name from recent messages and context labels, open its HTML view, or delete the chat locally. If naming fails, the first few words serve as the title.

## Writing posts and replies

Choose **Draft a post** in a new chat or **Ask Vibe** in the individual editor. In a conversation, the sparkle beside **Reply** opens both the reply editor and a new writing chat for that message. Nothing goes to the model until you send. Edit the prefilled prompt to change how much of an existing draft to send. It starts with up to 8,800 characters of the draft.

The removable **Thread** chip includes the target and up to seven available ancestors in reading order, with at most 2,000 characters of text per post. Private imports follow your data settings. Thread excerpts are held in memory for that chat. Removing the chip stops further attachment but earlier answers may still mention those posts.

Refine the wording in chat. Suggestions such as **Shorter** fill in the message box so you can change the request before sending. Choose **Use as post** or **Use in reply** on the response you prefer. Options expand under the message. Edit it, then choose **Continue in editor**. Existing text stays in place unless you choose to replace it. You control publication, audience and cross-posting in the normal composer.

Two independent options add visible Markdown to your draft. Both start off.

- **Credit** names the provider and model for the selected answer when available. A requested model may be an alias. If the provider supplies no ID and none was configured, Vibe says the ID is unavailable. The credit is editable, not a verified signature from the model.
- **Include chat history** adds an editable excerpt of up to 30 preceding visible messages used for the answer. The excerpt leaves out hidden instructions, attachments, tool results and later messages. Review the text for sensitive details before sharing. Redaction is approximate.

## Public feedback

Choose **Give feedback** in a new chat or the chat title menu. Start a message with `/feedback` or “Help me report a bug” to start giving feedback in the same conversation. The Feedback chip keeps earlier messages out of your report. Select it to discard the report and resume ordinary chat. Ordinary chat messages follow the chat context settings below.

Use the regular message box to describe the issue or add details. Each message is redacted locally. Check the result before selecting **Send to** your chosen model. Use **Edit** to replace the notes in the same input. Feedback turns are temporary and excluded from saved chat history. The request excludes chat history, attached posts, files and library tools. **Review post** works without a model. Check both previews for details the automatic filters missed, including names, locations and identifying circumstances. Leave security vulnerabilities and secrets out of public reports.

**Publish publicly** signs the reviewed text with your regular MDT identity. It includes the app version, desktop or mobile, and the general screen. Anyone can use the public tag `#mdt.sh/o/feedback`. Select the tag in the editor to browse locally available reports. The usual MDT sync and replication rules apply. A post does not guarantee delivery to a maintainer.

## Context

A new chat captures its starting page. The feed chip includes excerpts from up to five posts. The selected post has a separate chip. Morning rules enable feed editing. Remove a chip with **×** to omit it from future requests. The paperclip replaces page context with the current page. Removing a chip cannot retract data already sent or remove references from earlier replies. For a clean conversation, start a new chat and remove the chips before sending.

**Attach library** gives the CLI a bounded snapshot or lets a local model use enabled catalog tools. Library access is off in new chats. HTML previews use the configured catalog scope independently. Chats, names and view code persist in the local workspace. Each chat also saves its starting view, scroll position, search, Morning proposal and attached post IDs locally. Post excerpts are resolved from available posts when sending. Unsent messages and library access reset on restart.

## Live feed

Try “Show posts with links” to filter loaded posts immediately. Refine the search in chat. In Morning, request a ranking change and compare the preview with the saved ranking. Review and apply to save it. Clearing the search keeps the ranking draft.

Click a chat avatar to resume its feed. Hovering only previews the conversation. Minimize to keep exploring the results, or use **Return to original context** to restore the starting filters and position. Returning leaves the chat available for later.

## Model settings

Choose an OpenAI-compatible local endpoint, discover installed models, and select a chat model. Ollama commonly uses `http://127.0.0.1:11434/v1`; LM Studio commonly uses port 1234. Loopback HTTP(S) is the default; an explicit local-network setting also permits private IPs. Redirects and proxies are disabled, and response/context sizes are bounded. Model servers with required API keys are not supported yet. Tool support varies by model; select Chat only for models without function calling.

Codex and Claude providers invoke the installed CLI, using its own sign-in. They are not APIs into arbitrary open ChatGPT/Claude desktop windows. These CLI bridges may use cloud models: they receive the conversation and your attached context. Their native tools and ambient MCP/plugin configuration are disabled for this operation. Compatibility must be checked against the installed CLI version.

Public local/replicated posts are the default data scope. Include local imports only when you want that history in the selected model's context. Changing scope detaches context from all chats. Existing messages and saved view code remain. Queries exclude blocked authors. Private contacts, identity keys, tokens, drafts, and arbitrary files are never AI tools. MCP offers the same read-only catalog to external clients; see [CLI](CLI.md).

```mermaid
flowchart LR
  Chat[Vibe chat] --> Agent[Vercel AI SDK]
  Agent --> Native[Bounded native model transport]
  Native --> Model[Loopback model server]
  Agent --> Read[Read-only scoped catalog]
  Agent --> Draft[HTML draft]
  Draft -->|user opens preview| View[Isolated view window]
  View --> Read
```

Generated views run only after Open / refresh preview. The separate window has no Tauri capabilities; an additional native command guard rejects all app commands outside the main window. Its response CSP allows inline HTML/CSS/JavaScript and read-only MDT queries, while blocking network, frames, workers, external resources, form submission, and native/file access. Navigation and new windows are blocked. Exported HTML is a source artifact; it needs MDT's bridge to retrieve posts.

The view API is `window.mdt.search({text,author,limit,cursor})`, `window.mdt.read(id)`, and `window.mdt.stats()`. Search is paginated, returns `{posts,next}`, and truncates long bodies. Read returns the full body. Build with `textContent` for untrusted post text. Do not interpolate posts into HTML. Views cannot install native extensions; a privileged plugin system is future work.

Only synced data is searchable. The UI must not imply access to every device on the global P2P network. Chat transcripts and view source are saved locally; a connected model provider receives only the configured request context. Signatures establish the signing key and content integrity, not factual truth.

## Models from a phone

Mobile retains Vibe chat, data tools, and generated views. Enable **Allow a model on my local network** to connect to a computer you control by private IPv4 or unique-local IPv6 address. The default remains loopback only; public hosts, link-local addresses, embedded credentials, and redirects remain disallowed. HTTP traffic is unencrypted. Codex and Claude executable adapters require desktop. See [mobile validation](MOBILE.md).
