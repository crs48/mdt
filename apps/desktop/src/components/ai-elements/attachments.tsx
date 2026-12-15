// Adapted for MDT from Vercel AI Elements (Apache-2.0). See LICENSE.
import { AttachmentGroup } from "../shadcn";
import { type ComponentProps, type ReactNode, useCallback } from "react";
import { XIcon } from "lucide-react";
// Only inline MDT references are supported. No file path or network preview.
export const Attachments = (props: ComponentProps<"div">) => (
  <AttachmentGroup
    className="vd-context"
    role="group"
    aria-label="Chat context"
    {...props}
  />
);
export function Attachment({
  label,
  count,
  icon,
  onRemove,
  ...props
}: Omit<ComponentProps<"button">, "onClick"> & {
  label: string;
  count?: number;
  icon: ReactNode;
  onRemove: () => void;
}) {
  const handleClick = useCallback(
    (e: React.MouseEvent) => {
      e.stopPropagation();
      onRemove();
    },
    [onRemove],
  );
  return (
    <button
      type="button"
      aria-label={"Remove " + label}
      onClick={handleClick}
      {...props}
    >
      {icon}
      <span>
        {label}
        {count ? " · " + count + (count === 1 ? " post" : " posts") : ""}
      </span>
      <XIcon />
    </button>
  );
}
