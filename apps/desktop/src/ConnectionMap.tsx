import { useState } from "react";
import {
  ChevronLeft,
  ChevronRight,
  Info,
  Orbit,
  Radar,
  UserPlus,
} from "lucide-react";
import { Seal, timeLabel } from "./FeedTools";
import { Mark } from "./Mark";
import type { Person } from "./NetworkPeople";
import "./connection-map.css";

// Elliptical orbits leave room for names. Locations convey no geography or
// peer availability. Use the very same filtered people as the list below.
function positions(count: number) {
  switch (count) {
    case 1:
      return [[79, 43]];
    case 2:
      return [
        [21, 37],
        [79, 59],
      ];
    case 3:
      return [
        [18, 46],
        [74, 22],
        [73, 73],
      ];
    case 4:
      return [
        [24, 23],
        [77, 29],
        [72, 76],
        [22, 71],
      ];
    case 5:
      return [
        [31, 20],
        [73, 22],
        [85, 61],
        [58, 80],
        [17, 61],
      ];
    default:
      return [
        [27, 23],
        [70, 19],
        [87, 50],
        [69, 77],
        [31, 76],
        [12, 49],
      ];
  }
}

function arc(x: number, y: number, bend: number) {
  return `M 50 48 Q ${(x + 50) / 2 - (y - 48) * bend} ${(y + 48) / 2 + (x - 50) * bend} ${x} ${y}`;
}

function mapStatus(p: Person) {
  if (p.state === "expired") return "Verification expired";
  if (p.match?.last_sync)
    return "Synced " + timeLabel(p.match.last_sync).toLowerCase();
  if (p.state === "waiting") return "Waiting for peer";
  if (p.following) return "Following";
  return p.match?.new ? "New match" : "Matched";
}

export function ConnectionMap({
  people,
  select,
  discover,
  invite,
  filtered,
  clear,
}: {
  people: Person[];
  select: (id: string) => void;
  discover: () => void;
  invite?: () => void;
  filtered: boolean;
  clear: () => void;
}) {
  const [page, setPage] = useState(0);
  const [hover, highlight] = useState<string>();
  const [guide, showGuide] = useState(false);
  const pages = Math.ceil(people.length / 6);
  const index = Math.max(0, Math.min(pages - 1, page));
  const group = people.slice(index * 6, index * 6 + 6);
  const points = positions(group.length);
  const empty = !group.length;
  return (
    <section className="net-map" aria-label="Connection map">
      <div className="net-map-bar">
        <span className="net-map-title">
          <Orbit size={16} /> Connection map
          <button
            className="net-map-help"
            aria-label="How to read the map"
            aria-expanded={guide}
            onClick={() => showGuide(!guide)}
            onBlur={() => showGuide(false)}
            onKeyDown={(e) => {
              if (e.key === "Escape") showGuide(false);
            }}
          >
            <Info size={14} />
          </button>
          <span className="net-map-guide" role="tooltip">
            <span>
              <i />
              Synced at least once
            </span>
            <span>
              <i />
              Waiting for a peer or verification
            </span>
            <span>
              <i />
              Following or matched
            </span>
            People can be offline after a sync. Select anyone for details.
          </span>
        </span>
        {pages > 1 && (
          <div className="net-map-pages">
            <button
              aria-label="Previous connections"
              onClick={() => setPage((index + pages - 1) % pages)}
            >
              <ChevronLeft />
            </button>
            <span>
              {index + 1} / {pages}
            </span>
            <button
              aria-label="Next connections"
              onClick={() => setPage((index + 1) % pages)}
            >
              <ChevronRight />
            </button>
          </div>
        )}
      </div>
      <div className="net-orbit" data-empty={empty}>
        <div className="net-rings" aria-hidden="true" />
        <svg
          className="net-links"
          viewBox="0 0 100 100"
          preserveAspectRatio="none"
          aria-hidden="true"
        >
          {group.map((p, i) => {
            const [x, y] = points[i];
            const d = arc(x, y, i % 2 === 0 ? 0.16 : -0.16);
            return (
              <g
                key={p.id}
                data-state={p.state}
                data-highlight={hover === p.id}
              >
                <path d={d} vectorEffect="non-scaling-stroke" />
                <path
                  d={d}
                  vectorEffect="non-scaling-stroke"
                  pathLength="100"
                  strokeDasharray="0.1 1200"
                  strokeDashoffset={-1 * (i % 2 === 0 ? 49 : 65)}
                />
              </g>
            );
          })}
        </svg>
        <div className="net-me">
          <Mark />
          <span>You</span>
        </div>
        {group.map((p, i) => {
          const [x, y] = points[i];
          return (
            <button
              key={p.id}
              className="net-node"
              data-state={p.state}
              data-edge={x < 23 ? "left" : x > 77 ? "right" : undefined}
              data-below={y > 60}
              style={{ left: x + "%", top: y + "%" }}
              onClick={() => select(p.id)}
              aria-label={`Connection details for ${p.name}`}
              aria-description={mapStatus(p)}
              onMouseEnter={() => highlight(p.id)}
              onMouseLeave={() => highlight(undefined)}
              onFocus={() => highlight(p.id)}
              onBlur={() => highlight(undefined)}
            >
              <Seal id={p.id} />
              <span className="net-node-name" dir="auto">
                {p.name}
              </span>
              {hover === p.id && (
                <span className="net-node-status" aria-hidden="true">
                  <bdi>{p.name}</bdi>
                  <small>{mapStatus(p)}</small>
                </span>
              )}
            </button>
          );
        })}
        {empty && (
          <div className="net-map-welcome">
            {filtered ? (
              <button onClick={clear}>Clear filters</button>
            ) : (
              <>
                <button onClick={discover}>
                  <Radar />
                  Find people
                </button>
                {invite && (
                  <button onClick={invite}>
                    <UserPlus />
                    Invite
                  </button>
                )}
              </>
            )}
          </div>
        )}
      </div>
    </section>
  );
}
