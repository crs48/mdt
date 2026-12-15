import { useId, useState } from "react";
import { ArrowDown, ArrowUp } from "lucide-react";
import { SegmentedControl, SegmentedControlItem } from "./components/ui";
import { duration, size, type Activity, type Bytes } from "./transferStats";

// Both lines use the same scale, rounded up to a readable tick in binary units.
function ceiling(peak: number) {
  if (!peak) return 1024;
  const unit = 1024 ** Math.floor(Math.log2(peak) / 10);
  const step = unit * 10 ** Math.floor(Math.log10(peak / unit));
  return Math.ceil(peak / step) * step;
}

const axes = ["uploaded_bytes", "downloaded_bytes"] as const;
const names = { uploaded_bytes: "up", downloaded_bytes: "down" };

export function TransferChart({ activity }: { activity: Activity }) {
  const [windowSize, setWindowSize] = useState(60);
  const [hover, setHover] = useState<number>();
  const [focus, setFocus] = useState<number>();
  const id = useId();
  const history = activity.history.slice(-windowSize);
  const count = history.length;
  const start = Math.max(0, count - Math.floor(activity.uptime_ms / 1000));
  const peak = Math.max(
    0,
    ...history.map((bin) => Math.max(bin.uploaded_bytes, bin.downloaded_bytes)),
  );
  const scale = ceiling(peak);
  const x = (index: number) => (index * 100) / (count - 1);
  const y = (bytes: number) => 100 - (bytes * 100) / scale;
  const index = hover ?? focus;
  const selected =
    index !== undefined && index >= start ? history[index] : undefined;
  const when = (i: number) =>
    i === count - 1
      ? "Latest second"
      : `${duration((count - 1 - i) * 1000)} ago`;
  const describe = (i: number, sample: Bytes) =>
    `${when(i)}, uploaded ${size(sample.uploaded_bytes)}, downloaded ${size(sample.downloaded_bytes)}`;
  return (
    <div className="transfer-graph">
      <div className="transfer-line">
        <div className="graph-legend">
          <span>
            <i className="up" /> Upload
          </span>
          <span>
            <i className="down" /> Download
          </span>
        </div>
        <SegmentedControl
          aria-label="Graph time range"
          value={String(windowSize)}
          onValueChange={(value) => {
            if (value) setWindowSize(Number(value));
            setHover(undefined);
            setFocus(undefined);
          }}
        >
          <SegmentedControlItem value="60">1 min</SegmentedControlItem>
          <SegmentedControlItem value="300">5 min</SegmentedControlItem>
        </SegmentedControl>
      </div>
      <div className="graph-plot">
        {[0, 0.5, 1].map((tick) => (
          <span
            className="graph-tick"
            key={tick}
            style={{ bottom: `${tick * 100}%` }}
          >
            {tick ? `${size(tick * scale)}/s` : "0"}
          </span>
        ))}
        <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden>
          {axes.map((axis) => {
            const line = history
              .slice(start)
              .map(
                (sample, i) =>
                  `${i ? "L" : "M"}${x(start + i)},${y(sample[axis])}`,
              )
              .join(" ");
            if (!line) return null;
            const gradient = id + axis;
            return (
              <g key={axis} className={names[axis]}>
                <defs>
                  <linearGradient id={gradient} x1="0" x2="0" y1="0" y2="1">
                    <stop stopColor="currentColor" stopOpacity=".22" />
                    <stop
                      offset="1"
                      stopColor="currentColor"
                      stopOpacity=".015"
                    />
                  </linearGradient>
                </defs>
                <path
                  d={`${line} L100,100 L${x(start)},100 Z`}
                  fill={`url(#${gradient})`}
                />
                <path
                  d={line}
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="1.8"
                  strokeDasharray={
                    axis === "downloaded_bytes" ? "5 3" : undefined
                  }
                  strokeLinejoin="round"
                  vectorEffect="non-scaling-stroke"
                />
              </g>
            );
          })}
        </svg>
        {!peak && !selected && (
          <span className="graph-idle">No peer traffic in this window</span>
        )}
        {index !== undefined && selected && (
          <div
            className="graph-marker"
            aria-hidden
            style={{ left: `${x(index)}%` }}
          >
            {axes.map((axis) => (
              <i
                key={axis}
                className={names[axis]}
                style={{ top: `${y(selected[axis])}%` }}
              />
            ))}
            <div className="graph-readout" data-left={x(index) > 50}>
              <strong>{when(index)}</strong>
              <span className="up">
                <ArrowUp />
                {size(selected.uploaded_bytes)}/s
              </span>
              <span className="down">
                <ArrowDown />
                {size(selected.downloaded_bytes)}/s
              </span>
            </div>
          </div>
        )}
        {count > start && (
          <input
            type="range"
            min={0}
            max={count - 1}
            value={index ?? count - 1}
            aria-label="Inspect peer speeds by second"
            aria-valuetext={
              selected && index !== undefined
                ? describe(index, selected)
                : index === undefined
                  ? describe(count - 1, history[count - 1])
                  : "Before this session"
            }
            onFocus={() => setFocus(count - 1)}
            onBlur={() => {
              setFocus(undefined);
              setHover(undefined);
            }}
            onKeyDown={(e) => {
              setHover(undefined);
              if (e.key === "Escape") e.currentTarget.blur();
            }}
            onChange={(e) => setFocus(e.currentTarget.valueAsNumber)}
            onPointerMove={(e) => {
              const rect = e.currentTarget.getBoundingClientRect();
              setHover(
                Math.max(
                  0,
                  Math.min(
                    count - 1,
                    Math.round(
                      ((e.clientX - rect.left) / rect.width) * (count - 1),
                    ),
                  ),
                ),
              );
            }}
            onPointerLeave={() => setHover(undefined)}
          />
        )}
        <div className="graph-times">
          {[4, 3, 2, 1, 0].map((i) => (
            <span key={i}>
              {i ? duration(i * windowSize * 250).replace(" 0s", "") : "Now"}
            </span>
          ))}
        </div>
      </div>
      <div className="transfer-session">
        <span>This session · {duration(activity.uptime_ms)}</span>
        <span>
          <ArrowUp className="up" aria-label="Uploaded" />
          {size(activity.uploaded_bytes)}
        </span>
        <span>
          <ArrowDown className="down" aria-label="Downloaded" />
          {size(activity.downloaded_bytes)}
        </span>
      </div>
    </div>
  );
}
