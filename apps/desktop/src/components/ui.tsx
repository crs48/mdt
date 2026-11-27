import type { ComponentProps, CSSProperties } from "react";
import { Button as SdkButton } from "@ui-sdk/react/button";
import { Avatar as SdkAvatar, AvatarFallback } from "@ui-sdk/react/avatar";

export { Field, FieldLabel, FieldDescription } from "@ui-sdk/react/field";
export { Input } from "@ui-sdk/react/input";
export { Textarea } from "@ui-sdk/react/textarea";
export { Separator } from "@ui-sdk/react/separator";
export { Tabs, TabsList, TabsTab, TabsPanel } from "@ui-sdk/react/tabs";
export {
  SegmentedControl,
  SegmentedControlItem,
} from "@ui-sdk/react/segmented-control";

type ButtonProps = Omit<ComponentProps<typeof SdkButton>, "className"> & {
  variant?: "plain" | "primary" | "secondary" | "ghost";
  className?: string;
};

const variants = {
  plain: "",
  primary: "primary",
  secondary: "secondary",
  ghost: "text-button",
};

export function Button({
  variant = "plain",
  className = "",
  ...props
}: ButtonProps) {
  return (
    <SdkButton
      className={`ui-button ${variants[variant]} ${className}`}
      {...props}
    />
  );
}

export function Avatar({
  name,
  style,
}: {
  name: string;
  style?: CSSProperties;
}) {
  // Adjacent text names the author; don't announce their initial a second time.
  return (
    <SdkAvatar className="avatar" style={style} aria-hidden="true">
      <AvatarFallback>{name.slice(0, 1).toUpperCase() || "M"}</AvatarFallback>
    </SdkAvatar>
  );
}
