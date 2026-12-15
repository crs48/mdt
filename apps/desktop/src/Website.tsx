import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { Globe2, Plus, Trash2 } from "lucide-react";
import { Button, Field, FieldLabel, Input, Textarea } from "./components/ui";
import type { Snapshot } from "./types";
import { Sheet } from "./FeedTools";
import "./website.css";

type Person = {
  name: string;
  url: string;
  note: string;
  start: string;
  author: string;
};
type Site = {
  url: string;
  bio: string;
  about: string;
  avatar: string;
  hosting: "pages" | "scheduled" | "live";
  theme: "mdt" | "paper" | "night" | "studio";
  pin: string;
  links: { label: string; url: string }[];
  recommendations: Person[];
};
type Draft = { settings: Site; posts: { id: string; title: string }[] };
const modes = [
  [
    "pages",
    "GitHub Pages",
    "Export a complete snapshot. Push the folder to GitHub to update your site.",
  ],
  [
    "scheduled",
    "GitHub Pages · automatic",
    "GitHub Actions checks your public tracker cache twice an hour. Readers get static pages.",
  ],
  [
    "live",
    "Live server",
    "Railway, Vercel or a VPS. Open homepages check the tracker every 15 seconds.",
  ],
] as const;

async function avatar(file: File) {
  if (
    file.size > 8 * 1024 * 1024 ||
    !["image/jpeg", "image/png", "image/webp"].includes(file.type)
  )
    throw Error("Choose a JPEG, PNG or WebP under 8 MB.");
  const image = await createImageBitmap(file);
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 400;
  const side = Math.min(image.width, image.height);
  canvas
    .getContext("2d")!
    .drawImage(
      image,
      (image.width - side) / 2,
      (image.height - side) / 2,
      side,
      side,
      0,
      0,
      400,
      400,
    );
  image.close();
  return canvas.toDataURL("image/jpeg", 0.85);
}

export function Website({ data }: { data: Snapshot }) {
  const [draft, setDraft] = useState<Draft>();
  const [error, setError] = useState("");
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);
  const [tab, setTab] = useState("Appearance");
  useEffect(() => {
    let current = true;
    invoke<Draft>("site_settings")
      .then((result) => {
        if (current) setDraft(result);
      })
      .catch((e) => {
        if (current) setError(String(e));
      });
    return () => {
      current = false;
    };
  }, []);
  if (!draft) return <p role="status">{error || "Loading website…"}</p>;
  const site = draft.settings;
  function patch(update: Partial<Site>) {
    setMessage("");
    setError("");
    setDraft((d) => d && { ...d, settings: { ...d.settings, ...update } });
  }
  function person(index: number, update: Partial<Person>) {
    patch({
      recommendations: site.recommendations.map((r, i) =>
        i === index ? { ...r, ...update } : r,
      ),
    });
  }
  async function save(exporting: boolean) {
    setBusy(true);
    setError("");
    setMessage("");
    try {
      const directory = exporting
        ? await open({
            directory: true,
            multiple: false,
            title: "Choose an empty folder or your previous MDT website",
          })
        : null;
      if (exporting && !directory) return;
      const count = await invoke<number | null>("save_site", {
        settings: site,
        directory,
      });
      if (!directory) setMessage("Website settings saved on this device.");
      else if (site.hosting === "live")
        setMessage(
          "Exported to " +
            directory +
            ". Deploy this folder on Railway, Vercel or your server. See README.md for setup.",
        );
      else
        setMessage(
          "Exported " +
            (site.hosting === "pages"
              ? count + (count === 1 ? " post" : " posts")
              : "a scheduled site") +
            " to " +
            directory +
            ". Push to a dedicated GitHub repository and select GitHub Actions under Settings → Pages.",
        );
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  return (
    <div className="site-editor">
      <div className="site-tabs">
        {["Appearance", "People", "Publish"].map((label) => (
          <button
            type="button"
            key={label}
            aria-pressed={tab === label}
            onClick={() => setTab(label)}
          >
            {label}
          </button>
        ))}
      </div>
      <fieldset disabled={busy}>
        {tab === "Appearance" && (
          <>
            <div className={"site-sample " + site.theme}>
              {site.avatar && <img src={site.avatar} alt="" />}
              <div>
                <strong>{data.name}</strong>
                {site.bio && <p>{site.bio}</p>}
                {site.links.map((l, i) => (
                  <span key={i}>{l.label && l.label + " ↗"}</span>
                ))}
              </div>
            </div>
            <div className="site-choices">
              {(["mdt", "paper", "night", "studio"] as const).map((theme) => (
                <button
                  type="button"
                  key={theme}
                  className={theme}
                  aria-pressed={site.theme === theme}
                  onClick={() => patch({ theme })}
                >
                  Aa <span>{theme === "mdt" ? "MDT" : theme}</span>
                </button>
              ))}
            </div>
            <div className="site-row">
              <label className="site-avatar">
                Choose portrait
                <input
                  type="file"
                  accept="image/jpeg,image/webp,image/png"
                  onChange={async (e) => {
                    const file = e.target.files?.[0];
                    e.target.value = "";
                    if (file)
                      try {
                        patch({ avatar: await avatar(file) });
                      } catch (err) {
                        setError(String(err));
                      }
                  }}
                />
              </label>
              {site.avatar && (
                <Button variant="ghost" onClick={() => patch({ avatar: "" })}>
                  Remove
                </Button>
              )}
            </div>
            <Field>
              <FieldLabel>Bio</FieldLabel>
              <Textarea
                rows={2}
                value={site.bio}
                maxLength={600}
                placeholder="A few words about you"
                onChange={(e) => patch({ bio: e.target.value })}
              />
            </Field>
            <Field>
              <FieldLabel>About page · Markdown</FieldLabel>
              <Textarea
                rows={4}
                value={site.about}
                placeholder="Leave blank to skip"
                onChange={(e) => patch({ about: e.target.value })}
              />
            </Field>
            <label>
              Pinned post
              <select
                value={site.pin}
                onChange={(e) => patch({ pin: e.target.value })}
              >
                <option value="">Newest first</option>
                {draft.posts.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.title}
                  </option>
                ))}
              </select>
            </label>
            <h4>Elsewhere</h4>
            {site.links.map((link, i) => (
              <div className="site-row" key={i}>
                <Input
                  aria-label="Link label"
                  placeholder="Feedme"
                  value={link.label}
                  onValueChange={(label) =>
                    patch({
                      links: site.links.map((l, j) =>
                        i === j ? { ...link, label } : l,
                      ),
                    })
                  }
                />
                <Input
                  aria-label="Link address"
                  placeholder="https://…"
                  value={link.url}
                  onValueChange={(url) =>
                    patch({
                      links: site.links.map((l, j) =>
                        i === j ? { ...link, url } : l,
                      ),
                    })
                  }
                />
                <Button
                  variant="ghost"
                  aria-label="Remove link"
                  onClick={() =>
                    patch({ links: site.links.filter((_, j) => i !== j) })
                  }
                >
                  <Trash2 size={15} />
                </Button>
              </div>
            ))}
            <Button
              disabled={site.links.length >= 32}
              onClick={() =>
                patch({ links: [...site.links, { label: "", url: "" }] })
              }
            >
              <Plus size={14} /> Add link
            </Button>
          </>
        )}
        {tab === "People" && (
          <>
            <p className="small">
              Write a public introduction. Only the people you choose here
              appear on your website.
            </p>
            {site.recommendations.map((r, i) => (
              <section className="site-person" key={i}>
                <div className="site-row">
                  <strong>{r.name || "New recommendation"}</strong>
                  <Button
                    variant="ghost"
                    aria-label="Remove recommendation"
                    onClick={() =>
                      patch({
                        recommendations: site.recommendations.filter(
                          (_, j) => i !== j,
                        ),
                      })
                    }
                  >
                    <Trash2 size={15} />
                  </Button>
                </div>
                {data.contacts.length > 0 && (
                  <label>
                    Choose from people you follow
                    <select
                      value={r.author}
                      onChange={(e) => {
                        const c = data.contacts.find(
                          (c) => c.author === e.target.value,
                        );
                        person(i, {
                          author: c?.author || "",
                          name: c?.name || "",
                          url: "",
                          start: "",
                          note: "",
                        });
                      }}
                    >
                      <option value="">Enter manually</option>
                      {data.contacts.map((c) => (
                        <option key={c.author} value={c.author}>
                          {c.name} · {c.author.slice(0, 8)}
                        </option>
                      ))}
                    </select>
                  </label>
                )}
                <Field>
                  <FieldLabel>Name</FieldLabel>
                  <Input
                    value={r.name}
                    onValueChange={(name) => person(i, { name })}
                  />
                </Field>
                <Field>
                  <FieldLabel>Personal website</FieldLabel>
                  <Input
                    value={r.url}
                    placeholder="https://…"
                    onValueChange={(url) => person(i, { url })}
                  />
                </Field>
                <Field>
                  <FieldLabel>MDT author key</FieldLabel>
                  <Input
                    value={r.author}
                    placeholder="Optional with a website"
                    onValueChange={(author) =>
                      person(i, { author: author.trim() })
                    }
                  />
                </Field>
                <Field>
                  <FieldLabel>Why I recommend them</FieldLabel>
                  <Textarea
                    rows={3}
                    value={r.note}
                    onChange={(e) => person(i, { note: e.target.value })}
                  />
                </Field>
                <Field>
                  <FieldLabel>Start here · optional link</FieldLabel>
                  <Input
                    value={r.start}
                    placeholder="https://…"
                    onValueChange={(start) => person(i, { start })}
                  />
                </Field>
              </section>
            ))}
            <Button
              disabled={site.recommendations.length >= 32}
              onClick={() =>
                patch({
                  recommendations: [
                    ...site.recommendations,
                    { author: "", url: "", name: "", note: "", start: "" },
                  ],
                })
              }
            >
              <Plus size={14} /> Recommend someone
            </Button>
          </>
        )}
        {tab === "Publish" && (
          <>
            {modes.map(([key, title, desc]) => (
              <label className="site-host" key={key}>
                <input
                  type="radio"
                  name="hosting"
                  checked={site.hosting === key}
                  onChange={() => patch({ hosting: key })}
                />
                <span>
                  <strong>{title}</strong>
                  <small>{desc}</small>
                </span>
              </label>
            ))}
            <Field>
              <FieldLabel>Website address</FieldLabel>
              <Input
                value={site.url}
                onValueChange={(url) => patch({ url: url.trim() })}
                placeholder={
                  site.hosting === "live"
                    ? "https://your-domain.com"
                    : "Use the GitHub Pages URL"
                }
              />
            </Field>
            <p className="small">
              {site.hosting === "pages"
                ? "This snapshot includes " +
                  draft.posts.length +
                  (draft.posts.length === 1
                    ? " public post and its attachments."
                    : " recent public posts and their attachments.")
                : "Turn on public caching in Network. The site reads up to 200 of your recent public posts from the tracker."}{" "}
              Circle posts, replies, reactions and imports stay off the site.
              Git history can retain older copies.
            </p>
          </>
        )}
        <div className="site-row">
          <Button onClick={() => save(false)}>Save settings</Button>
          {tab === "Publish" ? (
            <Button variant="primary" onClick={() => save(true)}>
              {busy ? "Working…" : "Export website"}
            </Button>
          ) : (
            <Button variant="primary" onClick={() => setTab("Publish")}>
              Publishing options →
            </Button>
          )}
        </div>
      </fieldset>
      {message && (
        <p className="small" role="status">
          {message}
        </p>
      )}
      {error && (
        <p className="site-error" role="alert">
          {error}
        </p>
      )}
    </div>
  );
}

export function WebsiteSettings({ data }: { data: Snapshot }) {
  const [expanded, setExpanded] = useState(false);
  return (
    <div>
      <Button onClick={() => setExpanded(!expanded)} aria-expanded={expanded}>
        <Globe2 size={16} /> Personal website
      </Button>
      {expanded && (
        <Sheet title="Personal website" close={() => setExpanded(false)}>
          <Website data={data} />
        </Sheet>
      )}
    </div>
  );
}
