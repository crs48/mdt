import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Tooltip, TooltipContent, TooltipTrigger } from "@ui-sdk/react/tooltip";
import {
  ArrowDown,
  ArrowUp,
  File,
  FileText,
  Image,
  Music,
  ShieldCheck,
  Video,
} from "lucide-react";
import { duration, size, type Transfer } from "./transferStats";

function describe({ kind, content }: Transfer) {
  if (kind === "proofs")
    return { Icon: ShieldCheck, label: "Signature update" };
  if (kind === "posts") {
    const count = content?.count;
    return {
      Icon: FileText,
      label: !count ? "Posts" : count === 1 ? "Post" : `${count} posts`,
    };
  }
  const mime = content?.mime?.toLowerCase() ?? "";
  if (/^image\/(png|jpeg|webp|gif|avif)$/.test(mime))
    return { Icon: Image, label: "Image", preview: "image" as const };
  if (/^video\/(mp4|webm|ogg|quicktime)$/.test(mime))
    return { Icon: Video, label: "Video", preview: "video" as const };
  if (/^audio\/(mpeg|mp4|wav|x-wav|ogg|webm|flac|aac|x-m4a)$/.test(mime))
    return { Icon: Music, label: "Audio", preview: "audio" as const };
  return {
    Icon: File,
    label: mime === "application/pdf" ? "PDF" : "Attachment",
  };
}

// Mounted only while the tooltip is open. Never use a URL from post text.
function LocalPreview({
  id,
  type,
  mime,
  name,
}: {
  id: number;
  mime: string;
  type: "image" | "video" | "audio";
  name: string;
}) {
  const [src, setSrc] = useState<string | null>();
  const [length, setLength] = useState<number>();
  useEffect(() => {
    let current = true;
    let url: string | undefined;
    invoke<ArrayBuffer>("transfer_preview", { id })
      .then((bytes) => {
        if (!current) return;
        if (bytes?.byteLength)
          url = URL.createObjectURL(new Blob([bytes], { type: mime }));
        setSrc(url ?? null);
      })
      .catch(() => {
        if (current) setSrc(null);
      });
    return () => {
      current = false;
      if (url) URL.revokeObjectURL(url);
    };
  }, [id, mime]);
  if (!src)
    return (
      <small>
        {src === null
          ? "Preview unavailable on this device."
          : "Loading preview…"}
      </small>
    );
  const failed = () => setSrc(null);
  if (type === "image") return <img src={src} alt={name} onError={failed} />;
  if (type === "video")
    return (
      <video
        src={src + "#t=0.001"}
        aria-label={name}
        muted
        playsInline
        preload="metadata"
        onError={failed}
      />
    );
  return (
    <>
      <audio
        src={src}
        muted
        preload="metadata"
        onError={failed}
        onLoadedMetadata={(event) => setLength(event.currentTarget.duration)}
      />
      {length !== undefined && Number.isFinite(length) && (
        <small>Audio length · {duration(length * 1000)}</small>
      )}
    </>
  );
}

export function TransferContent({ row }: { row: Transfer }) {
  const [open, setOpen] = useState(false);
  // Keep neighboring bylines accessible when scanning down the table.
  const beside = open && window.innerWidth >= 880;
  const { Icon, label, preview } = describe(row);
  const { author, filename, excerpt, count } = row.content ?? {};
  const upload = row.direction === "upload";
  const Arrow = upload ? ArrowUp : ArrowDown;
  const title = author || label;
  const batch = row.kind === "posts" && (count ?? 0) > 1;
  const detail =
    filename || (batch ? null : excerpt) || (author ? label : null);
  const waiting = !upload && row.state !== "complete";
  return (
    <Tooltip toggleable delay={240} type="description" onOpenChange={setOpen}>
      <TooltipTrigger
        className="transfer-item"
        aria-label={`${upload ? "Upload" : "Download"} preview, ${title}${detail ? ", " + detail : ""}`}
      >
        <Arrow className={upload ? "up" : "down"} aria-hidden />
        <span className="transfer-item-copy">
          <strong dir="auto">{title}</strong>
          {detail && (
            <span>
              <Icon aria-hidden />
              <bdi>{detail}</bdi>
            </span>
          )}
        </span>
      </TooltipTrigger>
      <TooltipContent
        className="transfer-tip transfer-preview"
        side={beside ? "right" : "top"}
        align={beside ? "center" : "start"}
        sideOffset={7}
        collisionPadding={12}
      >
        <div className="transfer-preview-head">
          <Icon aria-hidden />
          <strong dir="auto">{title}</strong>
          <small>
            {author && `${label} · `}
            {size(row.total_bytes ?? row.bytes)}
          </small>
        </div>
        {open &&
          preview &&
          (waiting ? (
            <small>
              {row.state === "active"
                ? "Preview available after MDT verifies the download."
                : "Download interrupted before verification."}
            </small>
          ) : (
            <LocalPreview
              id={row.id}
              type={preview}
              mime={row.content?.mime ?? ""}
              name={filename || label}
            />
          ))}
        {excerpt && <p dir="auto">{excerpt}</p>}
        {filename && <small dir="auto">{filename}</small>}
        {row.kind === "proofs" && (
          <p>
            Peers use these proofs to verify the signatures on posts they
            already have.
          </p>
        )}
        {batch && !excerpt && (
          <p>This transfer contains several posts synced together.</p>
        )}
        {!row.content && row.kind !== "proofs" && (
          <p>
            {waiting && row.state === "active"
              ? "Details appear after verification."
              : "No public preview is available."}
          </p>
        )}
      </TooltipContent>
    </Tooltip>
  );
}
