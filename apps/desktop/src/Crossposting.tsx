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
  reply,
}: {
  body: string;
  attachments: Attachment[];
  destinations: string[];
  onChange: (value: string[]) => void;
  onValid: (valid: boolean) => void;
  refreshKey: unknown;
  disabled: boolean;
  onConnect: () => void;
  reply: boolean;
}) {
  const [accounts, setAccounts] = useState<Record<string, { handle: string }>>(
    {},
  );
  const [expanded, setExpanded] = useState(false);
  const [previewBody, setPreviewBody] = useState("");
  const [previews, setPreviews] = useState<Preview[]>([]);
  const [error, setError] = useState("");
  const [checking, setChecking] = useState(false);
  const [ready, setReady] = useState(false);
  const connected = ["bluesky", "x"].filter((platform) => accounts[platform]);
  useEffect(() => {
    let active = true;
    void invoke<{ settings: { accounts: Record<string, { handle: string }> } }>(
      "social_snapshot",
    )
      .then((data) => {
        if (active) {
          setAccounts(data.settings.accounts);
          setReady(true);
        }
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
    setChecking(false);
    if (!ready) return;
    setError("");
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
    setChecking(true);
    const timer = setTimeout(() => {
      void Promise.all(
        destinations.map((platform) =>
          invoke<Preview>("delivery_preview", { body, attachments, platform }),
        ),
      )
        .then((values) => {
          if (active) {
            setChecking(false);
            setPreviewBody(body);
            setPreviews(values);
            setError("");
            onValid(values.every((value) => !value.issues.length));
          }
        })
        .catch((error) => {
          if (active) {
            setError(String(error));
            setPreviews([]);
            setChecking(false);
            onValid(false);
          }
        });
    }, 130);
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [body, attachments, destinations, onValid, accounts, ready]);
  return (
    <div className="crossposting">
      {!connected.length && !destinations.length ? (
        <Button
          variant="ghost"
          className="destination-summary"
          onClick={onConnect}
        >
          <strong>MDT</strong>
          <span>Connect Bluesky or X ↗</span>
        </Button>
      ) : (
        <>
          <Button
            variant="ghost"
            className="destination-summary"
            aria-expanded={expanded}
            onClick={() => setExpanded(!expanded)}
          >
            <span>
              Post to{" "}
              <strong>
                MDT
                {destinations.map(
                  (d) =>
                    " + " +
                    (d === "x" ? "X" : "Bluesky") +
                    " @" +
                    (accounts[d]?.handle ?? "disconnected"),
                )}
              </strong>
            </span>
            <span>
              {expanded
                ? "−"
                : destinations.length
                  ? "Edit networks"
                  : "+ Add network"}
            </span>
          </Button>
          <div className="destination-drawer" inert={!expanded}>
            <div className="destination-settings">
              {Array.from(new Set([...connected, ...destinations])).map(
                (platform) => (
                  <label key={platform}>
                    <input
                      type="checkbox"
                      role="switch"
                      aria-label={
                        "Post to " + (platform === "x" ? "X" : "Bluesky")
                      }
                      disabled={disabled}
                      checked={destinations.includes(platform)}
                      onChange={(e) =>
                        onChange(
                          e.target.checked
                            ? [...destinations, platform]
                            : destinations.filter((d) => d !== platform),
                        )
                      }
                    />
                    {platform === "x" ? "X" : "Bluesky"}{" "}
                    <small>
                      @{accounts[platform]?.handle ?? "disconnected"}
                    </small>
                  </label>
                ),
              )}
              <Button variant="ghost" onClick={onConnect}>
                Manage accounts ↗
              </Button>
            </div>
          </div>
        </>
      )}
      {!!destinations.length && reply && (
        <p className="small">
          Other networks receive a standalone post, outside this thread.
        </p>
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
      {!!destinations.length && (
        <div className="projections" aria-busy={checking}>
          <div className="counts">
            {destinations.map((id) => {
              const value = previews.find((v) => v.platform === id);
              return (
                <span key={id} data-invalid={!!value?.issues.length}>
                  {id === "x" ? "X" : "Bluesky"}{" "}
                  {value ? (
                    <b>
                      {value.count}/{value.limit}
                    </b>
                  ) : (
                    "…"
                  )}
                </span>
              );
            })}
            <span className="checking" role="status">
              {checking ? "Checking…" : ""}
            </span>
          </div>
          {previews
            .filter((v) => destinations.includes(v.platform))
            .map((v, i, list) => (
              <div key={v.platform}>
                {v.issues.map((issue) => (
                  <p role="alert" key={issue}>
                    {v.platform === "x" ? "X" : "Bluesky"} · {issue}
                  </p>
                ))}
                {list.findIndex((other) => other.text === v.text) === i &&
                  v.text !== previewBody && (
                    <details open>
                      <summary>
                        {list.every((other) => other.text === v.text)
                          ? "Plain text"
                          : v.platform + " preview"}
                      </summary>
                      <pre>{v.text}</pre>
                    </details>
                  )}
              </div>
            ))}
        </div>
      )}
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
