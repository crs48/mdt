// Adapted for MDT from Vercel AI Elements (Apache-2.0). See LICENSE.
import { Card, CardHeader, CardContent } from "../shadcn";
import type { ComponentProps } from "react";
import { CopyAction } from "./message";
export const Artifact = (props: ComponentProps<"div">) => (
  <Card className="vd-artifact" {...props} />
);
export const ArtifactHeader = (props: ComponentProps<"div">) => (
  <CardHeader className="vd-artifact-header" {...props} />
);
export const ArtifactContent = (props: ComponentProps<"div">) => (
  <CardContent className="vd-artifact-content" {...props} />
);
export function DraftArtifact({
  title,
  text,
  children,
}: {
  title: string;
  text: string;
  children?: React.ReactNode;
}) {
  return (
    <Artifact>
      <ArtifactHeader>
        <strong>{title}</strong>
        {children}
        <CopyAction label="Copy draft" code={text} />
      </ArtifactHeader>
      <ArtifactContent>
        <pre>{text}</pre>
      </ArtifactContent>
    </Artifact>
  );
}
