import { useEffect, useRef, useState } from "react";
import type { Attachment, Post } from "../../desktop/src/types";
import { MediaPlayer } from "../../desktop/src/Media";
import { PostContent, hasInlineMedia } from "../../desktop/src/PostContent";
import { verifiedMedia } from "./verified-media";

type Result = { url: string; preview: boolean } | "loading" | "failed";

export function Attachments({
  post,
}: {
  post: Pick<Post, "body" | "metadata">;
}) {
  const [results, setResults] = useState<Record<string, Result>>({});
  const requests = useRef(new Map<string, AbortController>());
  const urls = useRef(new Set<string>());
  useEffect(() => {
    const pending = requests.current;
    const active = urls.current;
    return () => {
      pending.forEach((controller) => controller.abort());
      pending.clear();
      active.forEach((url) => URL.revokeObjectURL(url));
      active.clear();
    };
  }, []);

  async function load(file: Attachment) {
    const { hash } = file;
    if (requests.current.has(hash)) return;
    const controller = new AbortController();
    requests.current.set(hash, controller);
    const update = (result: Result) =>
      setResults((current) => ({ ...current, [hash]: result }));
    update("loading");
    try {
      const blob = await verifiedMedia(
        file,
        AbortSignal.any([controller.signal, AbortSignal.timeout(60000)]),
      );
      if (controller.signal.aborted) return;
      const url = URL.createObjectURL(blob);
      urls.current.add(url);
      update({ url, preview: blob.type !== "application/octet-stream" });
    } catch {
      if (!controller.signal.aborted) update("failed");
    } finally {
      requests.current.delete(hash);
    }
  }

  const media = Object.fromEntries(
    Object.entries(results).flatMap(([hash, result]) =>
      typeof result === "object" && result.preview ? [[hash, result.url]] : [],
    ),
  );
  return (
    <>
      <PostContent
        body={post.body}
        attachments={post.metadata.attachments}
        full
        media={media}
      />
      {post.metadata.attachments.map((file) => {
        const result = results[file.hash];
        const label = file.name + " · " + (file.size / 1024).toFixed(1) + " KB";
        return (
          <figure key={file.hash}>
            {media[file.hash] && !hasInlineMedia(post.body, file.hash) && (
              <MediaPlayer file={file} url={media[file.hash]} />
            )}
            <figcaption>
              {typeof result === "object" ? (
                <>
                  <a href={result.url} download={file.name}>
                    Download {label}
                  </a>
                  <span className="small">
                    {" "}
                    · Hash verified
                    {result.preview ? "" : " · No inline preview"}
                  </span>
                </>
              ) : (
                <>
                  <button
                    type="button"
                    disabled={result === "loading"}
                    onClick={() => void load(file)}
                  >
                    {result === "loading" ? "Checking" : "Load and verify"}{" "}
                    {label}
                  </button>
                  {result === "failed" && (
                    <span role="alert">
                      {" "}
                      Couldn’t retrieve a verified copy. Try again.
                    </span>
                  )}
                </>
              )}
            </figcaption>
          </figure>
        );
      })}
    </>
  );
}
