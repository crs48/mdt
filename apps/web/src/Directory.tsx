import { useEffect, useState } from "react";
import { boundedBody } from "./verified-media";
import { communities, type Community } from "./communities";

function Listing({ entry }: { entry: Community }) {
  const {
    community,
    origin,
    description,
    content,
    required_tag,
    members_only,
    key,
  } = entry;
  return (
    <li>
      <h3>{community}</h3>
      <a href={origin + "/v1/info"} rel="noreferrer">
        {origin}
      </a>
      {description && <p>{description}</p>}
      <p className="small">
        {members_only ? "Members publish" : "Open publishing"}
        {required_tag && <> · #{required_tag} required</>}
        {content ? (
          <>
            {" "}
            ·{" "}
            <a
              href={origin + "/v1/communities/" + community + "/posts"}
              rel="noreferrer"
            >
              Recent posts (JSON)
            </a>
          </>
        ) : (
          " · Witness only"
        )}
      </p>
      <details>
        <summary>Subscribe with the CLI</summary>
        <p className="small">
          Check the full witness key with the community before subscribing.
        </p>
        <code>
          mdt communities subscribe '{origin}' {community} --key {key}
        </code>
      </details>
    </li>
  );
}

export function Directory() {
  const [entries, setEntries] = useState<Community[]>();
  const [status, setStatus] = useState("Loading communities…");
  useEffect(() => {
    const controller = new AbortController();
    void fetch("/v1/communities", {
      signal: AbortSignal.any([controller.signal, AbortSignal.timeout(15000)]),
      credentials: "omit",
      redirect: "error",
    })
      .then(async (response) => {
        if (response.status === 404) return [];
        if (!response.ok) throw new Error("Unavailable directory");
        const bytes = await boundedBody(response, 64 * 1024);
        return communities(
          JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(bytes)),
          location.origin,
        );
      })
      .then((entries) => {
        if (!controller.signal.aborted) setEntries(entries);
      })
      .catch(() => {
        if (!controller.signal.aborted)
          setStatus("The community directory is unavailable.");
      });
    return () => controller.abort();
  }, []);
  return (
    <section className="public-directory">
      <h2>Communities</h2>
      {entries?.length ? (
        <ul>
          {entries.map((entry) => (
            <Listing key={entry.origin + "/" + entry.community} entry={entry} />
          ))}
        </ul>
      ) : (
        <p role="status">
          {entries ? "This tracker lists no public communities." : status}
        </p>
      )}
    </section>
  );
}
