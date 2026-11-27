# Vibe

Vibe is an optional, lazy-loaded workspace for chatting about local MDT data and drafting interactive HTML views. It follows the app's monochrome UI. The local API adapter uses Vercel AI SDK's tool loop; its tools can search/read posts, count the library, and draft a view. They cannot publish or execute shell commands.

Choose an OpenAI-compatible local endpoint, discover installed models, and select a chat model. Ollama commonly uses `http://127.0.0.1:11434/v1`; LM Studio commonly uses port 1234. Loopback HTTP(S) is the default; an explicit local-network setting also permits private IPs. Redirects and proxies are disabled, and response/context sizes are bounded. Model servers with required API keys are not supported yet. Tool support varies by model; select Chat only for models without function calling.

Codex and Claude providers invoke the installed CLI, using its own sign-in. They are not APIs into arbitrary open ChatGPT/Claude desktop windows. These CLI bridges may use cloud models: they receive the conversation and a bounded recent-post snapshot. Their native tools and ambient MCP/plugin configuration are disabled for this operation. Compatibility must be checked against the installed CLI version.

Public local/replicated posts are the default data scope. Include local imports only when you want that history in the selected model's context. Changing scope starts a new chat and clears the view. Queries exclude blocked authors. Private contacts, identity keys, tokens, drafts, and arbitrary files are never AI tools. MCP offers the same read-only catalog to external clients; see [CLI](CLI.md).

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
