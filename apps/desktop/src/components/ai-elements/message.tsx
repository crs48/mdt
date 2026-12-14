// Adapted for MDT from Vercel AI Elements (Apache-2.0). See LICENSE.
import { Bubble, BubbleContent, Button } from "../shadcn";
import type { UIMessage } from "ai";
import {
  type ComponentProps,
  useState,
  useRef,
  useEffect,
  useCallback,
} from "react";
import { CopyIcon, CheckIcon, AlertCircle } from "lucide-react";
export const Message = ({
  from,
  children,
  ...props
}: ComponentProps<"article"> & { from: UIMessage["role"] }) => (
  <article data-speaker={from} {...props}>
    <Bubble
      align={from === "user" ? "end" : "start"}
      variant={from === "user" ? "muted" : "ghost"}
    >
      <BubbleContent>{children}</BubbleContent>
    </Bubble>
  </article>
);
export const MessageActions = (props: ComponentProps<"div">) => (
  <div className="vd-actions" {...props} />
);
export const MessageAction = ({
  tooltip,
  ...props
}: ComponentProps<"button"> & { tooltip: string }) => (
  <Button type="button" data-tip={tooltip} aria-label={tooltip} {...props} />
);
// Shared with artifact headers and code blocks. Only copy the visible payload.
export function CopyAction({ code, label }: { code: string; label: string }) {
  const [state, setState] = useState<"idle" | "copied" | "failed">("idle");
  const timeoutRef = useRef<number>(0);
  const copyToClipboard = useCallback(async () => {
    try {
      await navigator.clipboard.writeText(code);
      setState("copied");
    } catch {
      setState("failed");
    }
    window.clearTimeout(timeoutRef.current);
    timeoutRef.current = window.setTimeout(() => setState("idle"), 2000);
  }, [code]);
  useEffect(() => () => window.clearTimeout(timeoutRef.current), []);
  const Icon =
    state === "copied"
      ? CheckIcon
      : state === "failed"
        ? AlertCircle
        : CopyIcon;
  return (
    <MessageAction
      tooltip={
        state === "idle" ? label : state === "copied" ? "Copied" : "Copy failed"
      }
      onClick={copyToClipboard}
    >
      <Icon />
    </MessageAction>
  );
}
