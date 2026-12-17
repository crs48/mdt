import { useCloseRequests } from "./InviteRequests";
import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { Button, Field, FieldLabel, Input } from "./components/ui";

import { CommunityPanel, type Community } from "./Community";

import { InviteAccount, useInviteDelivery } from "./BlueskyInvites";

type Provider = "bluesky" | "x" | "substack";
export type OnboardingState = {
  community: Community;
  setup: {
    completed: boolean;
    provider?: Provider;
    imports:
      "not_requested" | "queued" | "running" | "complete" | "needs_attention";
    detail: string;
  };
  social: {
    busy: boolean;
    settings: {
      x_client_id: string;
      accounts: Partial<
        Record<"bluesky" | "x", { handle: string; id: string }>
      >;
      substack?: { title: string; url: string };
      jobs: Record<string, { imported: number; media: number; detail: string }>;
    };
  };
  network: {
    config: { enabled: boolean };
    busy: boolean;
    progress: {
      status: string;
      detail: string;
      announced: number;
      checked_at: number;
      matched: number;
      received: number;
      media_received: number;
      sync_pending: number;
    };
  };
};
export const setupRequest = <T,>(request: Record<string, unknown>) =>
  invoke<T>("network_request", { request });
const labels = { bluesky: "Bluesky", x: "X / Twitter", substack: "Substack" };

export function Onboarding({
  children,
}: {
  children: (
    state: OnboardingState | undefined,
    resume: () => void,
  ) => ReactNode;
}) {
  const [state, setState] = useState<OnboardingState>();
  const [provider, setProvider] = useState<Provider>();
  const [input, setInput] = useState("");
  const [importHistory, setImportHistory] = useState(true);
  const [operation, setOperation] = useState("");
  const [error, setError] = useState("");
  const [reopening, setReopening] = useState(false);
  const active = useRef(true);
  const account = state?.social.settings.accounts.bluesky;
  useInviteDelivery(state?.community?.bluesky, account?.id);
  useCloseRequests(
    !!state?.community?.members.includes(state.community.author),
    state?.community?.author,
    account?.id,
  );
  useEffect(() => {
    function joined() {
      setProvider("bluesky");
      setImportHistory(false);
    }
    window.addEventListener("mdt-bluesky-joined", joined);
    return () => window.removeEventListener("mdt-bluesky-joined", joined);
  }, []);
  const load = useCallback(async () => {
    const next = await setupRequest<OnboardingState>({
      method: "onboarding_status",
    });
    if (active.current) setState(next);
    return next;
  }, []);
  useEffect(() => {
    if (!isTauri()) return;
    active.current = true;
    let timer: ReturnType<typeof setTimeout>;
    async function poll() {
      let interval = 3000;
      try {
        const next = await load();
        if (
          next.setup.completed &&
          !["queued", "running"].includes(next.setup.imports) &&
          !next.network.busy &&
          next.network.progress.status !== "checking"
        )
          interval = 15000;
      } catch (error) {
        if (active.current) setError(String(error));
      }
      if (active.current) timer = setTimeout(poll, interval);
    }
    function changed() {
      void load().catch((error) => setError(String(error)));
    }
    window.addEventListener("mdt-community", changed);
    void poll();
    return () => {
      window.removeEventListener("mdt-community", changed);
      active.current = false;
      clearTimeout(timer);
    };
  }, [load]);

  if (!isTauri() || (state?.setup.completed && !reopening))
    return (
      <InviteAccount.Provider value={account}>
        {children(state, () => setReopening(true))}
      </InviteAccount.Provider>
    );
  const joining =
    state && !state.community.members.includes(state.community.author);
  const settings = state?.social.settings;
  const connected =
    provider === "substack"
      ? settings?.substack?.title
      : provider
        ? settings?.accounts[provider]?.handle
        : undefined;
  const busy = !!operation || !!state?.social.busy;
  const unavailable = provider === "x" && !settings?.x_client_id;

  async function run(label: string, task: () => Promise<void>) {
    setOperation(label);
    setError("");
    try {
      await task();
      await load();
    } catch (error) {
      setError(String(error));
    } finally {
      setOperation("");
    }
  }
  async function connect() {
    if (provider === "substack") {
      await setupRequest({
        method: "substack_connect",
        url: input.trim(),
        import_history: false,
      });
    } else {
      await invoke("connect_social", {
        platform: provider,
        handle: input.trim().replace(/^@/, ""),
      });
    }
  }
  async function finish(join: boolean) {
    await setupRequest({
      method: "onboarding_complete",
      provider: join ? provider : null,
      join_network: join,
      import_history: join && importHistory,
    });
    setReopening(false);
  }
  return (
    <main className="onboarding">
      <div className="onboarding-brand">
        MDT<span>Markdown Tweet</span>
      </div>
      <section className="onboarding-card" aria-labelledby="welcome-title">
        <p className="onboarding-eyebrow">
          {connected ? "READY WHEN YOU ARE" : "YOUR WORDS. YOUR NETWORK."}
        </p>
        <h1 id="welcome-title">
          {joining
            ? "MDT is invite-only."
            : connected
              ? "Make yourself at home."
              : "Bring your people with you."}
        </h1>
        <p className="onboarding-intro">
          {joining
            ? "Paste an invite or request one from a friend. You can also start locally and join later."
            : connected
              ? `Connected to ${labels[provider!]} as ${connected}.`
              : "Start with an account you already use. Bring your posts, find your friends, and make something your own."}
        </p>
        {!state ? (
          <p role="status">Getting your device ready…</p>
        ) : joining ? (
          <InviteAccount.Provider value={account}>
            <CommunityPanel community={state.community} />
          </InviteAccount.Provider>
        ) : !provider ? (
          <div className="onboarding-providers">
            <Button
              className="provider-choice"
              disabled={busy}
              onClick={() =>
                run("Opening your browser…", async () => {
                  setProvider("bluesky");
                  setImportHistory(false);
                  setInput("");
                  await invoke("connect_social", {
                    platform: "bluesky",
                    handle: "",
                  });
                })
              }
            >
              Create an account with Bluesky
            </Button>
            {(["bluesky", "x", "substack"] as const).map((value) => (
              <Button
                key={value}
                className="provider-choice"
                onClick={() => {
                  setProvider(value);
                  setInput("");
                  setImportHistory(value !== "x");
                  setError("");
                }}
              >
                <span className="provider-letter" aria-hidden="true">
                  {value === "x" ? "𝕏" : value === "bluesky" ? "B" : "S"}
                </span>
                <span>
                  {value === "substack"
                    ? "Bring your Substack"
                    : `Continue with ${labels[value]}`}
                  <small>
                    {value === "bluesky"
                      ? "Your handle, posts, and people"
                      : value === "x"
                        ? "Your posts and people"
                        : "Import from your publication"}
                  </small>
                </span>
                <span aria-hidden="true">→</span>
              </Button>
            ))}
          </div>
        ) : connected ? (
          <div className="onboarding-ready">
            <ul>
              <li>A home for your Markdown posts and media.</li>
              <li>
                {provider === "substack"
                  ? "Your publication’s public posts in your private library."
                  : "Find people you follow who are already on MDT."}
              </li>
              <li>Your own identity, created on this device.</li>
            </ul>
            <label className="onboarding-check">
              <input
                type="checkbox"
                checked={importHistory}
                onChange={(event) => setImportHistory(event.target.checked)}
              />
              {provider === "substack"
                ? "Import recent public posts"
                : "Import my posts and connections"}
            </label>
            <p className="small muted">
              Imports run in the background and stay private until you share
              them.
            </p>
            {provider === "x" && (
              <p className="small muted">
                X history and connection imports use paid API credits. You can
                leave this off and import an X archive in Profile instead.
              </p>
            )}
            <p className="small muted">
              Joining makes your MDT profile and peer address discoverable.
              Public MDT posts can be cached for offline access.
              {provider === "bluesky"
                ? " Public identity and expiring connection records on Bluesky help friends find you if the tracker is down. They do not create feed posts."
                : " Bluesky handles are the verified identities on MDT; this connection does not create one."}
            </p>
            <Button
              variant="primary"
              disabled={busy}
              onClick={() => run("Joining MDT…", () => finish(true))}
            >
              Join MDT
            </Button>
            <p className="small muted">
              This device holds your MDT signing key. Keep a backup of your MDT
              profile before changing devices; social sign-in alone won’t
              restore it.
            </p>
          </div>
        ) : unavailable ? (
          <div className="onboarding-form">
            <h2>X sign-in isn’t configured in this build.</h2>
            <p className="small muted">
              MDT needs its X app connection enabled first. You can start with
              Bluesky or import from Substack now, and connect X later in
              Profile.
            </p>
          </div>
        ) : (
          <form
            className="onboarding-form"
            onSubmit={(event) => {
              event.preventDefault();
              if (!busy)
                void run(
                  provider === "substack"
                    ? "Connecting your publication…"
                    : "Finish signing in in your browser…",
                  connect,
                );
            }}
          >
            {provider !== "x" && (
              <Field>
                <FieldLabel>
                  {provider === "bluesky"
                    ? "Your Bluesky handle"
                    : "Your publication URL"}
                </FieldLabel>
                <Input
                  autoFocus
                  value={input}
                  onValueChange={setInput}
                  disabled={busy}
                  autoCapitalize="none"
                  autoCorrect="off"
                  spellCheck={false}
                  placeholder={
                    provider === "bluesky"
                      ? "you.bsky.social or your own domain"
                      : "https://yourname.substack.com"
                  }
                  required
                />
              </Field>
            )}
            <p className="small muted">
              {provider === "substack"
                ? "Connect your public feed without a password. This imports posts; it doesn’t verify account ownership. You can import a full export in Profile later."
                : "You’ll sign in securely in your browser, then come straight back here."}
            </p>
            <Button
              type="submit"
              variant="primary"
              disabled={busy || (provider !== "x" && !input.trim())}
            >
              {provider === "substack"
                ? "Connect publication"
                : `Sign in with ${labels[provider]}`}
            </Button>
          </form>
        )}
        {operation && (
          <p role="status" className="small">
            {operation}
          </p>
        )}
        {operation.includes("browser") && (
          <Button
            variant="ghost"
            onClick={() =>
              void invoke("cancel_social").catch((error) =>
                setError(String(error)),
              )
            }
          >
            Cancel sign-in
          </Button>
        )}
        {error && (
          <div role="alert" className="onboarding-error">
            <p>{error}</p>
            {!state && (
              <Button
                onClick={() =>
                  run("Retrying…", async () => {
                    await load();
                  })
                }
              >
                Try again
              </Button>
            )}
          </div>
        )}
        <div className="onboarding-footer">
          {provider && (
            <Button
              variant="ghost"
              disabled={busy}
              onClick={() => {
                setProvider(undefined);
                setError("");
              }}
            >
              Choose another account
            </Button>
          )}
          <Button
            variant="ghost"
            disabled={busy || !state}
            onClick={() => run("Opening MDT…", () => finish(false))}
          >
            {joining ? "Start locally for now" : "Continue without an account"}
          </Button>
        </div>
      </section>
      <p className="onboarding-caption">
        No new password. No server to set up. Your files stay yours.
      </p>
    </main>
  );
}

export function SetupProgress({ state }: { state?: OnboardingState }) {
  const [error, setError] = useState("");
  const [retrying, setRetrying] = useState(false);
  if (!state?.setup.provider) return null;
  const importing = ["queued", "running"].includes(state.setup.imports);
  const problem =
    state.setup.imports === "needs_attention" ||
    state.network.progress.status === "needs_attention";
  const waiting =
    state.network.config.enabled &&
    (!state.network.progress.checked_at || state.network.busy);
  if (!importing && !problem && !waiting) return null;
  const job = state.social.settings.jobs[state.setup.provider];
  return (
    <section className="setup-progress" aria-label="Account setup progress">
      <strong>
        {problem ? "A little more to finish" : "Making yourself at home"}
      </strong>
      <p role="status" className="small">
        {importing
          ? `Importing in the background${job ? ` · ${job.imported} posts · ${job.media} files` : ""}. You can start writing now.`
          : state.setup.detail}
      </p>
      {state.network.config.enabled && (
        <p className="small muted">
          {state.network.progress.detail || "Connecting to the MDT network…"}
        </p>
      )}
      {problem && (
        <Button
          disabled={retrying || importing || state.network.busy}
          onClick={async () => {
            setRetrying(true);
            setError("");
            try {
              await setupRequest({ method: "onboarding_retry" });
            } catch (error) {
              setError(String(error));
            } finally {
              setRetrying(false);
            }
          }}
        >
          Retry setup
        </Button>
      )}
      {error && <p role="alert">{error}</p>}
    </section>
  );
}
