import { useState, useSyncExternalStore } from "react";
import { Byline } from "./Byline";
import type { LiveRoom } from "./live";
export function LivePanel({
  live,
  close,
  disabled,
  invitation,
}: {
  live: LiveRoom;
  close?: () => void;
  disabled?: boolean;
  invitation?: React.ReactNode;
}) {
  const state = useSyncExternalStore(live.subscribe, live.snapshot);
  const [copy, set] = useState("");
  return (
    <div className="live-panel">
      <div>
        <strong role="status">{state.status}</strong>
        {live.link && !state.locked && (
          <button
            type="button"
            onClick={() =>
              navigator.clipboard.writeText(live.link).then(
                () => set("Copied"),
                () => set(live.link),
              )
            }
          >
            Copy invite link
          </button>
        )}
        {close && (
          <button type="button" disabled={disabled} onClick={close}>
            End session
          </button>
        )}
      </div>
      {live.link && !state.locked && invitation}
      {copy && <small>{copy}</small>}
      {!state.locked && (
        <small>
          Anyone with the link can read and edit for up to four hours. Only the
          host can publish.
        </small>
      )}
      {state.credits.authors.length > 0 && (
        <Byline text={state.text} credits={state.credits} />
      )}
    </div>
  );
}
