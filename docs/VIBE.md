# Vibe

Open **New AI chat** in the bottom right or from Quick actions. Each conversation has its own messages, composer, generated HTML and pending reply. Hover over the stack to spread the avatars apart. Hover over an avatar to read recent messages, then click or tap to continue. Minimize a chat to leave it running.

Use **Chat layout** in the desktop chat header to choose **Auto**, **Dock right**, or **Float**. Auto reserves space beside the feed at 1,120 pixels or wider. Dock right also works down to 1,000 pixels. Below that width chat floats until the window widens again. The app remembers your choice across chats and restarts.

While a reply is pending, a muted status line shows the provider, attached context, elapsed time and current activity. Steps come from MDT actions and provider events. Some providers only report a wait and a final answer. Expand the activity line to see recent steps while a reply is in progress. Reduced motion turns off the shimmer. Activity labels never contain raw tool output or private reasoning.

Scroll up to read older messages while a response streams. The down arrow returns to the latest message. Copy controls on individual drafts and code blocks copy just that text. Shift+Enter inserts a line break.

The first five words of your prompt become the local title. Only **Refresh name with AI** sends a separate naming request. It includes up to six regular messages, truncated to 1,200 characters each, and omits context labels, feedback and diagnostics. You can also rename a chat locally.

## Chat history

Open **Chat history** in the chat header. Search message text, draft previews and titles, or filter by **Active** and **Archived**. Conversations are grouped by the last message date. Older chats without a date appear under **Earlier chats**. The avatar stack shows up to 24 active chats. Archiving removes a chat from the stack and keeps it searchable. Restore it from history or resume by sending a regular prompt. Delete permanently removes the chat from the current workspace.

History is local to this profile. The workspace has a 64 MiB safety limit. A failed save displays a warning. Previously discarded messages cannot be recovered. A regular model request uses up to 29 prior conversation messages. Archiving does not send any messages to a provider.

## Writing posts and replies

Choose **Draft a post** in a new chat or **Ask Vibe** in the individual editor. In a conversation, the sparkle beside **Reply** opens both the reply editor and a new writing chat for that message. Nothing goes to the model until you send. Edit the prefilled prompt to change how much of an existing draft to send. It starts with up to 8,800 characters of the draft.

Replies open directly below the selected message in the conversation or reading pane. Cancel a reply to keep its draft for this session. When quoting, your words appear above the original in both Write and Preview. The counter tracks the 280-character text cutoff for each post. MDT applies its X cross-post character weights to the Markdown, counting emoji clusters as two and URLs at their full length. Longer text can still be published and expanded using **Show more**. Media has a separate collapse rule.

The removable **Thread** chip includes the target and up to seven available ancestors in reading order, with at most 2,000 characters of text per post. Private imports follow your data settings. Before each send MDT checks each selected post ID against the current library permissions. Automatic excerpts include only the display name and body text. Removing the chip stops further attachment but earlier answers may still mention those posts.

The suggestion row sits directly above the message box. Tap a prompt to send its exact text immediately. Scroll sideways for more suggestions or type your own message. The row hides while you type. Vibe can offer several drafts. Choose **Use option 1** or **Use option 2** to preview a particular version.

**Use as post** and **Use in reply** start a draft preview. **Edit wording** asks for replacement text. Use **Continue in editor** to transfer the reviewed version. Existing text stays in place unless you request **Replace current draft**. Publication, audience and cross-posting stay in the normal composer.

When you use a Vibe draft, the **AI** badge travels with the post as signed metadata. Hover or focus to see the model ID. Vibe labels requested models separately when the provider cannot confirm the ID. **Hide model** keeps the badge and omits the model and provider for that draft. **Credit the model** restores them. The credit stays out of Markdown and cross-post text. AI-drafted feedback also carries the badge.

**Include chat history** attaches up to 30 preceding messages as signed metadata. Click the badge to read the shared excerpt in the preview or on a post. Shared excerpts have a combined 12 KiB limit per post within the 16 KiB signed header. Anyone who receives the post can read its metadata. **Edit chat history** lets you replace it. Hidden instructions, attached context, tool results, local confirmations and later messages stay out. Review the text before sharing. Redaction is approximate.

## Public feedback

Send **Give feedback**, start with `/feedback`, or ask “Help me report a bug.” Vibe can ask a follow-up using a generic starter prompt. The app tries to remove identifying details, credentials, cookies and recovery phrases from your notes locally. Check the result yourself before sending. **Send to** the selected model submits the reviewed notes without previous messages, attached posts or library access. **Review post** also works without a model. **Edit feedback** lets you replace your notes. Each edit resets publication consent.

Check the preview, send **I checked for private details**, then **Publish publicly** to sign the post with your regular MDT identity. The signed metadata includes app version, platform and general screen. Use **Add stack trace** to paste diagnostics separately (up to 16 KiB after redaction). This input stays out of the model request and post body. Review the redacted result before publishing. Click **AI** or **Details** to inspect metadata. Leave secrets and security vulnerabilities out of public reports. Anyone can use `#mdt.sh/o/feedback`. **Show feedback** opens locally available reports. Normal sync rules apply.

Feedback and editor actions are saved in local history. These turns stay out of AI title generation, shared excerpts and future model context. Restarting does not restore a pending publication confirmation. Vibe handles local confirmations and previews on-device. Selecting the Feedback chip ends reporting and resumes normal chat.

## Model-generated UI

The Vercel AI SDK tool `present_options` and a fenced `mdt-ui` JSON block for text providers share a strict schema. The renderer accepts up to three short follow-up messages and three plain-text draft choices. No scripts, executable handlers, publication commands or tool permissions can be defined by a component. Generated suggestions require a user click. Only the app can advance a feedback review and publish a confirmed version.

## Context

A new chat captures its starting page. The feed chip includes excerpts from up to five posts. The selected post has a separate chip. Morning rules enable feed editing. Remove a chip with **×** to omit it from future requests. The paperclip replaces page context with the current page. Removing a chip cannot retract data already sent or remove references from earlier replies. For a clean conversation, start a new chat and remove the chips before sending.

**Attach library** enables scoped lookups for Codex, Claude and local models with tools enabled. Results can include source fields and attachment metadata. The feed’s existing search text stays out of automatic excerpts. Morning shows a local description until you choose **Summarize rules** or send a question. Library access is off in new chats. HTML previews use the configured catalog scope independently. Chats, names and view code persist in the local workspace. Each chat also saves its starting view, scroll position, search, Morning proposal and attached post IDs locally. Post excerpts are resolved from available posts when sending. Unsent messages and library access reset on restart.

## Library tools and approvals

Choose **Attach library** in a chat. Ask “Who have I exchanged replies with about community in the last six months? Show me three threads.” Vibe can search by date, read a thread and rank people by direct replies in both directions. Results cover posts on this device. Keep private imports off unless you want to share them with the selected model. The private scope also allows listing followed authors with visible public posts. Conversation counts require direct MDT reply links. Imported text alone cannot establish a two-way conversation.

Two additional permissions start off and apply only to this chat.

- **Search tracker** lets the model send search terms to the configured public tracker. Turn it on only when the query is safe to share.
- **Allow proposals** lets the model read your current Morning plan and queue a post, reply, follow, unfollow, circle invitation, peer sync, change to upload settings or a new Morning plan. Ask “Give more weight to people I've exchanged replies with.” The `reciprocal` signal requires public replies in both directions.

Choose **Pending actions** in the chat menu to review proposals from this profile, including external MCP clients. Review each action before approving or rejecting it. Circle posts are public. Invitations share a roster. Items expire after 30 minutes. For an editable post, use **Use as post** and **Continue in editor** instead of approving a queued version. Reject the old version if you change the text.

Codex and Claude request MDT tools through a series of isolated prompts. MDT validates each request against the selected permissions and sends the result back to the provider. Each turn allows up to six lookups or proposals. Results may be clipped to fit. A regular chat without library access, AI naming and feedback prompts cannot invoke these tools. Tool outputs and pending actions are separate from saved chat history. The selected provider can repeat details in its answer.

See the [shared tool reference](CLI.md#mcp) for flags, examples, approval rules and limits.

## Live feed

Try “Show posts with links” to filter loaded posts immediately. Refine the search in chat. In Morning, request a ranking change and compare the preview with the saved ranking. Review and apply to save it. Clearing the search keeps the ranking draft.

Click a chat avatar to resume its feed. Hovering only previews the conversation. Minimize to keep exploring the results, or use **Return to original context** to restore the starting filters and position. Returning leaves the chat available for later.

## Model settings

Open the model menu beneath the prompt. Search for a provider, model ID and reasoning level together (for example, `astra 6.3 medium`). Choose a level under the model or press Enter on the highlighted result. The selection saves immediately across chats. Escape closes the menu without changing the selection. Use the gear for connections and data settings.

Codex reads model IDs and supported reasoning levels from the installed CLI’s local catalog. If the catalog is unavailable, enter the exact ID manually. Claude Code accepts a typed ID and an optional effort. Default leaves the corresponding override unset.

Choose an OpenAI-compatible local endpoint, discover installed models, and select a chat model. Ollama commonly uses `http://127.0.0.1:11434/v1`; LM Studio commonly uses port 1234. Loopback HTTP(S) is the default; an explicit local-network setting also permits private IPs. Redirects and proxies are disabled, and response/context sizes are bounded. Model servers with required API keys are not supported yet. Tool support varies by model; select Chat only for models without function calling.

Codex and Claude providers invoke the installed CLI, using its own sign-in. They are not APIs into arbitrary open ChatGPT/Claude desktop windows. These CLI bridges may use cloud models: they receive the conversation and your attached context. Their native tools and ambient MCP/plugin configuration are disabled for this operation. Compatibility must be checked against the installed CLI version.

Public local/replicated posts are the default data scope. Include local imports only when you want that history in the selected model's context. Changing scope detaches context from all chats. Existing messages and saved view code remain. Queries exclude blocked authors. Private contacts, identity keys, tokens, drafts, and arbitrary files are never AI tools. External clients can use the [same catalog through MCP](CLI.md#mcp).

```mermaid
flowchart LR
  Chat[Vibe chat] --> Agent[Vercel AI SDK]
  Agent --> Native[Bounded native model transport]
  Native --> Model[Loopback model server]
  Agent --> Read[Scoped catalog]
  Agent -->|Opt in| Queue[Pending actions]
  Queue -->|User approval| API[MDT API]
  Agent --> Draft[HTML draft]
  Draft -->|user opens preview| View[Isolated view window]
  View --> Read
```

Generated views run only after Open / refresh preview. The separate window has no Tauri capabilities; an additional native command guard rejects all app commands outside the main window. Its response CSP allows inline HTML/CSS/JavaScript and read-only MDT queries, while blocking network, frames, workers, external resources, form submission, and native/file access. Navigation and new windows are blocked. Exported HTML is a source artifact; it needs MDT's bridge to retrieve posts.

The view API is `window.mdt.search({text,author,limit,cursor})`, `window.mdt.read(id)`, and `window.mdt.stats()`. Search is paginated, returns `{posts,next}`, and truncates long bodies. Read returns the full body. Build with `textContent` for untrusted post text. Do not interpolate posts into HTML. Views cannot install native extensions; a privileged plugin system is future work.

HTML previews can only search local data. They have no access to tracker searches or action proposals. Chat transcripts and view source are saved locally; a connected model provider receives only the configured request context. Signatures establish the signing key and content integrity, not factual truth.

## Visualize a poll report

Choose **Public posts** before pasting the [example HTML](../examples/vibe/poll-reports.html) into **Vibe → View**, then choose **Open / refresh preview**. It displays one peer’s snapshot as bars or a table. A browser outside MDT shows labeled sample data.

Both search and read expose the v5 fields `post.interaction` and `post.reply_to` directly. Ordinary posts can have a null interaction. A reply points to the exact parent post ID.

| Interaction kind | What a view can display |
| --- | --- |
| `question` | The signed `prompt`, shared or independent `scope`, optional `reuse_of` reference, response `mode` and ordered `options` |
| `answer` | The selected `choice_ids` for a poll, the `profile` flag and the readable body |
| `poll_report` | One device’s `respondents`, `counts` by option ID, `unresolved`, `scope` and covered `question_ids` |

The example searches for the native report heading in pages of up to 20 candidates. It keeps public `poll_report` interactions, reads the selected report and follows `reply_to` to the public question. It pairs each question option with `counts[option.id]`. For a shared poll it shows how many posts the reporter included. Expand the ID list to inspect coverage. An independent poll covers only its parent. If the question is unavailable, the view shows the IDs. The view reads the prompt, labels and totals from the typed fields. It fetches only the selected report and its parent, leaving validation of the full list to the native app.

The bridge exposes neither native tally queries nor signature checks. To check the signer and question, use **Questions → Poll reports → Compare totals** with a trusted signing key and the report ID. Keep snapshots separate because two devices can count the same voters.

## Models from a phone

Mobile retains Vibe chat, data tools, and generated views. Enable **Allow a model on my local network** to connect to a computer you control by private IPv4 or unique-local IPv6 address. The default remains loopback only; public hosts, link-local addresses, embedded credentials, and redirects remain disallowed. HTTP traffic is unencrypted. Codex and Claude executable adapters require desktop. See [mobile validation](MOBILE.md).

## Chat components

The desktop app includes local adaptations of [AI Elements](https://elements.ai-sdk.dev/components) in `components/ai-elements` and [shadcn/ui](https://ui.shadcn.com/docs/components) in `components/shadcn`. Both directories contain the respective license notices. The components use MDT theme tokens and the app's existing Tailwind setup.

Chat state, permissions and submission stay in Vibe. Context attachments are references to MDT content. Pasting a file never uploads it. The model may provide validated draft choices and suggested text through the existing schema. Markdown and fenced code render as text, and HTML previews still open through the native isolated preview command.
