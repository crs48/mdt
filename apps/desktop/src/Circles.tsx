import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Button, Field, FieldLabel, Input, Textarea } from "./components/ui";
import type { Circle, Snapshot } from "./types";

const request = <T,>(value: object) =>
  invoke<T>("network_request", { request: value });
const short = (key: string) => key.slice(0, 12) + "…" + key.slice(-6);
export const circleAddress = (c: Circle) =>
  (c.handle || short(c.owner)) + "/o/" + c.label;

export function Circles({
  circles,
  identity,
  onConnect,
  author,
  refresh,
}: {
  circles: Circle[];
  identity: Snapshot["circle_identity"];
  onConnect: () => void;
  author: string;
  refresh: () => Promise<void>;
}) {
  const [id, select] = useState(""),
    [slug, setSlug] = useState(""),
    [recipient, setRecipient] = useState(""),
    [name, setName] = useState(""),
    [source, setSource] = useState("");
  const [manual, setManual] = useState(""),
    [sealed, setSealed] = useState(""),
    [busy, setBusy] = useState(false),
    [status, setStatus] = useState("");
  const [device, setDevice] = useState(""),
    [account, setAccount] = useState(""),
    [capsule, setCapsule] = useState(""),
    [verified, verify] = useState(false);
  const group = circles.find((c) => c.owner + c.id === id);
  const canManage =
    !!identity && group?.admin && group.handle === identity.handle;
  const copyFrom = circles.find(
    (c) => c.owner + c.id === source && !c.pending && c !== group,
  );
  const copies =
    copyFrom?.members.filter(
      (m) => !group?.members.some((n) => n.author === m.author),
    ) ?? [];
  async function act(task: () => Promise<void>, message: string) {
    setBusy(true);
    setStatus("");
    try {
      await task();
      setStatus(message);
    } catch (error) {
      setStatus(String(error));
    } finally {
      setBusy(false);
    }
  }
  async function change(value: object) {
    await request(value);
    await refresh();
  }
  function member(key: string, active: boolean) {
    return act(async () => {
      setSealed(
        await request<string>({
          method: "circle_invitation",
          id: group!.id,
          recipient: key,
          name,
          active,
        }),
      );
      setRecipient("");
      setName("");
      await refresh();
    }, "Roster saved. Encrypted updates are queued for sync.");
  }
  return (
    <details
      className="advanced-connection"
      open={circles.some((c) => c.pending) || undefined}
    >
      <summary>
        Circles{" "}
        <span>
          {circles.some((c) => c.pending)
            ? "Invitations to review"
            : "Private membership for public posts"}
        </span>
      </summary>
      <div className="settings-stack">
        <fieldset disabled={busy}>
          {!identity ? (
            <div>
              <p>Connect Bluesky to create, join, or post to circles.</p>
              <Button variant="primary" onClick={onConnect}>
                Connect Bluesky in Profile
              </Button>
            </div>
          ) : identity.verified ? (
            <p>
              Verified for circles as <strong>@{identity.handle}</strong>
            </p>
          ) : (
            <div>
              <p>
                Signed in as <strong>@{identity.handle}</strong>. MDT checks
                your existing proof when you use a circle.
              </p>
              <p className="small muted">
                Verifying here can publish or renew a public link between your
                Bluesky account and MDT key. Circle names and members stay
                private.
              </p>
              <Button
                onClick={() =>
                  act(
                    () =>
                      change({
                        method: "verify_circle_identity",
                        publish: true,
                      }),
                    "Your Bluesky account and MDT key match.",
                  )
                }
              >
                Verify Bluesky for circles
              </Button>
            </div>
          )}
          <p>
            Members see the group name and roster. Anyone can read the public
            post and its group ID.
          </p>
          <Button
            onClick={() =>
              act(
                () => change({ method: "sync_circles" }),
                "Circle inbox is up to date. Background sync is enabled.",
              )
            }
          >
            Sync circle inbox
          </Button>
          <Button
            onClick={() =>
              act(
                () =>
                  invoke("save_setting", { key: "circle-sync", value: "off" }),
                "Automatic circle sync is paused on this device.",
              )
            }
          >
            Pause sync
          </Button>
          <Button
            onClick={() =>
              act(
                () => navigator.clipboard.writeText(author),
                "Copied your MDT author key.",
              )
            }
          >
            Copy my author key
          </Button>
          {circles
            .filter((c) => c.pending)
            .map((c) => (
              <div key={c.owner + c.id}>
                <strong>Invitation to {circleAddress(c)}</strong>
                <p title={c.owner}>
                  Creator {short(c.owner)} · {c.members.length} people
                </p>
                <details>
                  <summary>Review invited people</summary>
                  <p>
                    MDT checks the host’s Bluesky handle and signing key when
                    you join. The host supplies the member names.
                  </p>
                  <code>{c.owner}</code>
                  <ul>
                    {c.members.map((m) => (
                      <li key={m.author} title={m.author}>
                        {m.name || short(m.author)}
                      </li>
                    ))}
                  </ul>
                </details>
                {[true, false].map((active) => (
                  <Button
                    key={String(active)}
                    disabled={active && !identity}
                    onClick={() =>
                      act(
                        () =>
                          change({
                            method: "choose_circle",
                            owner: c.owner,
                            id: c.id,
                            active,
                          }),
                        active ? "Joined circle." : "Invitation declined.",
                      )
                    }
                  >
                    {active ? "Join" : "Decline"}
                  </Button>
                ))}
              </div>
            ))}
          <Field>
            <FieldLabel>Circle</FieldLabel>
            <select
              value={id}
              onChange={(e) => {
                select(e.target.value);
                setSlug(
                  circles.find((c) => c.owner + c.id === e.target.value)
                    ?.label ?? "",
                );
                setSource("");
                setSealed("");
              }}
            >
              <option value="">Create a circle</option>
              {circles
                .filter((c) => !c.pending)
                .map((c) => (
                  <option key={c.owner + c.id} value={c.owner + c.id}>
                    {circleAddress(c)}
                  </option>
                ))}
            </select>
          </Field>
          {identity && (!group || group.admin) && (
            <>
              <Field>
                <FieldLabel>Group name</FieldLabel>
                <Input
                  placeholder="engineers"
                  value={slug}
                  onValueChange={setSlug}
                />
              </Field>
              <small>Use lowercase letters, numbers and single hyphens.</small>
              {group && !canManage && (
                <p>
                  Save this circle as @{identity.handle} to update its address
                  for members.
                </p>
              )}
              <Button
                disabled={
                  slug.length > 63 || !/^[a-z0-9]+(-[a-z0-9]+)*$/.test(slug)
                }
                onClick={() =>
                  act(async () => {
                    const c = await request<Circle>({
                      method: "save_circle",
                      id: group?.id ?? null,
                      label: slug,
                    });
                    await refresh();
                    select(c.owner + c.id);
                  }, "Circle saved.")
                }
              >
                {group
                  ? canManage
                    ? "Rename circle"
                    : "Save verified address"
                  : "Create circle"}
              </Button>
            </>
          )}
          {group && (
            <>
              <h3>{circleAddress(group)}</h3>
              <p title={group.owner}>Creator {short(group.owner)}</p>
              <ul>
                {group.members.map((m) => (
                  <li key={m.author}>
                    <span title={m.author}>
                      {m.name ? m.name + " · " : ""}
                      {short(m.author)}
                    </span>{" "}
                    {canManage && m.author !== group.owner && (
                      <Button onClick={() => member(m.author, false)}>
                        Remove
                      </Button>
                    )}
                  </li>
                ))}
              </ul>
              {canManage && (
                <>
                  <Field>
                    <FieldLabel>Member’s MDT author key</FieldLabel>
                    <Input value={recipient} onValueChange={setRecipient} />
                  </Field>
                  <Field>
                    <FieldLabel>Member name (optional)</FieldLabel>
                    <Input value={name} onValueChange={setName} />
                  </Field>
                  <Button
                    disabled={!/^[a-f0-9]{64}$/.test(recipient.trim())}
                    onClick={() => member(recipient.trim(), true)}
                  >
                    Invite member
                  </Button>
                  {circles.some((c) => !c.pending && c !== group) && (
                    <details>
                      <summary>Copy members from another circle</summary>
                      <select
                        aria-label="Source circle"
                        value={source}
                        onChange={(e) => setSource(e.target.value)}
                      >
                        <option value="">Choose a circle</option>
                        {circles
                          .filter((c) => !c.pending && c !== group)
                          .map((c) => (
                            <option key={c.owner + c.id} value={c.owner + c.id}>
                              {circleAddress(c)}
                            </option>
                          ))}
                      </select>
                      {copyFrom && (
                        <p>
                          {copies
                            .map((m) => m.name || short(m.author))
                            .join(", ") || "Everyone is already a member."}
                        </p>
                      )}
                      <Button
                        disabled={!copies.length}
                        onClick={() =>
                          act(
                            () =>
                              change({
                                method: "copy_circle_members",
                                id: group.id,
                                source_owner: copyFrom!.owner,
                                source_id: copyFrom!.id,
                              }),
                            "Invitations queued. Each circle keeps its own roster.",
                          )
                        }
                      >
                        Invite {copies.length} people
                      </Button>
                    </details>
                  )}
                </>
              )}
              {!group.admin && group.owner !== author && (
                <Button
                  onClick={() =>
                    act(async () => {
                      await change({
                        method: "unsubscribe_circle",
                        id: group.id,
                        owner: group.owner,
                      });
                      select("");
                      setSlug("");
                    }, "Unsubscribed.")
                  }
                >
                  Unsubscribe
                </Button>
              )}
            </>
          )}
          <details>
            <summary>Transfer an invitation directly</summary>
            {sealed && (
              <Field>
                <FieldLabel>Encrypted update to share</FieldLabel>
                <Textarea
                  readOnly
                  value={sealed}
                  onFocus={(e) => e.target.select()}
                />
              </Field>
            )}
            <Field>
              <FieldLabel>Encrypted update you received</FieldLabel>
              <Textarea value={manual} onValueChange={setManual} />
            </Field>
            <Button
              disabled={!manual.trim()}
              onClick={() =>
                act(async () => {
                  await change({
                    method: "accept_circle",
                    ticket: manual.trim(),
                  });
                  setManual("");
                }, "Membership updated.")
              }
            >
              Apply update
            </Button>
          </details>
          <details>
            <summary>Pair my devices</summary>
            <p>
              A paired device can sign posts as you and read your circle inbox.
              It gets a copy of your signing key. You cannot revoke this device
              separately. Verify both keys and pair only devices you control.
            </p>
            <p>
              This device’s key <code>{author}</code>
            </p>
            <Field>
              <FieldLabel>New device’s key</FieldLabel>
              <Input
                value={device}
                onValueChange={(v) => {
                  setDevice(v);
                  verify(false);
                  setCapsule("");
                }}
              />
            </Field>
            <label>
              <input
                type="checkbox"
                checked={verified}
                onChange={(e) => verify(e.target.checked)}
              />{" "}
              I verified this key on my new device.
            </label>
            <Button
              disabled={!verified || !/^[0-9a-f]{64}$/.test(device)}
              onClick={() =>
                act(
                  async () =>
                    setCapsule(await invoke<string>("pair_device", { device })),
                  "Transfer the encrypted pairing code to your new device.",
                )
              }
            >
              Authorize device
            </Button>
            <Field>
              <FieldLabel>Encrypted pairing code</FieldLabel>
              <Textarea value={capsule} onValueChange={setCapsule} />
            </Field>
            <Field>
              <FieldLabel>Primary account key (on new device)</FieldLabel>
              <Input value={account} onValueChange={setAccount} />
            </Field>
            <Button
              disabled={!capsule || !/^[a-f0-9]{64}$/.test(account)}
              onClick={() =>
                act(
                  () => invoke("finish_pairing", { capsule, account }),
                  "Paired. Restart MDT, then sync the circle inbox.",
                )
              }
            >
              Link this fresh profile
            </Button>
          </details>
        </fieldset>
        {status && <p role="status">{status}</p>}
      </div>
    </details>
  );
}
