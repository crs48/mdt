import { useState } from "react";
import {
  Combobox,
  ComboboxContent,
  ComboboxGroup,
  ComboboxGroupLabel,
  ComboboxInput,
  ComboboxItem,
  ComboboxList,
  ComboboxTrigger,
} from "@ui-sdk/react/combobox";
import { Check, ChevronDown, Search } from "lucide-react";
import type { Config, Snapshot } from "./vibe-client";

type Provider = Config["provider"];
type Choice = Pick<Config, "provider" | "model" | "reasoning_effort">;
const providers = { codex: "Codex", claude: "Claude", local: "Local" };
const levels: Record<Provider, string[]> = {
  codex: ["low", "medium", "high", "xhigh"],
  claude: ["low", "medium", "high", "max"],
  local: [],
};
const title = (level: string) =>
  !level
    ? "Default"
    : level === "xhigh"
      ? "Extra high"
      : level[0].toUpperCase() + level.slice(1);
const key = ({ provider, model, reasoning_effort }: Choice) =>
  JSON.stringify([provider, model, reasoning_effort || ""]);

function choices(
  snapshot: Snapshot,
  local: string[],
  mobile: boolean,
  query: string,
) {
  const current = snapshot.config;
  const groups = new Map<
    string,
    { provider: Provider; model: string; efforts: string[] }
  >();
  function add(provider: Provider, model: string, efforts = levels[provider]) {
    if (mobile && provider !== "local") return;
    const id = provider + ":" + model;
    if (!groups.has(id))
      groups.set(id, { provider, model, efforts: ["", ...efforts] });
  }
  const catalog = snapshot.codex_models ?? [];
  if (current.model)
    add(
      current.provider,
      current.model,
      current.provider === "codex"
        ? catalog.find((m) => m.slug === current.model)?.efforts
        : undefined,
    );
  for (const m of catalog) add("codex", m.slug, m.efforts);
  add("codex", "");
  add("claude", "");
  for (const id of local) add("local", id);
  const words = query.trim().toLowerCase().split(/\s+/);
  const matches = Array.from(groups.values())
    .map((group) => ({
      ...group,
      efforts: group.efforts.filter((level) => {
        const tokens = [
          group.provider,
          group.model || "default",
          level,
          title(level),
        ]
          .join(" ")
          .toLowerCase();
        return words.every((word) => tokens.includes(word));
      }),
    }))
    .filter((g) => g.efforts.length);
  // A pasted ID works even when the CLI has no local catalog.
  if (
    !matches.length &&
    !["codex", "claude", "local"].includes(query.trim().toLowerCase())
  ) {
    const custom =
      /^(?:(codex|claude|local)\s+)?([a-z0-9][a-z0-9._:+/-]{0,255})(?:\s+(low|medium|high|xhigh|max))?$/i.exec(
        query.trim(),
      );
    if (custom) {
      const [, prefix, id, level] = custom;
      for (const provider of Object.keys(providers) as Provider[]) {
        if (
          (mobile && provider !== "local") ||
          (prefix && prefix.toLowerCase() !== provider)
        )
          continue;
        if (provider === "codex" && catalog.some((m) => m.slug === id))
          continue;
        const efforts = level
          ? [level.toLowerCase()].filter((l) => levels[provider].includes(l))
          : ["", ...levels[provider]];
        if (efforts.length) matches.push({ provider, model: id, efforts });
      }
    }
  }
  return matches;
}

export function ModelPicker({
  open,
  onOpenChange,
  snapshot,
  models,
  mobile,
  disabled,
  connecting,
  discover,
  onChoose,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  snapshot: Snapshot;
  models: string[];
  mobile: boolean;
  disabled: boolean;
  connecting: boolean;
  discover: () => void;
  onChoose: (choice: Choice) => void;
}) {
  const [anchor, setAnchor] = useState<HTMLButtonElement | null>(null);
  const [query, setQuery] = useState("");
  const setOpen = (next: boolean) => {
    if (!next) setQuery("");
    onOpenChange(next);
  };
  const config = snapshot.config;
  const selected = key(config);
  const groups = open ? choices(snapshot, models, mobile, query) : [];
  const label = [
    providers[config.provider],
    config.model,
    config.reasoning_effort,
  ]
    .filter(Boolean)
    .join(" · ");
  return (
    <Combobox<string>
      value={selected}
      query={query}
      onQueryChange={setQuery}
      open={open}
      onOpenChange={setOpen}
      filter={false}
      autoHighlight
      disabled={disabled}
      onValueChange={(id) => {
        if (!id || id === selected) return;
        const [provider, model, reasoning_effort] = JSON.parse(id);
        onChoose({ provider, model, reasoning_effort });
      }}
    >
      <ComboboxTrigger
        type="button"
        className="vd-provider"
        ref={setAnchor}
        aria-label={"Choose model · " + label}
        title={label}
      >
        <span>
          {config.model ||
            (config.provider === "local"
              ? "Choose model"
              : providers[config.provider])}
        </span>
        {config.reasoning_effort && <strong>{config.reasoning_effort}</strong>}
        <ChevronDown />
      </ComboboxTrigger>
      <ComboboxContent
        anchor={anchor}
        side="top"
        align="start"
        sideOffset={8}
        className="vd-picker-popup"
        onClick={(e) => e.stopPropagation()}
        onKeyDownCapture={(e) => {
          if (e.key === "Escape") {
            e.stopPropagation();
            e.preventDefault();
            setOpen(false);
            anchor?.focus();
          }
        }}
      >
        <div className="vd-picker-search">
          <Search size={16} />
          <ComboboxInput
            autoFocus
            aria-label="Search models and reasoning"
            spellCheck={false}
            autoComplete="off"
            placeholder="Search provider, model or effort…"
          />
        </div>
        <ComboboxList aria-label="Model and reasoning">
          {groups.map(({ provider, model, efforts }) => (
            <ComboboxGroup key={provider + ":" + model}>
              <ComboboxGroupLabel>
                <span>{providers[provider]}</span>
                {model || "Provider default"}
              </ComboboxGroupLabel>
              {efforts.map((level) => {
                const id = key({ provider, model, reasoning_effort: level });
                const name = [
                  providers[provider],
                  model,
                  provider === "local" ? "" : title(level),
                ]
                  .filter(Boolean)
                  .join(" · ");
                return (
                  <ComboboxItem
                    key={id}
                    value={id}
                    label={name}
                    aria-label={name}
                  >
                    {id === selected && <Check size={12} />}
                    {provider === "local" ? "Use model" : title(level)}
                  </ComboboxItem>
                );
              })}
            </ComboboxGroup>
          ))}
        </ComboboxList>
        {!groups.length && (
          <div className="vd-picker-empty">
            No match. Try a model ID or fewer words.
          </div>
        )}
        <button
          type="button"
          className="vd-discover"
          disabled={connecting}
          onClick={() => {
            setQuery("local");
            discover();
          }}
        >
          {connecting ? "Finding models…" : "Find local models"}
        </button>
      </ComboboxContent>
    </Combobox>
  );
}
