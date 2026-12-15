import { useState, type ReactNode } from "react";
import { type Card, webUrl } from "./display";
export function provider(value: string) {
  const u = webUrl(value);
  if (!u || u.protocol !== "https:" || u.port) return;
  const host = u.hostname.replace(/^www\./, "");
  const path = u.pathname;
  if (
    [
      "youtube.com",
      "m.youtube.com",
      "youtu.be",
      "youtube-nocookie.com",
    ].includes(host)
  ) {
    const id =
      host === "youtu.be"
        ? path.slice(1)
        : path === "/watch"
          ? u.searchParams.get("v")
          : path.match(/^\/(?:embed|shorts|live)\/([^/]+)/)?.[1];
    if (id && /^[\w-]{11}$/.test(id))
      return {
        name: "YouTube",
        src: "https://www.youtube-nocookie.com/embed/" + id,
      };
  }
  const item = path.match(
    /^\/(?:intl-[\w-]+\/)?(album|playlist|show|episode|artist|track)\/([a-zA-Z0-9]{22})\/?$/,
  );
  if (host === "open.spotify.com" && item)
    return {
      name: "Spotify",
      src: "https://open.spotify.com/embed/" + item[1] + "/" + item[2],
      height: 152,
    };
  const tweet = path.match(/^\/(?:\w+|i\/web)\/status\/(\d{1,20})(?:\/|$)/);
  if (["twitter.com", "mobile.twitter.com", "x.com"].includes(host) && tweet)
    return {
      name: "X post",
      src:
        "https://platform.twitter.com/embed/Tweet.html?dnt=true&id=" + tweet[1],
      height: 480,
    };
  const video = path.match(/^\/(?:video\/)?(\d+)\/?$/);
  if (["vimeo.com", "player.vimeo.com"].includes(host) && video)
    return {
      name: "Vimeo",
      src: "https://player.vimeo.com/video/" + video[1] + "?dnt=1",
    };
}
export function LinkCard({
  card,
  children,
}: {
  card: Card;
  children?: ReactNode;
}) {
  const [loaded, setLoaded] = useState("");
  const host = webUrl(card.url)?.host;
  const embed = provider(card.url);
  if (!host) return <>{children}</>;
  const open = loaded === card.url;
  return (
    <span className="link-card">
      {embed && open && (
        <iframe
          title={embed.name}
          src={embed.src}
          sandbox="allow-scripts allow-same-origin allow-presentation"
          allow="fullscreen; encrypted-media; picture-in-picture"
          referrerPolicy="strict-origin-when-cross-origin"
          style={embed.height ? { height: embed.height } : undefined}
        />
      )}
      <a href={card.url} target="_blank" rel="noopener noreferrer">
        {!open && card.image && <img alt="" src={card.image} loading="lazy" />}
        <span>
          <small>
            {card.icon && <img src={card.icon} alt="" />}
            {host}
            {card.site && " · " + card.site}
          </small>
          <strong>{card.title || children || card.url}</strong>
          {card.description && <span>{card.description}</span>}
        </span>
      </a>
      {embed && (
        <button
          type="button"
          aria-expanded={open}
          onClick={() => setLoaded(open ? "" : card.url)}
        >
          {open ? "Close" : "Load"} {embed.name}
        </button>
      )}
    </span>
  );
}
