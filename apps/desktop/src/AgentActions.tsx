import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useRef, useState } from "react";
import { Inbox, RefreshCw } from "lucide-react";
import type { LibraryAccess } from "./vibe-client";

export function LibraryPermissions({
  access,
  disabled,
  change,
}: {
  access: LibraryAccess;
  disabled?: boolean;
  change: (value: LibraryAccess) => void;
}) {
  return (
    <fieldset
      className="vd-permissions"
      disabled={disabled}
      aria-label="Library permissions"
    >
      <label>
        <input
          type="checkbox"
          checked={access.proposals}
          onChange={(e) => change({ ...access, proposals: e.target.checked })}
        />
        Allow proposals
      </label>
      <label>
        <input
          type="checkbox"
          checked={access.network}
          onChange={(e) => change({ ...access, network: e.target.checked })}
        />
        Search tracker
      </label>
      <small>
        Proposals let AI read your Morning rules. You review each change.
        Tracker searches share the query with your tracker.
      </small>
    </fieldset>
  );
}

type Pending = {
  id: string;
  profile_author: string;
  summary: string;
  expires_at: number;
  action: Record<string, unknown> & { kind: string };
};

function actionCopy({ kind, enabled }: Pending["action"]) {
  switch (kind) {
    case "post":
      return [
        "Publish publicly",
        "Anyone can read this signed post, including posts in a circle.",
        "Post published locally and available to peers.",
      ];
    case "follow":
      return enabled === false
        ? [
            "Unfollow author",
            "Remove this author from your following list.",
            "Author unfollowed.",
          ]
        : [
            "Follow author",
            "Add this author to your following list.",
            "Author followed.",
          ];
    case "sync":
      return [
        "Sync now",
        "Connect to this peer and download posts and media.",
        "Sync completed.",
      ];
    case "seeding":
      return [
        "Change seeding",
        "Change how this device uploads data to peers.",
        "Seeding settings changed.",
      ];
    case "invite":
      return [
        "Add and invite",
        "Add this person to the circle and share its roster via encrypted invitation.",
        "Invitation queued.",
      ];
    case "morning":
      return [
        "Apply rules",
        "Replace the current Morning feed rules with this plan.",
        "Morning rules updated.",
      ];
    default:
      return ["", "This version of MDT cannot review this action.", ""];
  }
}

export function useAgentActions(
  focus: string,
  reviewing: boolean,
  onChange: () => void,
) {
  const [items, setItems] = useState<Pending[]>([]);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState("");
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const version = useRef(0);
  const refresh = useCallback(async () => {
    const request = ++version.current;
    setLoading(true);
    setError("");
    try {
      const pending = await invoke<Pending[]>("agent_pending");
      if (request === version.current) setItems(pending);
    } catch (e) {
      if (request === version.current)
        setError("Couldn’t load pending actions. " + String(e));
    } finally {
      if (request === version.current) setLoading(false);
    }
  }, []);
  useEffect(() => {
    if (focus) void refresh();
    setNotice("");
  }, [focus, reviewing, refresh]);

  // A decision is only sent from the corresponding review button. Do not put
  // the profile-wide queue, payloads, or receipts in the model conversation.
  async function decide(item: Pending, approve: boolean) {
    if (busy || loading) return;
    setBusy(item.id);
    setNotice("");
    setError("");
    try {
      const receipt = await invoke<{
        id: string;
        approved: boolean;
        result?: { caught_up?: boolean; media_pending?: number };
      }>("agent_decide", { id: item.id, approve });
      if (receipt.id !== item.id || receipt.approved !== approve)
        throw Error("Unexpected decision receipt.");
      setItems((list) => list.filter((entry) => item.id !== entry.id));
      const partial =
        item.action.kind === "sync" &&
        (!receipt.result?.caught_up || (receipt.result.media_pending ?? 0) > 0);
      setNotice(
        !approve
          ? "Proposal rejected."
          : partial
            ? "Some posts or media still need to sync. Check the peer before syncing again."
            : actionCopy(item.action)[2],
      );
      if (approve) onChange();
      await refresh();
    } catch (e) {
      await refresh();
      setError(
        "Couldn’t confirm the decision. " +
          String(e) +
          " Check the current state before trying again.",
      );
    } finally {
      setBusy("");
    }
  }
  return { items, busy, loading, error, notice, decide, refresh };
}

export function PendingActions({
  items,
  busy,
  loading,
  error,
  notice,
  decide,
  refresh,
}: ReturnType<typeof useAgentActions>) {
  return (
    <div className="vd-scroll vd-pending-actions" aria-busy={loading || !!busy}>
      <div className="vd-action-heading">
        <span>All chats and external agents for this profile</span>
        <button
          type="button"
          aria-label="Refresh pending actions"
          title="Refresh pending actions"
          disabled={loading || !!busy}
          onClick={() => void refresh()}
        >
          <RefreshCw />
        </button>
      </div>
      {error && <p role="alert">{error}</p>}
      {notice && <p role="status">{notice}</p>}
      {loading && <small role="status">Checking pending actions…</small>}
      {!loading && !error && !items.length && (
        <div className="vd-empty-history">
          <Inbox />
          <strong>No pending actions</strong>
        </div>
      )}
      {items.map((item) => {
        const [approve, description] = actionCopy(item.action);
        const expired = item.expires_at * 1000 <= Date.now();
        return (
          <details key={item.id}>
            <summary>
              <strong>{item.summary}</strong>
              <small>
                {expired
                  ? "Expired"
                  : "Expires " +
                    new Date(item.expires_at * 1000).toLocaleString()}
              </small>
            </summary>
            <p>{description}</p>
            <dl>
              <dt>Your identity</dt>
              <dd>{item.profile_author}</dd>
              {Object.entries(item.action).map(([key, value]) =>
                key === "kind" || value == null ? null : (
                  <div key={key}>
                    <dt>{key.replaceAll("_", " ")}</dt>
                    <dd data-field={key}>
                      {typeof value === "string"
                        ? value
                        : JSON.stringify(value, null, 2)}
                    </dd>
                  </div>
                ),
              )}
            </dl>
            <div className="vd-decision">
              <button
                type="button"
                disabled={loading || !!busy}
                onClick={() => void decide(item, false)}
              >
                Reject
              </button>
              {approve && (
                <button
                  type="button"
                  disabled={expired || loading || !!busy}
                  onClick={() => void decide(item, true)}
                >
                  {busy === item.id ? "Working…" : approve}
                </button>
              )}
            </div>
          </details>
        );
      })}
    </div>
  );
}
