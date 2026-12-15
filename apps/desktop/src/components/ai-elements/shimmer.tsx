// Adapted for MDT from Vercel AI Elements (Apache-2.0). See LICENSE.
import { memo, type CSSProperties } from "react";
// CSS handles the animation so forced colors and reduced motion remain static.
export const Shimmer = memo(function Shimmer({
  children,
  duration = 2.15,
  spread = 2,
}: {
  children: string;
  duration?: number;
  spread?: number;
}) {
  const dynamicSpread = children.length * spread;
  return (
    <span
      className="vd-shimmer"
      style={
        {
          "--spread": dynamicSpread + "px",
          "--duration": duration + "s",
        } as CSSProperties
      }
    >
      {children}
    </span>
  );
});
