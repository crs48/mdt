import { useEffect, useState, useSyncExternalStore } from "react";
import { LiveRoom } from "../../desktop/src/live";
import { LivePanel } from "../../desktop/src/LivePanel";
import BlockEditor from "../../desktop/src/BlockEditor";
function Guest({ live }: { live: LiveRoom }) {
  const { text, locked, post } = useSyncExternalStore(
    live.subscribe,
    live.snapshot,
  );
  useEffect(() => () => live.stop(), [live]);
  return (
    <>
      <LivePanel live={live} />
      {locked ? (
        <>
          <p>
            {post
              ? "Published as " + post.slice(0, 12) + "…"
              : "The host locked this version."}
          </p>
          <pre style={{ whiteSpace: "pre-wrap" }}>{text}</pre>
        </>
      ) : (
        <BlockEditor
          text={text}
          session={live.session}
          onChange={() => {}}
          configure={() => {}}
          files={[]}
          media={{}}
          disabled={false}
          placeholder="Write together…"
          source={null}
        />
      )}
    </>
  );
}
export default function Join() {
  const [live, setLive] = useState<LiveRoom>(),
    [name, setName] = useState(""),
    [error, setError] = useState(""),
    [busy, setBusy] = useState(false);
  return (
    <section className="join-draft">
      <h2>Write together</h2>
      {live ? (
        <Guest live={live} />
      ) : (
        <form
          onSubmit={async (e) => {
            e.preventDefault();
            setBusy(true);
            try {
              setLive(await LiveRoom.open(name, "", location.hash.slice(9)));
            } catch (e) {
              setError(String(e));
            } finally {
              setBusy(false);
            }
          }}
        >
          <p>
            Choose the public name that will appear beside lines you edit. The
            host can publish the shared draft at any time.
          </p>
          <input
            autoFocus
            maxLength={60}
            value={name}
            onChange={(e) => setName(e.target.value)}
            aria-label="Contributor name"
            placeholder="Your name"
          />
          <button disabled={!name.trim() || busy}>Join draft</button>
          {error && <p role="alert">{error}</p>}
        </form>
      )}
    </section>
  );
}
