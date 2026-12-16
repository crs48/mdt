import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Button, Field, FieldLabel, Input, Textarea } from "./components/ui";

type Link = {
  account: string;
  device: string;
  expires_at: number;
  pending: { body: string; signature: string } | null;
};

const valid = (key: string) => /^[a-f0-9]{64}$/.test(key);

export function PairedDevices({
  author,
  act,
  refresh,
}: {
  author: string;
  act: (task: () => Promise<void>, message: string) => Promise<void>;
  refresh: () => Promise<void>;
}) {
  const [links, setLinks] = useState<Link[]>([]);
  const [device, setDevice] = useState("");
  const [account, setAccount] = useState("");
  const [code, setCode] = useState("");
  const [capsule, setCapsule] = useState("");
  const [verified, setVerified] = useState(false);
  const [drafts, setDrafts] = useState<Record<string, string>>({});
  async function load(sync = false) {
    setLinks(await invoke<Link[]>("paired_devices", { sync }));
  }
  function change(action: object, message: string, done?: () => void) {
    return act(async () => {
      await invoke("device_action", { action });
      done?.();
      await load();
      await refresh();
    }, message);
  }
  return (
    <details
      onToggle={(e) => {
        if (e.currentTarget.open) void act(() => load(), "");
      }}
    >
      <summary>Pair my devices</summary>
      <p>
        Each device keeps its own key. A paired device can send text for review.
        Only the primary device can approve and publish it under the primary
        key. Circle rosters stay separate.
      </p>
      <p>
        This device’s key <code>{author}</code>
      </p>
      <Button
        onClick={() =>
          act(() => load(true), "Device requests, circles and private invitations synced.")
        }
      >
        Sync inbox once
      </Button>
      <p className="small muted">
        Both devices must sync with the same tracker. This also sends and receives
        circle updates and private invitations.
      </p>
      {links.map(({ account, device, pending, expires_at }) => {
        const primary = account === author;
        const expires = new Date(expires_at * 1000);
        const expired = Date.now() >= expires.getTime();
        return (
          <div key={account + device}>
            <strong>{primary ? "Authorized device" : "Primary account"}</strong>
            <p>
              <code>{primary ? device : account}</code>
            </p>
            <p>
              {expired ? "Expired" : "Expires"} {expires.toLocaleDateString()}
            </p>
            {primary ? (
              <>
                {pending && !expired && (
                  <>
                    <p>
                      Review the full Markdown below. Publishing makes this post
                      public under your key.
                    </p>
                    <pre
                      style={{
                        whiteSpace: "pre-wrap",
                        overflowWrap: "anywhere",
                      }}
                    >
                      {pending.body}
                    </pre>
                    <Button
                      variant="primary"
                      onClick={() =>
                        change(
                          {
                            action: "publish",
                            device,
                            signature: pending.signature,
                          },
                          "Published to MDT.",
                        )
                      }
                    >
                      Approve and publish
                    </Button>
                    <Button
                      onClick={() =>
                        change(
                          {
                            action: "dismiss",
                            device,
                            signature: pending.signature,
                          },
                          "Request dismissed.",
                        )
                      }
                    >
                      Dismiss
                    </Button>
                  </>
                )}
                <Button
                  onClick={() =>
                    change(
                      { action: "revoke", device },
                      "Device revoked. Pending requests from it will be ignored.",
                      () => setCode(""),
                    )
                  }
                >
                  Revoke device
                </Button>
              </>
            ) : (
              <>
                {!expired && (
                  <>
                    <Field>
                      <FieldLabel>Text to send for approval</FieldLabel>
                      <Textarea
                        value={drafts[account] ?? ""}
                        onValueChange={(body) =>
                          setDrafts({ ...drafts, [account]: body })
                        }
                      />
                    </Field>
                    <p className="small muted">
                      A new request replaces your previous pending request. Sync
                      both inboxes for delivery.
                    </p>
                    <Button
                      disabled={!drafts[account]?.trim()}
                      onClick={() =>
                        change(
                          { action: "request", account, body: drafts[account] },
                          "Signed and queued. Sync both devices to deliver.",
                          () => setDrafts({ ...drafts, [account]: "" }),
                        )
                      }
                    >
                      Queue signed request
                    </Button>
                  </>
                )}
                <Button
                  onClick={() =>
                    change(
                      { action: "forget", account },
                      "Link removed here. Revoke this key on the primary device to stop requests.",
                    )
                  }
                >
                  Forget primary account
                </Button>
              </>
            )}
          </div>
        );
      })}
      <details>
        <summary>Authorize a device from this primary account</summary>
        <Field>
          <FieldLabel>Other device’s key</FieldLabel>
          <Input
            value={device}
            onValueChange={(v) => {
              setDevice(v.trim());
              setVerified(false);
              setCode("");
            }}
          />
        </Field>
        <label>
          <input
            type="checkbox"
            checked={verified}
            onChange={(e) => setVerified(e.target.checked)}
          />{" "}
          I verified the full key on my other device.
        </label>
        <Button
          disabled={!verified || !valid(device) || device === author}
          onClick={() =>
            act(async () => {
              setCode(await invoke<string>("pair_device", { device }));
              setVerified(false);
              await load();
            }, "Share the authorization code with your other device.")
          }
        >
          Authorize for 90 days
        </Button>
        {code && (
          <Field>
            <FieldLabel>Signed authorization code</FieldLabel>
            <Textarea
              readOnly
              value={code}
              onFocus={(e) => e.target.select()}
            />
          </Field>
        )}
      </details>
      <details>
        <summary>Link this device to a primary account</summary>
        <Field>
          <FieldLabel>Verified primary account key</FieldLabel>
          <Input value={account} onValueChange={(v) => setAccount(v.trim())} />
        </Field>
        <Field>
          <FieldLabel>Signed authorization code from primary device</FieldLabel>
          <Textarea
            value={capsule}
            onValueChange={(v) => setCapsule(v.trim())}
          />
        </Field>
        <Button
          disabled={!capsule || !valid(account) || account === author}
          onClick={() =>
            act(async () => {
              await invoke("finish_pairing", { capsule, account });
              setCapsule("");
              setAccount("");
              await load();
            }, "Linked. Your regular composer still publishes under this device’s own key.")
          }
        >
          Link device
        </Button>
      </details>
    </details>
  );
}
