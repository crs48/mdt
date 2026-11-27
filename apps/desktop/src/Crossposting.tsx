import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Button } from "./components/ui";
import type { Attachment } from "./types";

type Preview = {
  platform: string;
  text: string;
  count: number;
  limit: number;
  issues: string[];
};
type Delivery = {
  post_id: string;
  platform: string;
  status: string;
  detail: string | null;
  url: string | null;
};

export function CrosspostOptions({
  body,
  attachments,
  destinations,
  onChange,
  onValid,
  refreshKey,
  disabled,
  onConnect,
}: {
  body: string;
  attachments: Attachment[];
  destinations: string[];
  onChange: (value: string[]) => void;
  onValid: (valid: boolean) => void;
  refreshKey: unknown;
  disabled: boolean;
  onConnect: () => void;
}) {
  const [accounts, setAccounts] = useState<Record<string, { handle: string }>>(
    {},
  );
  const [expanded, setExpanded] = useState(false);
  const [previews, setPreviews] = useState<Preview[]>([]);
  const [error, setError] = useState("");
  const connected = ["bluesky", "x"].filter((platform) => accounts[platform]);
  useEffect(() => {
    let active = true;
    void invoke<{ settings: { accounts: Record<string, { handle: string }> } }>(
      "social_snapshot",
    )
      .then((data) => {
        if (active) setAccounts(data.settings.accounts);
      })
      .catch((error) => {
        if (active) setError(String(error));
      });
    return () => {
      active = false;
    };
  }, [refreshKey]);
  useEffect(() => {
    let active = true;
    onValid(destinations.length === 0);
    const disconnected = destinations.filter((platform) => !accounts[platform]);
    if (disconnected.length) {
      setPreviews([]);
      setError(
        `Reconnect ${disconnected.map((platform) => (platform === "x" ? "X" : "Bluesky")).join(" and ")} or turn off that destination before publishing.`,
      );
      return;
    }
    if (!destinations.length || (!body.trim() && !attachments.length)) {
      setPreviews([]);
      setError("");
      onValid(true);
      return;
    }
    const timer = setTimeout(() => {
      void Promise.all(
        destinations.map((platform) =>
          invoke<Preview>("delivery_preview", { body, attachments, platform }),
        ),
      )
        .then((values) => {
          if (active) {
            setPreviews(values);
            setError("");
            onValid(values.every((value) => !value.issues.length));
          }
        })
        .catch((error) => {
          if (active) {
            setError(String(error));
            onValid(false);
          }
        });
    }, 200);
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [body, attachments, destinations, onValid, accounts]);
  return (
    <div className="crossposting">
      <Button
        variant="ghost"
        className="destination-summary"
        aria-expanded={expanded}
        onClick={() => setExpanded(!expanded)}
      >
        <span>
          Post to{" "}
          <strong>
            {[
              "MDT",
              ...destinations.map((platform) =>
                platform === "x" ? "X" : "Bluesky",
              ),
            ].join(" + ")}
          </strong>
        </span>
        <span aria-hidden="true">{expanded ? "−" : "+"}</span>
      </Button>
      {expanded && (
        <div className="destination-settings">
          <fieldset disabled={disabled}>
            <legend>Post to</legend>
            <span className="pill">MDT · always on</span>
            {(["bluesky", "x"] as const).map((platform) => (
              <label
                className="destination-toggle"
                key={platform}
                title={
                  accounts[platform]
                    ? `@${accounts[platform].handle}`
                    : "Connect this account in Profile"
                }
              >
                <input
                  type="checkbox"
                  role="switch"
                  aria-label={`Post to ${platform === "bluesky" ? "Bluesky" : "X"}`}
                  checked={destinations.includes(platform)}
                  disabled={
                    !accounts[platform] && !destinations.includes(platform)
                  }
                  onChange={(event) =>
                    onChange(
                      event.target.checked
                        ? [...destinations, platform]
                        : destinations.filter((value) => value !== platform),
                    )
                  }
                />
                <span>
                  {platform === "bluesky" ? "Bluesky" : "X"}
                  <small>
                    {accounts[platform]
                      ? `@${accounts[platform].handle}`
                      : "Not connected"}
                  </small>
                </span>
              </label>
            ))}
            {connected.length > 1 && (
              <Button
                variant="ghost"
                onClick={() =>
                  onChange(
                    connected.every((platform) =>
                      destinations.includes(platform),
                    )
                      ? []
                      : connected,
                  )
                }
              >
                {connected.every((platform) => destinations.includes(platform))
                  ? "MDT only"
                  : "Select all connected"}
              </Button>
            )}
            <Button variant="ghost" onClick={onConnect}>
              Connect accounts
            </Button>
          </fieldset>
          <p className="small muted">
            One publish, separate delivery results for each account. Substack
            import is supported; automatic Substack publishing is not available.
          </p>
        </div>
      )}
      {destinations.includes("x") && (
        <p className="small muted">
          X posting uses paid API credits; posts with links have a higher rate.{" "}
          <a
            href="https://docs.x.com/x-api/getting-started/pricing"
            target="_blank"
            rel="noreferrer"
          >
            Current X pricing ↗
          </a>
        </p>
      )}
      {error && (
        <p role="alert" className="small">
          {error}
        </p>
      )}
      {previews.map((value) => (
        <details key={value.platform} open={value.issues.length > 0}>
          <summary>
            {value.platform === "bluesky" ? "Bluesky" : "X"} preview ·{" "}
            {value.count}/{value.limit}
          </summary>
          <p className="small muted">
            Markdown becomes plain text. {attachments.length} attachment
            {attachments.length === 1 ? "" : "s"}.
          </p>
          <pre>{value.text}</pre>
          {value.issues.map((issue) => (
            <p role="alert" className="small" key={issue}>
              {issue}
            </p>
          ))}
        </details>
      ))}
    </div>
  );
}

export function SocialDeliveries({
  refreshKey,
  onError,
  postId,
}: {
  refreshKey: unknown;
  onError: (message: string) => void;
  postId?: string;
}) {
  const [deliveries, setDeliveries] = useState<Delivery[]>([]);
  const [busy, setBusy] = useState("");
  const [confirmed, setConfirmed] = useState<string[]>([]);
  useEffect(() => {
    let active = true;
    const load = () =>
      invoke<Delivery[]>("social_outbox")
        .then((value) => {
          if (active)
            setDeliveries(
              postId
                ? value.filter((delivery) => delivery.post_id === postId)
                : value,
            );
        })
        .catch((error) => {
          if (active) onError(String(error));
        });
    void load();
    const timer = setInterval(() => void load(), 3000);
    return () => {
      active = false;
      clearInterval(timer);
    };
  }, [refreshKey, onError, postId]);
  if (!deliveries.length) return null;
  async function retry(delivery: Delivery) {
    const key = `${delivery.post_id}:${delivery.platform}`;
    setBusy(key);
    try {
      const updated = await invoke<Delivery>("retry_delivery", {
        id: delivery.post_id,
        platform: delivery.platform,
        retryUncertain: confirmed.includes(key),
      });
      setDeliveries((current) =>
        current.map((item) =>
          item.post_id === updated.post_id && item.platform === updated.platform
            ? updated
            : item,
        ),
      );
    } catch (error) {
      onError(String(error));
    } finally {
      setBusy("");
    }
  }
  return (
    <section className="social-deliveries" aria-label="Social delivery results">
      <h3>Crossposts</h3>
      {deliveries.map((delivery) => {
        const key = `${delivery.post_id}:${delivery.platform}`;
        const uncertain =
          delivery.status === "uncertain" && delivery.platform === "x";
        return (
          <article key={key}>
            <p>
              <strong>
                {delivery.platform === "bluesky" ? "Bluesky" : "X"}
              </strong>{" "}
              <span className="pill">{delivery.status}</span>{" "}
              <code>{delivery.post_id.slice(0, 10)}</code>
            </p>
            {delivery.detail && <p className="small">{delivery.detail}</p>}
            {delivery.url && (
              <a href={delivery.url} target="_blank" rel="noreferrer">
                View post ↗
              </a>
            )}
            {uncertain && (
              <label className="small">
                <input
                  type="checkbox"
                  checked={confirmed.includes(key)}
                  onChange={(event) =>
                    setConfirmed((current) =>
                      event.target.checked
                        ? [...current, key]
                        : current.filter((value) => value !== key),
                    )
                  }
                />{" "}
                I checked X and this post was not published.
              </label>
            )}
            {!["sent", "preparing", "sending"].includes(delivery.status) && (
              <Button
                disabled={
                  Boolean(busy) || (uncertain && !confirmed.includes(key))
                }
                onClick={() => retry(delivery)}
              >
                Retry delivery
              </Button>
            )}
          </article>
        );
      })}
    </section>
  );
}
