import { memo, useId } from "react";
import type { ProfileTheme } from "./publicProfile";

// A local illustration. The horizon and stars are stable for each signing key.
const colors = {
  dusk: [
    "#20284f",
    "#707bb8",
    "#edaa9c",
    "#ffe4ba",
    "#82749c",
    "#515883",
    "#333f6a",
    "#1d2948",
    "#10182e",
  ],
  meadow: [
    "#123d49",
    "#559789",
    "#e1c985",
    "#fff1c8",
    "#799984",
    "#4a807a",
    "#2b5a5b",
    "#143d40",
    "#0c252a",
  ],
  ember: [
    "#5f354b",
    "#db796a",
    "#ffc571",
    "#fff2ce",
    "#da8267",
    "#aa5456",
    "#733749",
    "#492739",
    "#271929",
  ],
  iris: [
    "#362155",
    "#966cbb",
    "#ffacc7",
    "#ffecd8",
    "#a56fa2",
    "#734e91",
    "#493870",
    "#302550",
    "#1c1732",
  ],
};

export const ProfileCover = memo(function ProfileCover({
  author,
  theme,
}: {
  author: string;
  theme: ProfileTheme;
}) {
  const id = useId();
  const paint = (name: string) => `url(#${id}-${name})`;
  const [sky, mist, glow, sun, ...hills] = colors[theme];
  let seed = parseInt(author.slice(0, 8), 16) || 7;
  const random = () =>
    (seed = (Math.imul(1664525, seed) + 1013904223) >>> 0) / 4294967296;
  const light = 585 + Math.round(random() * 85);
  const ridge = (heights: number[], roughness: number) => {
    let path = "";
    function slope(x: number, y: number, end: number, h: number, r: number) {
      if (end - x < 3) {
        path += `L${end.toFixed(1)} ${h.toFixed(1)}`;
        return;
      }
      const mid = (x + end) / 2;
      const height = (y + h) / 2 + (random() - 0.5) * r;
      slope(x, y, mid, height, r * 0.62);
      slope(mid, height, end, h, r * 0.62);
    }
    const step = 1000 / (heights.length - 1);
    heights
      .slice(1)
      .forEach((h, i) =>
        slope(i * step, heights[i], (i + 1) * step, h, roughness),
      );
    return `M0 ${heights[0]}${path}V210H0Z`;
  };
  // The trunks follow the same shoreline as the foreground silhouette.
  const bank = [120, 150, 160, 173, 189, 205, 206, 195, 184, 155, 121];
  const ridges = [
    ridge([90, 72, 92, 60, 85, 71, 100, 88, 106, 92, 65, 83, 60, 77], 22),
    ridge([71, 90, 79, 99, 84, 110, 95, 114, 110, 87, 100, 64, 43], 18),
    ridge([54, 84, 102, 92, 113, 119, 125, 119, 99, 87, 70], 12),
    ridge([82, 101, 124, 121, 135, 137, 134, 124, 112, 102], 11),
  ];
  return (
    <svg
      className="profile-cover"
      viewBox="0 0 1000 200"
      preserveAspectRatio="xMidYMid slice"
      aria-hidden
    >
      <defs>
        <linearGradient id={id + "-sky"} x2="0" y2="1">
          <stop stopColor={sky} />
          <stop offset=".49" stopColor={mist} />
          <stop offset=".76" stopColor={glow} />
        </linearGradient>
        <radialGradient
          id={id + "-glow"}
          cx={light / 1000}
          cy=".57"
          r=".48"
          gradientTransform="translate(0 -0.57) scale(1 2)"
        >
          <stop stopColor={sun} />
          <stop offset=".32" stopColor={glow} stopOpacity=".75" />
          <stop offset="1" stopColor={glow} stopOpacity="0" />
        </radialGradient>
        <linearGradient id={id + "-lake"} x2="0" y2="1">
          <stop stopColor={mist} />
          <stop offset="1" stopColor={hills[3]} />
        </linearGradient>
        <filter id={id + "-grain"}>
          <feTurbulence
            type="fractalNoise"
            baseFrequency=".7"
            numOctaves="3"
            stitchTiles="stitch"
          />
        </filter>
        <path
          id={id + "-tree"}
          d="M0 0 L-3 24 -1 22 -6 39 -2 36 -9 55 -4 52 -12 70 -6 68 -14 85 -2 82 -2 100 2 100 2 82 13 85 7 70 11 71 4 51 9 54 3 36 6 38 1 21 3 22Z"
        />
      </defs>
      <path fill={paint("sky")} d="M0 0H1000V200H0Z" />
      <path fill={paint("glow")} d="M0 0H1000V200H0Z" />
      {Array.from({ length: 96 }, (_, i) => (
        <circle
          key={i}
          cx={random() * 1000}
          cy={random() * 83}
          r={random() * 0.9 + 0.3}
          fill="white"
          opacity={0.16 + random() * 0.65}
        />
      ))}
      <circle cx={light} cy="78" r="31" fill={sun} />
      {ridges.map((d, i) => (
        <path key={i} d={d} fill={hills[i]} />
      ))}
      <path fill={paint("lake")} d="M0 138H1000V200H0Z" />
      {Array.from({ length: 65 }, (_, i) => (
        <rect
          key={i}
          x={light + (random() - 0.6) * 160}
          y={139 + random() * 58}
          width={random() * 39}
          height={0.3 + random() * 1.5}
          rx="1"
          fill={sun}
          opacity={random() * 0.45}
        />
      ))}
      <path
        fill={hills[3]}
        d="M0 105L370 138 517 146 246 158 0 184Z M1000 100L765 138 704 141 866 154 1000 175Z"
      />
      <g fill={hills[4]}>
        {Array.from({ length: 135 }, (_, i) => {
          const distance = random() * 380;
          const x = i % 2 ? distance : 1000 - distance;
          const j = Math.floor(x / 100);
          const ground = bank[j] + (bank[j + 1] - bank[j]) * (x / 100 - j);
          const h = (1 - distance / 400) * (random() ** 2 * 80 + 20);
          return (
            <use
              key={i}
              href={"#" + id + "-tree"}
              transform={`translate(${x} ${ground + 6 - h}) scale(${h / 100})`}
            />
          );
        })}
        <path d={ridge(bank, 6)} />
      </g>
      <path
        d="M0 0H1000V200H0Z"
        filter={paint("grain")}
        opacity=".14"
        style={{ mixBlendMode: "soft-light" }}
      />
    </svg>
  );
});
