import {
  useMemo,
  useEffect,
  lazy,
  Suspense,
  useState,
  type ReactNode,
} from "react";
import { invoke } from "@tauri-apps/api/core";

const Rich = lazy(() => import("./BlockEditor"));
import {
  chosen,
  decorate,
  styles,
  validName,
  webUrl,
  urls,
  type Card,
  type Choices,
  type Credits,
} from "./display";
import { LinkCard } from "./LinkCard";
import type { Attachment } from "./types";

const requests = new Map<string, Promise<Card>>();
function request(url: string) {
  let job = requests.get(url);
  if (!job) {
    job = (
      url.startsWith("https://")
        ? invoke<Card>("preview_link", { url })
        : Promise.resolve({ url })
    ).then(
      (c) => ({ ...c, url }),
      () => ({ url }),
    );
    if (requests.size >= 48) requests.delete(requests.keys().next().value!);
    requests.set(url, job);
  }
  return job;
}
export async function prepare(
  text: string,
  choices: Choices = {},
  credits?: Credits,
) {
  const cards = await Promise.all(chosen(text, choices).map(request));
  return decorate(text, { credits, layout: choices.layout, cards });
}
export function draftValue(body: string, choices: Choices) {
  return body && (choices.layout || choices.links || choices.ai?.length)
    ? "<!--mdt-draft:" + JSON.stringify(choices) + "-->\n" + body
    : body;
}
export function restore(value: string): [string, Choices] {
  const match = /^<!--mdt-draft:(.*)-->\n/.exec(value);
  if (match)
    try {
      const opts = JSON.parse(match[1]);
      if (
        (opts.ai === undefined ||
          (Array.isArray(opts.ai) &&
            opts.ai.length <= 8 &&
            opts.ai.every((c: unknown) => c && typeof c === "object"))) &&
        (opts.links === undefined ||
          (Array.isArray(opts.links) &&
            opts.links.every((s: string) => webUrl(s)))) &&
        (!opts.layout ||
          (validName.test(opts.layout.name) &&
            styles.includes(opts.layout.style)))
      )
        return [value.slice(match[0].length), opts];
    } catch {}
  return [value, {}];
}

function Snapshot({ url }: { url: string }) {
  const [card, set] = useState<Card>();
  useEffect(() => {
    let active = true;
    const id = setTimeout(
      () =>
        request(url).then((c) => {
          if (active) set(c);
        }),
      850,
    );
    return () => {
      active = false;
      clearTimeout(id);
    };
  }, [url]);
  return card ? <LinkCard card={card} /> : <small>Preparing preview…</small>;
}
export function DraftPreview({
  body,
  options,
  children,
}: {
  body: string;
  options?: Choices;
  children: (text: string) => ReactNode;
}) {
  const [text, set] = useState("");
  useEffect(() => {
    let active = true;
    prepare(body, options).then((t) => {
      if (active) set(t);
    });
    return () => {
      active = false;
    };
  }, [body, options]);
  return children(text || body);
}

export type Props = {
  session?: import("./BlockEditor").Session;
  text: string;
  onChange: (value: string) => void;
  options?: Choices;
  configure: (o: Choices) => void;
  files: Attachment[];
  media: Record<string, string>;
  disabled: boolean;
  placeholder: string;
  source: ReactNode;
};
export function requiresSource(text: string) {
  return /^\||^\$\$|^\[.+\]:|^<!--|^ *:?-{3,}:? *\||!\[[^\n]*?\]\((?!media\/)/m.test(
    text,
  );
}
export function ComposerEditor(props: Props) {
  const extended = requiresSource(props.text);
  const [source, setSource] = useState(
    () => localStorage.getItem("mdt-editor") === "markdown" || extended,
  );
  const { options = {}, configure, text } = props;
  const list = useMemo(() => urls(text), [text]),
    selected = chosen(text, options, list);
  const layout = options.layout;
  const [name, setName] = useState(layout?.name ?? "");
  const [custom, setCustom] = useState(
    !!layout && !layout.name.startsWith("mdt/"),
  );
  return (
    <div className="rich-editor">
      <div className="rich-tools format">
        <select
          aria-label="Post layout"
          disabled={props.disabled}
          value={custom ? "custom" : (layout?.style ?? "default")}
          onChange={(e) => {
            const style = e.target.value;
            setCustom(style === "custom");
            if (style === "custom") {
              setName("");
              configure({ ...options, layout: undefined });
            } else
              configure({
                ...options,
                layout:
                  style === "default"
                    ? undefined
                    : { name: "mdt/" + style, style },
              });
          }}
        >
          {[...styles, "custom"].map((s) => (
            <option key={s} value={s}>
              {s[0].toUpperCase() + s.slice(1)}
            </option>
          ))}
        </select>
        {custom && (
          <>
            <input
              aria-label="Layout name"
              placeholder="example.org/essay"
              value={name}
              onChange={(e) => {
                const name = e.target.value;
                setName(name);
                configure({
                  ...options,
                  layout: validName.test(name)
                    ? { name, style: layout?.style ?? "article" }
                    : undefined,
                });
              }}
            />
            <select
              aria-label="Layout style"
              value={layout?.style ?? "article"}
              disabled={!layout}
              onChange={(e) =>
                configure({
                  ...options,
                  layout: { name, style: e.target.value },
                })
              }
            >
              {styles.map((s) => (
                <option key={s}>{s}</option>
              ))}
            </select>
            {!validName.test(name) && (
              <small>Enter namespace/name to apply</small>
            )}
          </>
        )}
        <button
          type="button"
          disabled={!!props.session || props.disabled || (source && extended)}
          data-tip={
            source && extended
              ? "Keep extended Markdown in source mode to preserve formatting"
              : undefined
          }
          onClick={() => {
            localStorage.setItem("mdt-editor", source ? "rich" : "markdown");
            setSource(!source);
          }}
        >
          {source ? "Rich text" : "Markdown"}
        </button>
      </div>
      {source && !props.session ? (
        props.source
      ) : (
        <Suspense fallback={<small>Opening editor…</small>}>
          <Rich key={props.session ? "live" : "solo"} {...props} />
        </Suspense>
      )}
      {list.map((url) => (
        <div className="link-option" key={url}>
          <label>
            <input
              type="checkbox"
              disabled={
                props.disabled ||
                (!selected.includes(url) && selected.length >= 12)
              }
              checked={selected.includes(url)}
              onChange={(e) =>
                configure({
                  ...options,
                  links: e.target.checked
                    ? [...selected, url]
                    : selected.filter((u) => u !== url),
                })
              }
            />{" "}
            Rich preview <span title={url}>{url}</span>
          </label>
          {selected.includes(url) && <Snapshot url={url} />}
        </div>
      ))}
    </div>
  );
}
