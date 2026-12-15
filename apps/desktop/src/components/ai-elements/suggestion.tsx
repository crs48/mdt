// Adapted for MDT from Vercel AI Elements (Apache-2.0). See LICENSE.
import { Button } from "../shadcn";
import { useCallback, type ComponentProps } from "react";
export const Suggestions = ({ className, ...props }: ComponentProps<"div">) => (
  <div className={className} role="group" {...props} />
);
export type SuggestionProps = Omit<ComponentProps<typeof Button>, "onClick"> & {
  suggestion: string;
  onClick?: (suggestion: string) => void;
};

export const Suggestion = ({
  suggestion,
  onClick,
  className,
  variant = "outline",
  children,
  ...props
}: SuggestionProps) => {
  const handleClick = useCallback(() => {
    onClick?.(suggestion);
  }, [onClick, suggestion]);

  return (
    <Button
      size="sm"
      className={className}
      onClick={handleClick}
      type="button"
      variant={variant}
      {...props}
    >
      {children || suggestion}
    </Button>
  );
};
