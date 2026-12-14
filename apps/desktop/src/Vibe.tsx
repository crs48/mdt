import { feedPrompt, pretty, type Recipe, type Proposal } from "./Morning";
import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";
import {
  Button,
  Field,
  FieldLabel,
  Input,
  Textarea,
  SegmentedControl,
  SegmentedControlItem,
  Tabs,
  TabsList,
  TabsTab,
  TabsPanel,
} from "./components/ui";
import {
  chat,
  extractView,
  type Config,
  type Message,
  type Snapshot,
} from "./vibe-client";

export default function Vibe({
  mobile = false,
  feedMode,
  setFeedMode,
  onProposal,
}: {
  mobile?: boolean;
  feedMode: boolean;
  setFeedMode: (v: boolean) => void;
  onProposal: (p: Proposal) => void;
}) {
  const [snapshot, setSnapshot] = useState<Snapshot>();
  const [messages, setMessages] = useState<Message[]>([]);
  const [code, setCode] = useState("");
  const [prompt, setPrompt] = useState("");
  const [models, setModels] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const [connecting, setConnecting] = useState(false);
  const [error, setError] = useState("");
  const [activity, setActivity] = useState("");
  const [tab, setTab] = useState("chat");
  const controller = useRef<AbortController | null>(null);
  const chatLog = useRef<HTMLDivElement>(null);
  const followOutput = useRef(true);
  useEffect(() => {
    const log = chatLog.current;
    if (log && followOutput.current) log.scrollTop = log.scrollHeight;
  }, [messages]);
  const saveQueue = useRef<Promise<unknown>>(Promise.resolve());
  const ready = useRef(false);
  useEffect(() => {
    let active = true;
    void invoke<Snapshot>("vibe_snapshot")
      .then((value) => {
        if (active) {
          setSnapshot(value);
          setMessages(value.workspace.messages);
          setCode(value.workspace.code);
          ready.current = true;
        }
      })
      .catch((e) => setError(String(e)));
    return () => {
      active = false;
      controller.current?.abort();
    };
  }, []);
  useEffect(() => {
    if (!ready.current) return;
    const timer = setTimeout(() => {
      saveQueue.current = saveQueue.current
        .catch(() => undefined)
        .then(() =>
          invoke("vibe_save_workspace", {
            workspace: { messages: messages.slice(-80), code },
          }),
        );
      void saveQueue.current.catch((e) =>
        setError(`Could not save workspace: ${e}`),
      );
    }, 400);
    return () => clearTimeout(timer);
  }, [messages, code]);
  const configure = (patch: Partial<Config>) =>
    setSnapshot((value) =>
      value ? { ...value, config: { ...value.config, ...patch } } : value,
    );
  async function connect() {
    if (!snapshot) return;
    setConnecting(true);
    setError("");
    try {
      await invoke("vibe_configure", { config: snapshot.config });
      const found = await invoke<string[]>("vibe_models");
      setModels(found);
      if (!found.length)
        throw new Error(
          "No models found. Download a chat model in your local server first.",
        );
      if (!snapshot.config.model) {
        const model = found.find((name) => !/embed/i.test(name));
        if (model) configure({ model });
      }
      setActivity(`${found.length} models available`);
    } catch (e) {
      setError(String(e));
    } finally {
      setConnecting(false);
    }
  }
  async function send() {
    if (!snapshot || !prompt.trim() || busy) return;
    followOutput.current = true;
    const user: Message = { role: "user", content: prompt.trim() };
    const history = [...messages, user].slice(-30);
    setMessages([...history, { role: "assistant", content: "" }]);
    setPrompt("");
    setBusy(true);
    setError("");
    setActivity("Thinking…");
    const abort = new AbortController();
    controller.current = abort;
    let answer = "";
    try {
      await invoke("vibe_configure", { config: snapshot.config });
      const base = feedMode
        ? await invoke<Recipe>("morning_recipe")
        : undefined;
      const input = base
        ? [
            ...history.slice(0, -1),
            { ...user, content: feedPrompt(base) + "\n" + user.content },
          ]
        : history;
      answer = await chat(
        snapshot,
        input,
        abort.signal,
        (text) => {
          answer = text;
          setMessages([...history, { role: "assistant", content: text }]);
        },
        setActivity,
        (html) => {
          setCode(html);
        },
      );
      if (base && !abort.signal.aborted) {
        const draft = answer.match(/```mdt-feed\s*([\s\S]*?)```/i);
        if (draft && pretty(draft[1]) !== pretty(base.plan)) onProposal({ base, plan: draft[1].trim() });
      }
      const html = extractView(answer);
      if (html) setCode(html);
      if (!answer)
        setMessages([
          ...history,
          {
            role: "assistant",
            content:
              "The model finished without text. Check the View tab for any generated code.",
          },
        ]);
      setActivity("Finished");
    } catch (e) {
      setActivity(abort.signal.aborted ? "Stopped" : "Failed");
      setError(abort.signal.aborted ? "Generation stopped." : String(e));
      if (!answer) setMessages(history);
    } finally {
      setBusy(false);
      controller.current = null;
    }
  }
  async function preview() {
    try {
      setError("");
      await invoke("vibe_configure", { config: snapshot?.config });
      await invoke("vibe_open_preview", { code });
    } catch (e) {
      setError(String(e));
    }
  }
  async function exportView() {
    try {
      if (mobile) {
        await invoke("mobile_export", { content: { kind: "view", code } });
        return;
      }
      const path = await save({
        defaultPath: "mdt-view.html",
        filters: [{ name: "HTML view", extensions: ["html"] }],
      });
      if (path) await invoke("vibe_export_view", { path, code });
    } catch (e) {
      setError(String(e));
    }
  }
  if (!snapshot)
    return (
      <section className="panel">
        <p role="status">Loading Vibe…</p>
        {error ? <p role="alert">{error}</p> : null}
      </section>
    );
  const { config } = snapshot;
  return (
    <section className="vibe">
      <details
        className="vibe-settings"
        open={!config.model && config.provider === "local"}
      >
        <summary>
          Model & data{" "}
          <span className="muted">
            {config.provider === "local"
              ? config.model || "Connect a local model"
              : config.provider === "codex"
                ? "Codex CLI"
                : "Claude Code"}
          </span>
        </summary>
        <SegmentedControl
          aria-label="Model provider"
          value={config.provider}
          onValueChange={(value) => {
            if (!busy)
              configure({
                provider: value as Config["provider"],
                model: "",
                cli_path: "",
              });
          }}
        >
          <SegmentedControlItem value="local">Local model</SegmentedControlItem>
          <SegmentedControlItem value="codex" disabled={mobile}>
            Codex
          </SegmentedControlItem>
          <SegmentedControlItem value="claude" disabled={mobile}>
            Claude
          </SegmentedControlItem>
        </SegmentedControl>
        {mobile ? (
          <p className="small">
            Use a model server on your phone or another device you control. For
            a computer on your Wi-Fi, enter its network address; localhost means
            this phone. Codex and Claude CLI adapters require desktop.
          </p>
        ) : null}
        {config.provider === "local" ? (
          <>
            <Field>
              <FieldLabel>Model API address</FieldLabel>
              <Input
                value={config.endpoint}
                onValueChange={(endpoint) => configure({ endpoint })}
                disabled={busy}
              />
            </Field>
            <label className="onboarding-check">
              <input
                type="checkbox"
                checked={config.allow_lan ?? false}
                disabled={busy}
                onChange={(event) =>
                  configure({ allow_lan: event.target.checked })
                }
              />
              Allow a model on my local network
            </label>
            {config.allow_lan ? (
              <p className="small">
                Enter the private IP of a device you trust. Chat and selected
                MDT data go to that device; HTTP is unencrypted.
              </p>
            ) : null}
            <Button disabled={busy || connecting} onClick={connect}>
              {connecting ? "Connecting…" : "Find models"}
            </Button>
            {models.length ? (
              <div className="model-list">
                {models.map((model) => (
                  <Button
                    key={model}
                    disabled={busy}
                    onClick={() => configure({ model })}
                  >
                    {model}
                  </Button>
                ))}
              </div>
            ) : null}
          </>
        ) : (
          <>
            <p className="small">
              Uses your installed{" "}
              {config.provider === "codex" ? "Codex" : "Claude Code"} CLI and
              its sign-in. Your chat and a snapshot of recent posts go to its
              configured provider. Native tools are disabled for this chat.
            </p>
            <Field>
              <FieldLabel>CLI executable</FieldLabel>
              <Input
                disabled={busy}
                value={config.cli_path}
                onValueChange={(cli_path) => configure({ cli_path })}
                placeholder={
                  (config.provider === "codex"
                    ? snapshot.codex_path
                    : snapshot.claude_path) || "Absolute path to installed CLI"
                }
              />
            </Field>
          </>
        )}
        <Field>
          <FieldLabel>
            Model{" "}
            {config.provider !== "local" ? "(blank uses CLI default)" : ""}
          </FieldLabel>
          <Input
            disabled={busy}
            value={config.model}
            onValueChange={(model) => configure({ model })}
            placeholder={
              config.provider === "local"
                ? "Choose an installed chat model"
                : "Provider default"
            }
          />
        </Field>
        <Field>
          <FieldLabel>Posts available to AI and views</FieldLabel>
          <p className="small">
            Changing scope starts a fresh chat and clears the view.
          </p>
          <SegmentedControl
            aria-label="Data access"
            value={config.include_private ? "all" : "public"}
            onValueChange={(value) => {
              if (!busy) {
                configure({ include_private: value === "all" });
                setMessages([]);
                setCode("");
              }
            }}
          >
            <SegmentedControlItem value="public">
              Public posts
            </SegmentedControlItem>
            <SegmentedControlItem value="all">
              Include local imports
            </SegmentedControlItem>
          </SegmentedControl>
        </Field>
        {config.provider === "local" ? (
          <Field>
            <FieldLabel>Data tools</FieldLabel>
            <SegmentedControl
              aria-label="Data tools"
              value={config.tools ? "on" : "off"}
              onValueChange={(value) => {
                if (!busy) configure({ tools: value === "on" });
              }}
            >
              <SegmentedControlItem value="on">Enabled</SegmentedControlItem>
              <SegmentedControlItem value="off">Chat only</SegmentedControlItem>
            </SegmentedControl>
            <p className="small">
              Turn off tools if your model does not support function calling.
            </p>
          </Field>
        ) : null}
        <Button
          disabled={busy}
          onClick={async () => {
            try {
              await invoke("vibe_configure", { config });
              setActivity("Settings saved");
            } catch (e) {
              setError(String(e));
            }
          }}
        >
          Save settings
        </Button>
      </details>
      <Tabs value={tab} onValueChange={(value) => setTab(value || "chat")}>
        <TabsList aria-label="Vibe workspace">
          <TabsTab value="chat">Chat</TabsTab>
          <TabsTab value="view">View{code ? " · Draft" : ""}</TabsTab>
        </TabsList>
        <TabsPanel value="chat" keepMounted>
          <div
            ref={chatLog}
            onScroll={() => {
              const log = chatLog.current;
              if (log)
                followOutput.current =
                  log.scrollHeight - log.clientHeight - log.scrollTop < 60;
            }}
            className="vibe-chat"
            aria-label="Conversation"
            aria-busy={busy}
          >
            {!messages.length ? (
              <div className="vibe-empty">
                <h2>Make something with your posts.</h2>
                <p>
                  Ask about your history, find connections, or build a view of
                  your network.
                </p>
                <p className="small">
                  Works with posts on this device, including peers you’ve
                  synced. Chat stays here; connected providers receive the
                  context you choose.
                </p>
                <Button
                  onClick={() =>
                    setPrompt(
                      "Count the posts in my library and tell me which data you can access.",
                    )
                  }
                >
                  Explore my library
                </Button>
                <Button
                  onClick={() =>
                    setPrompt(
                      "Build a simple black and white HTML timeline of my posts, using window.mdt.search with pagination.",
                    )
                  }
                >
                  Build a timeline
                </Button>
              </div>
            ) : (
              messages.map((message, index) => (
                <article key={index} className={`vibe-message ${message.role}`}>
                  <strong>
                    {message.role === "user" ? "You" : "Assistant"}
                  </strong>
                  <div className="vibe-message-text">
                    {message.content || "Thinking…"}
                  </div>
                </article>
              ))
            )}
          </div>
          <div className="vibe-compose">
            <Textarea
              aria-label="Message to AI"
              value={prompt}
              onValueChange={setPrompt}
              placeholder={
                feedMode
                  ? "How should Morning change?"
                  : "Ask about your posts or describe a view…"
              }
              disabled={busy}
              maxLength={16000}
              onKeyDown={(e) => {
                if ((e.metaKey || e.ctrlKey) && e.key === "Enter") {
                  e.preventDefault();
                  void send();
                }
              }}
            />
            <div className="vibe-actions">
              <Button
                variant={feedMode ? "secondary" : "ghost"}
                disabled={busy}
                aria-pressed={feedMode}
                onClick={() => setFeedMode(!feedMode)}
              >
                {feedMode ? "Editing Morning" : "Edit Morning"}
              </Button>
              <Button
                variant="ghost"
                disabled={busy || !messages.length}
                onClick={() => {
                  setMessages([]);
                  setActivity("");
                  setError("");
                }}
              >
                New chat
              </Button>
              <span className="small" role="status">
                {activity}
              </span>
              {busy ? (
                <Button key="stop" onClick={() => controller.current?.abort()}>
                  Stop
                </Button>
              ) : (
                <Button
                  key="send"
                  variant="primary"
                  onClick={send}
                  disabled={
                    !prompt.trim() ||
                    (config.provider === "local" && !config.model)
                  }
                >
                  Send
                </Button>
              )}
            </div>
          </div>
        </TabsPanel>
        <TabsPanel value="view" keepMounted>
          <div className="vibe-editor">
            <p className="small">
              Edit the HTML and open a preview to iterate. Views can read the
              selected posts through <code>window.mdt</code>; they cannot
              publish, read files, or access the internet.
            </p>
            <Textarea
              className="view-code"
              aria-label="View HTML"
              value={code}
              onValueChange={setCode}
              maxLength={128 * 1024}
              spellCheck={false}
              placeholder="Your generated HTML will appear here. You can also paste a view."
            />
            <div className="vibe-actions">
              <Button
                variant="primary"
                disabled={!code.trim()}
                onClick={preview}
              >
                Open / refresh preview
              </Button>
              <Button disabled={!code.trim()} onClick={exportView}>
                Export HTML
              </Button>
            </div>
            <p className="small">
              Exported HTML uses MDT’s data API and needs MDT to load posts.
            </p>
          </div>
        </TabsPanel>
      </Tabs>
      {error ? (
        <p className="vibe-error" role="alert">
          {error}
        </p>
      ) : null}
    </section>
  );
}
