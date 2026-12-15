import { useEffect } from "react";

const controls =
  "button,[role=button],[role=tab],[role=switch],[role=menuitem],[role=radio],[role=menuitemcheckbox],.quick-action,[data-tip]";
const mac = /Mac|iPhone|iPad/.test(navigator.platform);
export const modifier = mac ? "⌘" : "Ctrl";

function describe(el: HTMLElement) {
  const [explicit, key] = el.dataset.tip?.split("|") ?? [];
  const hint = el.querySelector("kbd,.key-hint");
  const shortcut =
    key || el.getAttribute("aria-keyshortcuts") || hint?.textContent?.trim();
  const label =
    explicit ||
    el.getAttribute("aria-label") ||
    el.title ||
    el
      .getAttribute("aria-labelledby")
      ?.split(/\s+/)
      .map((id) => document.getElementById(id)?.textContent)
      .join(" ") ||
    (hint
      ? el.textContent?.replace(hint.textContent || "", "")
      : el.textContent) ||
    el.querySelector("[aria-label]")?.getAttribute("aria-label") ||
    el.querySelector("img")?.alt;
  return {
    label: label?.trim().replace(/\s+/g, " "),
    key: shortcut?.replace("Mod", modifier),
  };
}

// Delegation covers native controls, SDK buttons and dynamically mounted dialogs.
export function KeyTips() {
  useEffect(() => {
    let timer: number | undefined,
      warmUntil = 0,
      active: HTMLElement | null = null;
    const tip = document.createElement("div");
    tip.className = "key-tip";
    tip.id = "mdt-control-tip";
    tip.setAttribute("role", "tooltip");
    const cancel = () => {
      clearTimeout(timer);
      if (tip.isConnected) {
        warmUntil = performance.now() + 420;
        if (active?.getAttribute("aria-describedby") === tip.id)
          active.removeAttribute("aria-describedby");
        tip.remove();
      }
      active = null;
    };
    function show(el: HTMLElement) {
      if (active !== el || !el.isConnected) return;
      const { label, key } = describe(el);
      if (!label) return;
      const text = document.createElement("span");
      text.textContent = label;
      tip.replaceChildren(text);
      if (key) {
        const badge = document.createElement("kbd");
        badge.textContent = key;
        tip.append(badge);
      }
      // A native modal lives above the root stacking context.
      const host = el.closest("dialog[open]") || document.body;
      host.append(tip);
      if (!el.hasAttribute("aria-describedby"))
        el.setAttribute("aria-describedby", tip.id);
      if (typeof tip.showPopover === "function") {
        tip.popover = "manual";
        tip.showPopover();
      }
      const r = el.getBoundingClientRect();
      const w = tip.offsetWidth,
        h = tip.offsetHeight;
      const below = r.bottom + 7,
        above = r.top - h - 7;
      const preferAbove = el.dataset.tipSide === "top" && above >= 6;
      tip.style.left =
        Math.max(6, Math.min(innerWidth - w - 6, r.left + (r.width - w) / 2)) +
        "px";
      tip.style.top =
        Math.max(
          6,
          Math.min(
            innerHeight - h - 6,
            preferAbove || below + h + 6 > innerHeight ? above : below,
          ),
        ) + "px";
    }
    function enter(e: PointerEvent | FocusEvent) {
      if ("pointerType" in e && e.pointerType === "touch") return;
      const el =
        e.target instanceof Element
          ? e.target.closest<HTMLElement>(controls)
          : null;
      if (el === active) return;
      cancel();
      // These controls already render their own preview or explanation.
      if (
        !el ||
        el.matches(
          ".transfer-item,.transfer-help,.net-node,.net-map-help,.network-person",
        )
      )
        return;
      const focus = e.type === "focusin";
      if (focus && !el.matches(":focus-visible")) return;
      active = el;
      timer = window.setTimeout(
        () => show(el),
        focus ? 120 : performance.now() < warmUntil ? 0 : 380,
      );
    }
    function leave(e: PointerEvent | FocusEvent) {
      if (
        active &&
        !(e.relatedTarget instanceof Node && active.contains(e.relatedTarget))
      )
        cancel();
    }
    const controller = new AbortController();
    const opts = { capture: true, signal: controller.signal };
    document.addEventListener("pointerover", enter, opts);
    document.addEventListener("pointerout", leave, opts);
    document.addEventListener("focusin", enter, opts);
    document.addEventListener("focusout", leave, opts);
    for (const name of [
      "scroll",
      "pointerdown",
      "keydown",
      "resize",
      "blur",
      "close",
    ])
      window.addEventListener(name, cancel, opts);
    return () => {
      controller.abort();
      cancel();
    };
  }, []);
  return null;
}
