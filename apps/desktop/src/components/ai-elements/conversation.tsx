// Adapted for MDT from Vercel AI Elements (Apache-2.0). See LICENSE.
import { Empty, EmptyTitle, EmptyDescription, Button } from "../shadcn";
import {
  type ComponentProps,
  type RefObject,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { ArrowDownIcon } from "lucide-react";
export const ConversationEmptyState = ({
  title,
  description,
  icon,
  children,
}: {
  title: string;
  description: string;
  icon: React.ReactNode;
  children?: React.ReactNode;
}) => (
  <Empty className="vd-welcome">
    {icon}
    <EmptyTitle role="heading" aria-level={2}>
      {title}
    </EmptyTitle>
    <EmptyDescription>{description}</EmptyDescription>
    {children}
  </Empty>
);
export function ConversationScrollButton({
  isAtBottom,
  scrollToBottom,
}: {
  isAtBottom: boolean;
  scrollToBottom: () => void;
}) {
  return (
    !isAtBottom && (
      <Button
        type="button"
        className="vd-jump"
        aria-label="Jump to latest message"
        data-tip="Jump to latest message"
        onClick={scrollToBottom}
      >
        <ArrowDownIcon />
      </Button>
    )
  );
}
// Reuse Vibe's per-visit follow flag. A resize may come from the keyboard,
// streamed content, or a change in the space used by suggestions.
export function Conversation({
  children,
  follow,
  ...props
}: ComponentProps<"div"> & { follow: RefObject<boolean> }) {
  const log = useRef<HTMLDivElement>(null),
    content = useRef<HTMLDivElement>(null);
  const [atBottom, setAtBottom] = useState(true);
  function scrollToBottom() {
    const el = log.current;
    if (el) el.scrollTop = el.scrollHeight;
    follow.current = true;
    setAtBottom(true);
  }
  useLayoutEffect(() => {
    if (follow.current) scrollToBottom();
  }, [children, follow]);
  useLayoutEffect(() => {
    const el = log.current!;
    function sync() {
      if (follow.current) el.scrollTop = el.scrollHeight;
      follow.current = el.scrollHeight - el.clientHeight - el.scrollTop < 40;
      setAtBottom(follow.current);
    }
    const observer = new ResizeObserver(sync);
    observer.observe(el);
    observer.observe(content.current!);
    return () => observer.disconnect();
  }, [follow]);
  return (
    <div className="vd-conversation">
      <div
        role="log"
        ref={log}
        onScroll={(e) => {
          const el = e.currentTarget;
          follow.current =
            el.scrollHeight - el.clientHeight - el.scrollTop < 40;
          setAtBottom(follow.current);
        }}
        {...props}
      >
        <div ref={content}>{children}</div>
      </div>
      <ConversationScrollButton
        isAtBottom={atBottom}
        scrollToBottom={scrollToBottom}
      />
    </div>
  );
}
