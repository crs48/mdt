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
}: {
  body: string;
  attachments: Attachment[];
  destinations: string[];
  onChange: (value: string[]) => void;
  onValid: (valid: boolean) => void;
  refreshKey: unknown;
  disabled: boolean;
}) {
  const [accounts, setAccounts] = useState<Record<string, { handle: string }>>(
    {},
  );
  const [previews, setPreviews] = useState<Preview[]>([]);
  const [error, setError] = useState("");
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
    if (!destinations.length) {
      setPreviews([]);
      setError("");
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
  }, [body, attachments, destinations, onValid]);
  return (
    <div className="crossposting">
      <fieldset disabled={disabled}>
        <legend>Post to</legend>
        <span className="small">MDT</span>
        {(["bluesky", "x"] as const).map((platform) => (
          <label
            key={platform}
            title={
              accounts[platform]
                ? `@${accounts[platform].handle}`
                : "Connect this account in Profile"
            }
          >
            <input
              type="checkbox"
              checked={destinations.includes(platform)}
              disabled={!accounts[platform]}
              onChange={(event) =>
                onChange(
                  event.target.checked
                    ? [...destinations, platform]
                    : destinations.filter((value) => value !== platform),
                )
              }
            />
            {platform === "bluesky" ? "Bluesky" : "X"}
          </label>
        ))}
        {!Object.keys(accounts).length && (
          <span className="small muted">Connect accounts in Profile</span>
        )}
      </fieldset>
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
}: {
  refreshKey: unknown;
  onError: (message: string) => void;
}) {
  const [deliveries, setDeliveries] = useState<Delivery[]>([]);
  const [busy, setBusy] = useState("");
  const [confirmed, setConfirmed] = useState<string[]>([]);
  useEffect(() => {
    let active = true;
    const load = () =>
      invoke<Delivery[]>("social_outbox")
        .then((value) => {
          if (active) setDeliveries(value);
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
  }, [refreshKey, onError]);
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
