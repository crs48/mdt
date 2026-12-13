import { memo } from "react";

// A deterministic landscape. No external images or requests on a private call.
export const Horizon = memo(function Horizon() {
  let seed = 531;
  const rand = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
  function ridge(heights: number[], color: string, rough: number) {
    const line: string[] = [];
    function split(x: number, y: number, r: number, h: number, noise: number) {
      if (r - x < 2) {
        line.push(Math.round(x) + "," + Math.round(y));
        return;
      }
      const m = (x + r) / 2,
        v = (y + h) / 2 + (rand() - 0.5) * noise;
      split(x, y, m, v, noise * 0.62);
      split(m, v, r, h, noise * 0.62);
    }
    const step = 1440 / (heights.length - 1);
    heights
      .slice(1)
      .forEach((y, i) => split(i * step, heights[i], (i + 1) * step, y, rough));
    return <polygon points={line.join(" ") + " 1440,810 0,810"} fill={color} />;
  }
  return (
    <svg
      aria-hidden="true"
      className="horizon"
      viewBox="0 0 1440 810"
      preserveAspectRatio="xMidYMid slice"
    >
      <defs>
        <linearGradient id="sky" x2="0" y2="1">
          <stop stopColor="#262442" />
          <stop offset=".3" stopColor="#99688b" />
          <stop offset=".53" stopColor="#fa9276" />
          <stop offset=".68" stopColor="#ffd398" />
        </linearGradient>
        <radialGradient id="bloom">
          <stop stopColor="#ffdc8f" />
          <stop offset="1" stopColor="#ffaf73" stopOpacity="0" />
        </radialGradient>
        <linearGradient id="bay" x2="0" y2="1">
          <stop stopColor="#ec987d" />
          <stop offset=".28" stopColor="#995b76" />
          <stop offset="1" stopColor="#312643" />
        </linearGradient>
      </defs>
      <rect width="1440" height="810" fill="url(#sky)" />
      <circle cx="1040" cy="408" r="455" fill="url(#bloom)" />
      {Array.from({ length: 185 }, (_, i) => (
        <circle
          key={i}
          cx={rand() * 1440}
          cy={rand() * 306}
          r={0.3 + rand() * 1.25}
          fill="#ffebd6"
          opacity={rand() * 0.76}
        />
      ))}
      <circle cx="1040" cy="389" r="97" fill="#ffedbb" />
      {[
        [832, 293, 1],
        [879, 273, 0.72],
        [812, 254, 0.6],
        [918, 281, 0.45],
        [853, 252, 0.5],
      ].map(([x, y, k]) => (
        <path
          key={x}
          transform={`translate(${x} ${y}) scale(${k}) rotate(-9)`}
          d="M-17 -6Q-7 -5 0 0Q7 -8 17 -8Q7 -4 1 4Q-6 -2 -17 -6"
          fill="#54364a"
        />
      ))}
      {ridge(
        [
          365, 270, 272, 318, 379, 343, 375, 432, 391, 452, 472, 437, 461, 412,
          395, 352, 323,
        ],
        "#d97770",
        45,
      )}
      {ridge(
        [
          310, 252, 313, 350, 370, 330, 402, 381, 446, 467, 497, 501, 475, 491,
          440, 381, 398,
        ],
        "#a25768",
        40,
      )}
      {ridge(
        [
          260, 318, 295, 391, 408, 397, 431, 448, 492, 478, 506, 524, 511, 498,
          462, 453, 401,
        ],
        "#74415b",
        35,
      )}
      <rect y="524" width="1440" height="286" fill="url(#bay)" />
      {Array.from({ length: 310 }, (_, i) => {
        const v = rand();
        return (
          <rect
            key={i}
            x={1040 + (rand() - 0.5) * (110 + v * 190) - 25}
            y={524 + v * 286}
            width={4 + rand() * 62}
            height={rand() * 2 + 0.4}
            fill="#ffe29d"
            opacity={rand() * (1 - v)}
          />
        );
      })}
      <clipPath id="shore">
        <path d="M0 0H1440V550Q1290 550 1220 561L1370 565L1230 571L1300 576L880 580L1100 586L780 591L1040 599L720 609L800 613L0 676Z" />
      </clipPath>
      <g clipPath="url(#shore)">
        {ridge(
          [
            252, 267, 345, 339, 411, 440, 443, 490, 504, 526, 543, 557, 590,
            611, 630, 638, 648,
          ],
          "#472d4a",
          26,
        )}
        {ridge(
          [
            735, 730, 720, 712, 690, 695, 680, 676, 660, 640, 605, 575, 559,
            535, 495, 450, 392,
          ],
          "#422b46",
          27,
        )}
      </g>
      {ridge(
        [
          370, 332, 364, 451, 479, 543, 580, 641, 703, 729, 718, 677, 659, 598,
          571, 488, 448,
        ],
        "#241c34",
        35,
      )}
      {Array.from({ length: 145 }, (_, i) => {
        const x = rand() * 325,
          h = 15 + rand() * x * 0.49;
        return (
          <path
            key={i}
            fill="#191729"
            transform={`translate(${1115 + x},${745 - x * 0.69}) scale(${h / 100})`}
            d="M0 -100L-7 -61L-3 -62L-12 -38L-7 -41L-17 -10L-11 -14L-20 0L20 0L11 -14L17 -10L7 -41L12 -38L3 -62L7 -61Z"
          />
        );
      })}
      <path d="M0 702Q620 830 1120 729L1440 500V810H0Z" fill="#191729" />
    </svg>
  );
});
