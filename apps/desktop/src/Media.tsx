import { useEffect, useState, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Download, FileText, Maximize2, X, CloudOff } from "lucide-react";
import type { Attachment } from "./types";
import { hasInlineMedia } from "./PostContent";

export type MediaMap = Record<string, string>;
export function MediaPlayer({
  file,
  url,
  alt,
}: {
  file: Attachment;
  url: string;
  alt?: string;
}) {
  const [failed, fail] = useState(false);
  const viewer = useRef<HTMLDialogElement>(null);
  const name = alt || file.name;
  if (url === "download-only") return null;
  if (url.startsWith("post:"))
    return (
      <NativePreview
        key={url + "/" + file.hash}
        id={url.slice(5)}
        file={file}
        alt={alt}
      />
    );
  if (failed)
    return (
      <span className="media-error">
        Preview unavailable. Save the file to open it in another app.
      </span>
    );
  const props = { src: url, "aria-label": name, onError: () => fail(true) };
  if (/^image\/(png|jpeg|webp|gif|avif)$/.test(file.mime))
    return (
      <>
        <button
          type="button"
          className="picture"
          aria-label={"Expand " + name}
          onClick={() => viewer.current?.showModal()}
        >
          <img {...props} loading="lazy" alt={name} />
          <Maximize2 size={16} />
        </button>
        <dialog
          ref={viewer}
          className="viewer"
          aria-label={name}
          onClick={(e) => {
            e.stopPropagation();
            viewer.current?.close();
          }}
        >
          <button aria-label="Close image" data-tip="Close image|Esc">
            <X />
          </button>
          <img src={url} alt={name} loading="lazy" />
        </dialog>
      </>
    );
  if (file.mime.startsWith("video/"))
    return <video {...props} playsInline controls preload="none" />;
  if (file.mime.startsWith("audio/"))
    return <audio {...props} controls preload="none" />;
  return null;
}

// A post reference never becomes a URL. On demand, Rust checks the post,
// publication state, digest and format and returns the very bytes it verified.
function NativePreview({
  id,
  file,
  alt,
}: {
  id: string;
  file: Attachment;
  alt?: string;
}) {
  const [requested, request] = useState(false);
  const [source, setSource] = useState<string>();
  const [failed, fail] = useState(false);
  const { hash, name, mime, size } = file;
  useEffect(() => {
    if (!requested) return;
    let disposed = false;
    let url: string | undefined;
    void invoke<ArrayBuffer>("preview_media", {
      id,
      attachment: { hash, name, mime, size },
    })
      .then((bytes) => {
        if (disposed) return;
        url = URL.createObjectURL(new Blob([bytes], { type: mime }));
        setSource(url);
      })
      .catch(() => {
        if (!disposed) fail(true);
      });
    return () => {
      disposed = true;
      if (url) URL.revokeObjectURL(url);
    };
  }, [requested, id, hash, name, mime, size]);
  if (!/^(image|video|audio)\//.test(mime)) return null;
  if (failed) return <span className="media-error">Preview unavailable</span>;
  if (source) return <MediaPlayer file={file} url={source} alt={alt} />;
  return (
    <button type="button" disabled={requested} onClick={() => request(true)}>
      {requested ? "Checking…" : "Preview " + (alt || name)}
    </button>
  );
}

// The signer appends standalone media links to Markdown. Show those as a gallery,
// preserving any inline references the author placed inside the text.
export function withoutGallery(body: string, files: Attachment[]) {
  let text = body;
  for (const file of [...files].reverse()) {
    const suffix = "](media/" + file.hash + ")\n";
    if (!text.endsWith(suffix)) continue;
    const start = text.lastIndexOf("\n\n");
    if (
      start >= 0 &&
      /^!?\[[^\n]*$/.test(text.slice(start + 2, -suffix.length))
    )
      text = text.slice(0, start);
  }
  return text;
}
export function Gallery({
  files,
  media,
  body = "",
  remove,
  save,
  disabled,
}: {
  files: Attachment[];
  media: MediaMap;
  body?: string;
  remove?: (a: Attachment) => void;
  save?: (a: Attachment) => void;
  disabled?: boolean;
}) {
  if (!files.length) return null;
  return (
    <div className="gallery">
      {files.map((file) => {
        const url = media[file.hash];
        return (
          <div className="asset" key={file.hash}>
            {url && !hasInlineMedia(body, file.hash) && (
              <MediaPlayer key={url} file={file} url={url} />
            )}
            <div className="asset-info">
              {url ? <FileText size={16} /> : <CloudOff size={16} />}
              <span title={file.name}>
                {file.name}
                <small>
                  {file.size >= 1048576
                    ? (file.size / 1048576).toFixed(1) + " MB"
                    : Math.ceil(file.size / 1024) + " KB"}
                  {!url && " · Waiting for a peer"}
                </small>
              </span>
              {remove ? (
                <button
                  disabled={disabled}
                  aria-label={"Remove " + file.name}
                  onClick={() => remove(file)}
                >
                  <X size={15} />
                </button>
              ) : (
                save && (
                  <button
                    disabled={disabled || !url}
                    aria-label={"Save " + file.name}
                    onClick={() => save(file)}
                  >
                    <Download size={15} /> Save
                  </button>
                )
              )}
            </div>
          </div>
        );
      })}
    </div>
  );
}
