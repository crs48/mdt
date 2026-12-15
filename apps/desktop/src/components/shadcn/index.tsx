// Adapted from shadcn/ui's new-york-v4 registry (MIT, see LICENSE).
// Retain only Vibe's variants and map spacing and colors to MDT's theme.
import type * as React from "react";
function cn(...names: (string | undefined)[]) {
  return names.filter(Boolean).join(" ");
}

export function Card({ className, ...props }: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="card"
      className={cn(
        "flex min-w-0 flex-col overflow-hidden rounded-xl border",
        className,
      )}
      {...props}
    />
  );
}

export function CardHeader({
  className,
  ...props
}: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="card-header"
      className={cn("flex items-center gap-2", className)}
      {...props}
    />
  );
}

export function CardContent({
  className,
  ...props
}: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="card-content"
      className={cn("min-w-0", className)}
      {...props}
    />
  );
}

export function Empty({ className, ...props }: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="empty"
      className={cn("flex min-w-0 flex-col items-start", className)}
      {...props}
    />
  );
}

export function EmptyTitle({
  className,
  ...props
}: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="empty-title"
      className={cn("text-lg font-medium tracking-tight", className)}
      {...props}
    />
  );
}

export function EmptyDescription({
  className,
  ...props
}: React.ComponentProps<"p">) {
  return (
    <div
      data-slot="empty-description"
      className={cn("text-sm leading-relaxed", className)}
      {...props}
    />
  );
}

export function AttachmentGroup({
  className,
  ...props
}: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="attachment-group"
      className={cn("flex min-w-0 flex-wrap items-center", className)}
      {...props}
    />
  );
}

export function InputGroup({
  className,
  ...props
}: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="input-group"
      role="group"
      className={cn(
        "group/input-group relative flex min-w-0 flex-col transition-colors",
        className,
      )}
      {...props}
    />
  );
}

export function Textarea({
  className,
  ...props
}: React.ComponentProps<"textarea">) {
  return (
    <textarea
      data-slot="textarea"
      className={cn(
        "block w-full min-w-0 resize-none bg-transparent outline-none disabled:cursor-not-allowed disabled:opacity-50",
        className,
      )}
      {...props}
    />
  );
}

export function InputGroupAddon({
  align = "block-end",
  ...props
}: React.ComponentProps<"div"> & { align?: "block-end" | "block-start" }) {
  return (
    <div
      role="group"
      data-slot="input-group-addon"
      data-align={align}
      onClick={(e) => {
        if (!(e.target as HTMLElement).closest("button"))
          e.currentTarget.parentElement?.querySelector("textarea")?.focus();
      }}
      {...props}
    />
  );
}
export function InputGroupTextarea(props: React.ComponentProps<"textarea">) {
  return <Textarea data-slot="input-group-control" {...props} />;
}
export function Badge({
  variant = "outline",
  className,
  ...props
}: React.ComponentProps<"span"> & { variant?: "outline" | "secondary" }) {
  return (
    <span
      data-slot="badge"
      data-variant={variant}
      className={cn(
        "inline-flex shrink-0 items-center justify-center whitespace-nowrap rounded-md border text-xs font-medium",
        className,
      )}
      {...props}
    />
  );
}
export function Button({
  variant = "ghost",
  size = "icon-sm",
  className,
  ...props
}: React.ComponentProps<"button"> & {
  variant?: "ghost" | "outline" | "default";
  size?: "icon-sm" | "sm";
}) {
  return (
    <button
      type="button"
      data-slot="button"
      data-variant={variant}
      data-size={size}
      className={cn(
        "inline-flex shrink-0 cursor-pointer items-center justify-center gap-2 rounded-md text-sm font-medium whitespace-nowrap transition-colors disabled:pointer-events-none disabled:opacity-50",
        size === "icon-sm" ? "size-8" : "h-8 px-3",
        variant === "outline" ? "border" : "",
        className,
      )}
      {...props}
    />
  );
}
export function Alert({
  variant = "default",
  className,
  ...props
}: React.ComponentProps<"div"> & { variant?: "default" | "destructive" }) {
  return (
    <div
      role={variant === "destructive" ? "alert" : "status"}
      data-slot="alert"
      data-variant={variant}
      className={cn(
        "relative flex items-center gap-2 rounded-lg border",
        className,
      )}
      {...props}
    />
  );
}

export function Bubble({
  variant = "ghost",
  align = "start",
  className,
  ...props
}: React.ComponentProps<"div"> & {
  variant?: "muted" | "ghost";
  align?: "start" | "end";
}) {
  return (
    <div
      data-slot="bubble"
      data-variant={variant}
      data-align={align}
      className={cn("group/bubble relative min-w-0", className)}
      {...props}
    />
  );
}

export function BubbleContent({
  className,
  ...props
}: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="bubble-content"
      className={cn("min-w-0 max-w-full wrap-break-word", className)}
      {...props}
    />
  );
}
