import { useEffect, useState } from "react";
import { AnimatePresence, motion, useReducedMotion } from "motion/react";

type Tip = { label: string; key?: string; left: number; top: number };

// Wait for intent on the first hover. Adjacent controls share that wait.
export function KeyTips() {
  const [tip, setTip] = useState<Tip>();
  const reduced = useReducedMotion();
  useEffect(() => {
    let timer: number | undefined,
      warmUntil = 0,
      active: Element | null = null,
      shown = false;
    function clear() {
      clearTimeout(timer);
      if (shown) warmUntil = performance.now() + 420;
      shown = false;
      active = null;
      setTip(undefined);
    }
    function over(e: PointerEvent) {
      if (e.pointerType === "touch") return;
      const next =
        e.target instanceof Element
          ? e.target.closest<HTMLElement>("[data-tip]")
          : null;
      if (next === active) return;
      clear();
      if (!next) return;
      active = next;
      timer = window.setTimeout(
        () => {
          if (!next.isConnected || !next.matches(":hover")) return;
          const r = next.getBoundingClientRect(),
            [label, key] = next.dataset.tip!.split("|");
          shown = true;
          setTip({
            label,
            key,
            left: Math.max(100, Math.min(innerWidth - 100, r.x + r.width / 2)),
            top: r.bottom + 42 > innerHeight ? r.y - 37 : r.bottom + 6,
          });
        },
        performance.now() < warmUntil ? 0 : 380,
      );
    }
    document.addEventListener("pointerover", over);
    const cancel = [
      "scroll",
      "pointerdown",
      "keydown",
      "mouseleave",
      "blur",
      "resize",
    ];
    for (const event of cancel) window.addEventListener(event, clear, true);
    return () => {
      clearTimeout(timer);
      document.removeEventListener("pointerover", over);
      for (const event of cancel)
        window.removeEventListener(event, clear, true);
    };
  }, []);
  return (
    <AnimatePresence>
      {tip && (
        <motion.div
          role="tooltip"
          className="key-tip"
          initial={{ opacity: 0, y: reduced ? 0 : -2 }}
          animate={{ opacity: 1, y: 0 }}
          exit={{ opacity: 0 }}
          transition={{ duration: reduced ? 0 : 0.09 }}
          style={{ left: tip.left, top: tip.top }}
        >
          {tip.label}
          {tip.key && <kbd>{tip.key}</kbd>}
        </motion.div>
      )}
    </AnimatePresence>
  );
}
