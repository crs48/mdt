import { useState } from "react";
import { LockKeyhole } from "lucide-react";
import { Button } from "./components/ui";
import type { Card, Settings } from "./connect";
import "./connect-settings.css";

const messengers = [
  { id: "signal", name: "Signal", example: "https://signal.me/#eu/…" },
  { id: "telegram", name: "Telegram", example: "@username" },
  { id: "x", name: "X (Twitter)", example: "@username" },
  { id: "bluesky", name: "Bluesky", example: "name.bsky.social" },
];

type Props = {
  settings: Settings;
  people: [string, string][];
  save: (settings: Settings) => Promise<void>;
};

export function ConnectSettings({ settings, people, save }: Props) {
  const [draft, edit] = useState<Settings>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [saved, setSaved] = useState(false);
  const current = draft ?? settings;
  const { card, requests, calls, automatic, selected } = current;
  const messenger = messengers.find((m) => m.id === card?.service);

  function change(update?: Partial<Settings>) {
    setError("");
    setSaved(false);
    edit(update && { ...current, ...update });
  }

  function updateCard(card: Card | null) {
    // Consent for an old link never carries over to a new one.
    change({ card, automatic: false });
  }

  async function submit() {
    if (!draft || busy) return;
    setBusy(true);
    setError("");
    try {
      await save(draft);
      edit(undefined);
      setSaved(true);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="connect-settings">
      <h3>
        <LockKeyhole size={16} aria-hidden /> Private connections
      </h3>
      <p>
        MDT keeps your contact link off your public profile. People you share it
        with can keep a copy, even if you remove it later.
      </p>
      <fieldset disabled={busy}>
        <div className="connect-fields">
          <label>
            Preferred messenger
            <select
              value={card?.service ?? ""}
              onChange={(e) => {
                const service = e.target.value;
                updateCard(service ? { service, link: "" } : null);
              }}
            >
              <option value="">No contact link</option>
              {messengers.map(({ id, name }) => (
                <option key={id} value={id}>
                  {name}
                </option>
              ))}
            </select>
          </label>
          {card && messenger && (
            <label>
              {card.service === "signal"
                ? "Signal username link"
                : messenger.name + " handle or profile link"}
              <input
                type="text"
                autoComplete="off"
                autoCapitalize="none"
                spellCheck={false}
                value={card.link}
                maxLength={512}
                placeholder={messenger.example}
                onChange={(e) => updateCard({ ...card, link: e.target.value })}
              />
            </label>
          )}
        </div>
        {card && (
          <p>
            {card.service === "signal" &&
              "In Signal, open your profile and choose QR Code or Link. "}
            Leave out phone numbers and email addresses. Check your privacy
            settings in {messenger?.name} before sharing.
          </p>
        )}
        <div className="connect-fields">
          <label>
            Contact requests
            <select
              value={requests}
              onChange={(e) => {
                const requests = e.target.value as Settings["requests"];
                change({
                  requests,
                  automatic: requests !== "nobody" && automatic,
                });
              }}
            >
              <option value="mutuals">Mutuals only</option>
              <option value="anyone">Anyone</option>
              <option value="nobody">Nobody</option>
            </select>
          </label>
          <label>
            Call invitations
            <select
              value={calls}
              onChange={(e) =>
                change({ calls: e.target.value as Settings["calls"] })
              }
            >
              <option value="mutuals">Mutuals only</option>
              <option value="selected">Selected people</option>
              <option value="nobody">Nobody</option>
            </select>
          </label>
        </div>
        <p>
          Contact requests include invitations to discuss a post or write
          together.
        </p>
        {calls === "selected" && (
          <Callers
            people={people}
            selected={selected}
            choose={(selected) => change({ selected })}
          />
        )}
        {card && requests !== "nobody" && (
          <label className="connect-check">
            <input
              type="checkbox"
              checked={automatic}
              disabled={!card.link.trim()}
              onChange={(e) => change({ automatic: e.target.checked })}
            />
            Share my {messenger?.name} link automatically when a mutual requests
            it
          </label>
        )}
        {automatic && (
          <p>
            Only enable this if you trust everyone you follow. MDT relies on
            their app to confirm they follow you back.
          </p>
        )}
        <div className="connect-save">
          <Button
            type="button"
            variant="primary"
            disabled={!draft || busy || (!!card && !card.link.trim())}
            onClick={submit}
          >
            {busy ? "Saving…" : "Save connection settings"}
          </Button>
          {draft && (
            <Button type="button" variant="ghost" onClick={() => change()}>
              Cancel
            </Button>
          )}
          {saved && <p role="status">Saved</p>}
        </div>
        {error && <p role="alert">{error}</p>}
      </fieldset>
    </section>
  );
}

function Callers({
  people,
  selected,
  choose,
}: {
  people: Props["people"];
  selected: string[];
  choose: (selected: string[]) => void;
}) {
  const [query, search] = useState("");
  const names = new Map(people);
  const q = query.trim().toLowerCase();
  const ids = Array.from(new Set([...selected, ...names.keys()])).filter(
    (id) => !q || id.includes(q) || names.get(id)?.toLowerCase().includes(q),
  );
  return (
    <div className="connect-callers">
      <label>
        Allow calls from · {selected.length} of 128 selected
        <input
          type="search"
          placeholder="Search by name or public key"
          value={query}
          onChange={(e) => search(e.target.value)}
        />
      </label>
      <div>
        {ids.slice(0, 150).map((id) => {
          const checked = selected.includes(id);
          return (
            <label key={id} className="connect-check">
              <input
                type="checkbox"
                checked={checked}
                disabled={!checked && selected.length >= 128}
                onChange={() =>
                  choose(
                    checked
                      ? selected.filter((x) => x !== id)
                      : [...selected, id],
                  )
                }
              />
              <bdi>{names.get(id) || "Unknown author"}</bdi>
              <code title={id}>
                {id.slice(0, 8)}…{id.slice(-4)}
              </code>
            </label>
          );
        })}
        {!ids.length && (
          <p>{q ? "No matches." : "No people in your directory yet."}</p>
        )}
        {ids.length > 150 && <p>Search to find more people.</p>}
      </div>
    </div>
  );
}
