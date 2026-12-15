// Adapted for MDT from Vercel AI Elements (Apache-2.0). See LICENSE.
import type { ComponentProps } from "react";
import { ChevronDownIcon, CheckIcon } from "lucide-react";
export const Task = (props: ComponentProps<"details">) => (
  <details className="vd-task" {...props} />
);
export const TaskTrigger = ({
  children,
  ...props
}: ComponentProps<"summary">) => (
  <summary {...props}>
    {children}
    <ChevronDownIcon />
  </summary>
);
export const TaskContent = (props: ComponentProps<"div">) => (
  <div className="vd-task-content" {...props} />
);
export const TaskItem = ({ children, ...props }: ComponentProps<"div">) => (
  <div {...props}>
    <CheckIcon />
    {children}
  </div>
);
