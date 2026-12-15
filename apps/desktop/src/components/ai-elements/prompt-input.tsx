// Adapted for MDT from Vercel AI Elements (Apache-2.0). See LICENSE.
import {
  InputGroup,
  InputGroupAddon,
  InputGroupTextarea,
  Button,
} from "../shadcn";
import {
  useCallback,
  useState,
  type ComponentProps,
  type KeyboardEventHandler,
} from "react";
import type { ChatStatus } from "ai";
import { ArrowUp, StopCircle } from "lucide-react";
// Controlled text and explicit MDT context only. Never upload pasted files.
export const PromptInput = ({
  onSubmit,
  children,
  className,
  ...props
}: ComponentProps<"form">) => (
  <form
    {...props}
    onSubmit={(event) => {
      event.preventDefault();
      onSubmit?.(event);
    }}
  >
    <InputGroup className={className}>{children}</InputGroup>
  </form>
);
export const PromptInputTextarea = ({
  onKeyDown,
  ...props
}: ComponentProps<"textarea">) => {
  const [isComposing, setIsComposing] = useState(false);

  const handleKeyDown: KeyboardEventHandler<HTMLTextAreaElement> = useCallback(
    (e) => {
      onKeyDown?.(e);

      if (e.defaultPrevented) {
        return;
      }

      if (e.key === "Enter") {
        if (isComposing || e.nativeEvent.isComposing) {
          return;
        }
        if (e.shiftKey) {
          return;
        }
        e.preventDefault();

        // Check if the submit button is disabled before submitting
        const { form } = e.currentTarget;
        const submitButton = form?.querySelector(
          'button[type="submit"]',
        ) as HTMLButtonElement | null;
        if (!submitButton || submitButton.disabled) {
          return;
        }

        form?.requestSubmit();
      }
    },
    [onKeyDown, isComposing],
  );
  return (
    <InputGroupTextarea
      {...props}
      onKeyDown={handleKeyDown}
      onCompositionStart={() => setIsComposing(true)}
      onCompositionEnd={() => setIsComposing(false)}
    />
  );
};
export const PromptInputFooter = (props: ComponentProps<"div">) => (
  <InputGroupAddon {...props} />
);
type PromptInputSubmitProps = ComponentProps<"button"> & {
  status: ChatStatus;
  onStop?: () => void;
};
export const PromptInputSubmit = ({
  status,
  onStop,
  onClick,
  children,
  ...props
}: PromptInputSubmitProps) => {
  const isGenerating = status === "submitted" || status === "streaming";

  const Icon = isGenerating ? <StopCircle /> : <ArrowUp />;
  const handleClick = useCallback(
    (e: React.MouseEvent<HTMLButtonElement>) => {
      if (isGenerating && onStop) {
        e.preventDefault();
        onStop();
        return;
      }
      onClick?.(e);
    },
    [isGenerating, onStop, onClick],
  );

  return (
    <Button
      aria-label={isGenerating ? "Stop response" : "Send"}
      data-tip={isGenerating ? "Stop response" : "Send|Enter"}
      onClick={handleClick}
      type={isGenerating && onStop ? "button" : "submit"}

      {...props}
    >
      {children ?? Icon}
    </Button>
  );
};
