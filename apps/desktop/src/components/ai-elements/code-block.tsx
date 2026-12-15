// Adapted for MDT from Vercel AI Elements (Apache-2.0). See LICENSE.
import { Children, isValidElement, type ReactNode } from "react";
import { CopyAction } from "./message";
// React Markdown has already parsed this fence. Keep the code as inert text.
export function CodeBlock({ children }: { children?: ReactNode }) {
  const child = Children.toArray(children)[0];
  if (
    !isValidElement<{ children?: ReactNode; className?: string }>(child) ||
    typeof child.props.children !== "string"
  )
    return <pre>{children}</pre>;
  const code = child.props.children.replace(/\n$/, "");
  const language = child.props.className?.match(
    /^language-([\w+#.-]{1,24})$/,
  )?.[1];
  return (
    <div className="vd-code">
      <div className="vd-artifact-header">
        <strong>{language ?? "Code"}</strong>
        <CopyAction code={code} label="Copy code" />
      </div>
      <pre>{children}</pre>
    </div>
  );
}
