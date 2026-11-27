import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { Button, Field, FieldLabel, Input, Separator } from "./components/ui";

type Provider = "bluesky" | "x";
type Account = {
  id: string;
  handle: string;
  verified_at: number;
  legacy_alias?: string;
};
type Progress = {
  platform: string;
  status: string;
  imported: number;
  duplicates: number;
  failed: number;
  media: number;
  detail: string;
  cursor: string | null;
};
type GraphJob = {
  platform: string;
  account: string;
  direction: string;
  status: string;
  count: number;
  detail: string;
};
type Snapshot = {
  connections: GraphJob[];
  busy: boolean;
  x_callback: string;
  settings: {
    x_client_id: string;
    accounts: Partial<Record<Provider, Account>>;
    jobs: Record<string, Progress>;
  };
};

export function ConnectedPlatforms({
  onChanged,
  onError,
  onNotice,
}: {
  onChanged: () => Promise<void>;
  onError: (message: string) => void;
  onNotice: (message: string) => void;
}) {
  const [data, setData] = useState<Snapshot>();
  const [handle, setHandle] = useState("");
  const [clientId, setClientId] = useState("");
  const [operation, setOperation] = useState("");
  const [configured, setConfigured] = useState(false);
  const load = useCallback(
    async () => setData(await invoke<Snapshot>("social_snapshot")),
    [],
  );
  const busy = Boolean(operation || data?.busy);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void load().catch((error) => onError(String(error)));
    void listen<Progress>("social-progress", ({ payload }) => {
      if (!disposed)
        setData((current) =>
          current
            ? {
                ...current,
                settings: {
                  ...current.settings,
                  jobs: {
                    ...current.settings.jobs,
                    [payload.platform]: payload,
                  },
                },
              }
            : current,
        );
    })
      .then((cleanup) => {
        if (disposed) cleanup();
        else unlisten = cleanup;
      })
      .catch((error) => onError(String(error)));
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [load, onError]);
  useEffect(() => {
    if (data && !configured) {
      setClientId(data.settings.x_client_id);
      setConfigured(true);
    }
  }, [data, configured]);
  useEffect(() => {
    if (!busy) return;
    const timer = setInterval(
      () => void load().catch((error) => onError(String(error))),
      2000,
    );
    return () => clearInterval(timer);
  }, [busy, load, onError]);

  async function run(label: string, task: () => Promise<void>) {
    if (busy) return;
    setOperation(label);
    try {
      await task();
    } catch (error) {
      onError(String(error));
    } finally {
      try {
        await Promise.all([load(), onChanged()]);
      } catch (error) {
        onError(String(error));
      }
      setOperation("");
    }
  }
  async function importHistory(platform: Provider, restart = false) {
    const progress = await invoke<Progress>("import_history", {
      platform,
      restart,
    });
    onNotice(
      `${progress.imported} posts and ${progress.media} files imported. ${progress.failed ? `${progress.failed} posts need retry.` : "History saved locally."}`,
    );
  }
  async function connect(platform: Provider) {
    if (platform === "x") await invoke("configure_x", { clientId });
    await invoke("connect_social", { platform, handle });
    await load();
    setOperation("Importing your history…");
    const failures: string[] = [];
    try {
      await importHistory(platform);
    } catch (e) {
      if (/paused|cancelled/i.test(String(e))) throw e;
      failures.push(String(e));
    }
    setOperation("Importing followers and following…");
    try {
      await invoke("import_connections", { platform, restart: false });
    } catch (e) {
      failures.push(String(e));
    }
    if (failures.length) throw new Error(failures.join("; "));
  }

  return (
    <div className="connected-platforms">
      <h3>Connected platforms</h3>
      <p>
        Sign in through your browser. MDT then imports your posts and their
        media into your local history, then imports your followers and
        following.
      </p>
      <p className="small">
        Imported history stays on this device until you choose to share it. A
        local import signature records your copy; it does not prove the original
        author signed an MDT file. Select connected platforms under the composer
        to crosspost, and check delivery results in Library.
      </p>
      <section aria-labelledby="bluesky-title">
        <h4 id="bluesky-title">Bluesky</h4>
        {data?.settings.accounts.bluesky ? (
          <p className="connected-account">
            @{data.settings.accounts.bluesky.handle}{" "}
            <span className="pill">Identity verified</span>
          </p>
        ) : (
          <Field>
            <FieldLabel>Your full Bluesky handle</FieldLabel>
            <Input
              placeholder="alice.bsky.social"
              value={handle}
              onValueChange={setHandle}
              disabled={busy}
              autoCapitalize="none"
              autoCorrect="off"
              spellCheck={false}
            />
          </Field>
        )}
        <p className="small">
          Official @mentions use Bluesky handles and stable DIDs. Imported X
          usernames have hashed legacy aliases. Bluesky sign-in verifies your
          identity and enables posting. Credentials are kept in your device’s
          secure credential store.
        </p>
        <div className="provider-actions">
          {data?.settings.accounts.bluesky ? (
            <>
              <Button
                disabled={busy}
                onClick={() =>
                  run("Importing Bluesky…", () => importHistory("bluesky"))
                }
              >
                Resume Bluesky import
              </Button>
              <Button
                disabled={busy}
                variant="ghost"
                onClick={() =>
                  run("Checking new Bluesky posts…", () =>
                    importHistory("bluesky", true),
                  )
                }
              >
                Check for new posts
              </Button>
              <Button
                disabled={busy}
                variant="ghost"
                onClick={() =>
                  run("Disconnecting Bluesky…", async () => {
                    await invoke("disconnect_social", { platform: "bluesky" });
                  })
                }
              >
                Disconnect Bluesky
              </Button>
            </>
          ) : (
            <Button
              variant="primary"
              disabled={busy || !handle.trim()}
              onClick={() =>
                run("Waiting for Bluesky sign-in in your browser…", () =>
                  connect("bluesky"),
                )
              }
            >
              Sign in with Bluesky
            </Button>
          )}
        </div>
      </section>
      <Separator />
      <section aria-labelledby="x-title">
        <h4 id="x-title">Twitter / X</h4>
        {data?.settings.accounts.x ? (
          <p className="connected-account">
            @{data.settings.accounts.x.handle}{" "}
            <span className="pill">Connected</span>
            {data.settings.accounts.x.legacy_alias ? (
              <code className="callback-url">
                X alias: {data.settings.accounts.x.legacy_alias}
              </code>
            ) : null}
          </p>
        ) : (
          <>
            <Field>
              <FieldLabel>X public OAuth Client ID</FieldLabel>
              <Input
                value={clientId}
                onValueChange={setClientId}
                disabled={busy}
                placeholder="From your X Developer Console"
                autoCapitalize="none"
                autoCorrect="off"
                spellCheck={false}
              />
            </Field>
            <p className="small">
              Register a Native App with OAuth 2.0 enabled. Use this exact
              callback:{" "}
              <code className="callback-url">
                {data?.x_callback ?? "http://127.0.0.1:34817/oauth/callback"}
              </code>{" "}
              No client secret is needed.
            </p>
          </>
        )}
        <p className="small">
          X's API returns at most 3,200 recent posts and requires API access.
          Import your complete X archive ZIP for older history. Tokens are
          stored in the OS credential store.
        </p>
        <div className="provider-actions">
          {data?.settings.accounts.x ? (
            <>
              <Button
                disabled={busy}
                onClick={() => run("Importing X…", () => importHistory("x"))}
              >
                Resume X import
              </Button>
              <Button
                disabled={busy}
                variant="ghost"
                onClick={() =>
                  run("Checking new X posts…", () => importHistory("x", true))
                }
              >
                Check for new posts
              </Button>
              <Button
                disabled={busy}
                variant="ghost"
                onClick={() =>
                  run("Disconnecting X…", async () => {
                    await invoke("disconnect_social", { platform: "x" });
                  })
                }
              >
                Disconnect X
              </Button>
              <Button
                disabled={busy}
                variant="ghost"
                onClick={() =>
                  run("Refreshing X identity…", async () => {
                    await invoke("connect_social", {
                      platform: "x",
                      handle: "",
                    });
                    onNotice("X identity and legacy alias refreshed.");
                  })
                }
              >
                Refresh X sign-in
              </Button>
            </>
          ) : (
            <Button
              variant="primary"
              disabled={busy || !clientId.trim()}
              onClick={() =>
                run("Waiting for X sign-in in your browser…", () =>
                  connect("x"),
                )
              }
            >
              Sign in with X
            </Button>
          )}
          <Button
            disabled={busy}
            onClick={() =>
              run("Importing your X archive…", async () => {
                const path = await open({
                  title: "Import complete X archive (up to 2 GiB)",
                  filters: [{ name: "X archive ZIP", extensions: ["zip"] }],
                });
                if (typeof path === "string") {
                  const progress = await invoke<Progress>("import_x_archive", {
                    path,
                  });
                  onNotice(
                    `${progress.imported} archived posts and ${progress.media} files imported. ${progress.failed} posts need retry.`,
                  );
                }
              })
            }
          >
            Import X archive ZIP
          </Button>
        </div>
      </section>
      <Separator />
      <h3>Your imported connections</h3>
      <p className="small">
        Relationships stay on this device. MDT retains stable Bluesky DIDs and X
        account IDs so they can be matched to verified MDT identities. Enable
        discovery in Your network to find their MDT accounts and download public posts.
      </p>
      {(["bluesky", "x"] as Provider[])
        .filter((platform) => data?.settings.accounts[platform])
        .map((platform) => (
          <div key={platform} className="provider-actions">
            <Button
              disabled={busy}
              onClick={() =>
                run(`Importing ${platform} connections…`, async () => {
                  await invoke("import_connections", {
                    platform,
                    restart: false,
                  });
                })
              }
            >
              Resume {platform === "x" ? "X" : "Bluesky"} connections
            </Button>
            <Button
              variant="ghost"
              disabled={busy}
              onClick={() =>
                run(`Refreshing ${platform} connections…`, async () => {
                  await invoke("import_connections", {
                    platform,
                    restart: true,
                  });
                })
              }
            >
              Refresh connections
            </Button>
          </div>
        ))}
      {data?.connections
        .filter(
          (job) =>
            data.settings.accounts[job.platform as Provider]?.id ===
            job.account,
        )
        .map((job) => (
          <div
            className="import-status"
            key={`${job.platform}:${job.direction}`}
          >
            <strong>
              {job.platform === "x" ? "X" : "Bluesky"} {job.direction}
            </strong>{" "}
            · {job.count} imported{" "}
            <span className="pill">
              {job.status === "importing" && !busy ? "paused" : job.status}
            </span>
            {job.detail ? <p className="small">{job.detail}</p> : null}
          </div>
        ))}
      <p className="small">
        X connections require the follows.read permission and API access.
        Refresh X sign-in if you connected before this permission was added.
        Provider limits can leave an import incomplete; resume when access is
        available.
      </p>
      {busy ? (
        <div className="import-status">
          <p role="status">{operation || "Provider operation in progress…"}</p>
          <Button
            onClick={async () => {
              try {
                await invoke("cancel_social");
                onNotice("Stopping at the next safe point…");
              } catch (error) {
                onError(String(error));
              }
            }}
          >
            Cancel / pause
          </Button>
        </div>
      ) : null}
      {Object.values(data?.settings.jobs ?? {}).map((job) => (
        <div className="import-status" key={job.platform}>
          <h4>
            {job.platform === "bluesky"
              ? "Bluesky history"
              : job.platform === "x"
                ? "X history"
                : "X archive"}{" "}
            <span className="pill">{job.status}</span>
          </h4>
          <p>
            {job.imported} imported · {job.duplicates} already saved ·{" "}
            {job.media} files · {job.failed} need retry
          </p>
          {job.detail ? <p className="small">{job.detail}</p> : null}
        </div>
      ))}
    </div>
  );
}
