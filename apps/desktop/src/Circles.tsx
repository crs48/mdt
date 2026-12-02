import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Button, Field, FieldLabel, Input, Textarea } from "./components/ui";
import type { Circle } from "./types";

const request = <T,>(value: object) =>
  invoke<T>("network_request", { request: value });

export function Circles({
  circles,
  author,
  refresh,
}: {
  circles: Circle[];
  author: string;
  refresh: () => Promise<void>;
}) {
  const [id, setId] = useState("");
  const [label, setLabel] = useState("");
  const [recipient, setRecipient] = useState("");
  const [members, setMembers] = useState<string[]>([]);
  const [ticket, setTicket] = useState("");
  const [incoming, setIncoming] = useState("");
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const owned = circles.filter((c) => c.owner === author);
  useEffect(() => {
    let current = true;
    setMembers([]);
    if (id)
      request<string[]>({ method: "circle_members", id })
        .then((value) => {
          if (current) setMembers(value);
        })
        .catch((e) => {
          if (current) setMessage(String(e));
        });
    return () => {
      current = false;
    };
  }, [id, ticket]);
  async function run(task: () => Promise<void>) {
    setBusy(true);
    setMessage("");
    try {
      await task();
    } catch (e) {
      setMessage(String(e));
    } finally {
      setBusy(false);
    }
  }
  async function invite(to: string, active: boolean) {
    const value = await request<string>({
      method: "circle_invitation",
      id,
      recipient: to.trim(),
      active,
    });
    setTicket(value);
    setRecipient("");
    setMessage(
      active
        ? "Send the invitation privately to this person."
        : "Send the removal privately so their app can update its feed.",
    );
  }
  return (
    <details className="advanced-connection">
      <summary>Circles</summary>
      <div className="advanced-connection-body circle-manager">
        <p>Circle posts are public. Your member list stays on this device.</p>
        <fieldset disabled={busy}>
          <Field>
            <FieldLabel>Your circles</FieldLabel>
            <select
              aria-label="Your circles"
              value={id}
              onChange={(e) => {
                const next = e.target.value;
                setId(next);
                setLabel(owned.find((c) => c.id === next)?.label ?? "");
                setTicket("");
                setMessage("");
              }}
            >
              <option value="">New circle</option>
              {owned.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.label} · {c.id}
                </option>
              ))}
            </select>
          </Field>
          <Field>
            <FieldLabel>Circle name</FieldLabel>
            <Input
              value={label}
              onValueChange={setLabel}
              placeholder="Oakland Friends"
            />
          </Field>
          <Button
            disabled={!label.trim()}
            onClick={() =>
              run(async () => {
                const c = await request<Circle>({
                  method: "save_circle",
                  id: id || null,
                  label,
                });
                await refresh();
                setId(c.id);
                setLabel(c.label);
                setTicket("");
              })
            }
          >
            {id ? "Rename circle" : "Create circle"}
          </Button>
          {id && (
            <>
              <Field>
                <FieldLabel>Member’s MDT author key</FieldLabel>
                <Input value={recipient} onValueChange={setRecipient} />
              </Field>
              <Button
                disabled={!recipient.trim()}
                onClick={() => run(() => invite(recipient, true))}
              >
                Create invitation
              </Button>
              {members.map((key) => (
                <div className="file-row" key={key}>
                  <code title={key}>
                    {key.slice(0, 12)}…{key.slice(-6)}
                  </code>
                  <Button onClick={() => run(() => invite(key, false))}>
                    Remove
                  </Button>
                </div>
              ))}
              {ticket && (
                <Field>
                  <FieldLabel>Private membership update</FieldLabel>
                  <Textarea
                    readOnly
                    value={ticket}
                    onFocus={(e) => e.target.select()}
                  />
                  <Button
                    onClick={() =>
                      run(async () => {
                        await navigator.clipboard.writeText(ticket);
                        setMessage("Copied.");
                      })
                    }
                  >
                    Copy update
                  </Button>
                </Field>
              )}
            </>
          )}
          <h3>Join a circle</h3>
          <Button
            onClick={() =>
              run(async () => {
                await navigator.clipboard.writeText(author);
                setMessage(
                  "Your author key is copied. Share it with the circle owner.",
                );
              })
            }
          >
            Copy my author key
          </Button>
          <Field>
            <FieldLabel>Private invitation or removal</FieldLabel>
            <Textarea value={incoming} onValueChange={setIncoming} />
          </Field>
          <Button
            disabled={!incoming.trim()}
            onClick={() =>
              run(async () => {
                await request({
                  method: "accept_circle",
                  ticket: incoming.trim(),
                });
                await refresh();
                setIncoming("");
                setMessage("Membership update processed.");
              })
            }
          >
            Apply update
          </Button>
          {circles
            .filter((c) => c.owner !== author)
            .map((c) => (
              <div className="file-row" key={c.owner + c.id}>
                <span>
                  {c.label}
                  <small>
                    {c.owner.slice(0, 12)}… · {c.id}
                  </small>
                </span>
                <Button
                  onClick={() =>
                    run(async () => {
                      await request({
                        method: "unsubscribe_circle",
                        owner: c.owner,
                        id: c.id,
                      });
                      await refresh();
                    })
                  }
                >
                  Unsubscribe
                </Button>
              </div>
            ))}
        </fieldset>
        {message && <p role="status">{message}</p>}
      </div>
    </details>
  );
}
