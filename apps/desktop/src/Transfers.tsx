import { useState } from "react";
import {
  ArrowDown,
  ArrowUp,
  ArrowUpDown,
  CircleCheck,
  CircleHelp,
  CircleMinus,
  Clock3,
  Pause,
  Play,
  SlidersHorizontal,
  UsersRound,
  X,
} from "lucide-react";
import { Tooltip, TooltipContent, TooltipTrigger } from "@ui-sdk/react/tooltip";
import {
  Button,
  SegmentedControl,
  SegmentedControlItem,
} from "./components/ui";
import { Sheet } from "./FeedTools";
import { Seeding } from "./Seeding";
import { BackgroundSettings, type BackgroundPreferences } from "./Background";
import { TransferContent } from "./TransferContent";
import { TransferChart } from "./TransferChart";
import {
  duration,
  ratio,
  size,
  useTransfers,
  type Activity,
  type SeedingStatus,
  type Traffic,
  type Transfer,
} from "./transferStats";
import "./transfers.css";

function Help({ label, children }: { label: string; children: string }) {
  return (
    <Tooltip toggleable delay={240} type="description">
      <TooltipTrigger aria-label={`About ${label}`} className="transfer-help">
        <CircleHelp />
      </TooltipTrigger>
      <TooltipContent
        className="transfer-tip"
        sideOffset={6}
        collisionPadding={12}
      >
        {children}
      </TooltipContent>
    </Tooltip>
  );
}

function Summary({
  activity,
  traffic,
}: {
  activity: Activity | null;
  traffic: Traffic;
}) {
  const latest = activity?.history.at(-1);
  const active =
    activity?.transfers.filter((row) => row.state === "active").length ?? 0;
  return (
    <dl className="transfer-metrics">
      <div>
        <dt>
          <ArrowUp className="up" /> Upload{" "}
          <Help label="uploads">
            Sending public posts, proof updates and media to peers is called
            seeding. The speed shows the last full second. The total counts
            bytes sent from this profile.
          </Help>
        </dt>
        <dd>
          {size(latest?.uploaded_bytes ?? 0)}
          <small>/s</small>
        </dd>
        <dd>{size(traffic.uploaded_bytes)} all time</dd>
      </div>
      <div>
        <dt>
          <ArrowDown className="down" /> Download{" "}
          <Help label="downloads">
            Peer downloads bring public posts and media to this device. The
            total counts verified downloads. A file in progress can appear in
            the graph before it counts toward your ratio.
          </Help>
        </dt>
        <dd>
          {size(latest?.downloaded_bytes ?? 0)}
          <small>/s</small>
        </dd>
        <dd>{size(traffic.downloaded_bytes)} all time</dd>
      </div>
      <div>
        <dt>
          <ArrowUpDown /> Share ratio{" "}
          <Help label="share ratio">
            All-time bytes uploaded divided by verified bytes downloaded. A
            ratio of 2 means you’ve sent twice what you’ve received. You can
            download at any ratio.
          </Help>
        </dt>
        <dd>
          {ratio(traffic.ratio)}
          {traffic.ratio !== null && <small>×</small>}
        </dd>
        <dd>{traffic.ratio === null ? "No downloads yet" : "All time"}</dd>
      </div>
      <div>
        <dt>
          <UsersRound /> Active peers{" "}
          <Help label="active peers">
            Each peer is another device exchanging data with you right now. A
            peer can handle several transfers. The labels below change each
            session.
          </Help>
        </dt>
        <dd>{activity?.active_peers ?? 0}</dd>
        <dd>
          {active} active {active === 1 ? "transfer" : "transfers"}
        </dd>
      </div>
    </dl>
  );
}

function Row({
  row,
  selectPeer,
}: {
  row: Transfer;
  selectPeer: (value: string) => void;
}) {
  const live = row.state === "active";
  const complete = row.state === "complete";
  const progress =
    live && row.total_bytes
      ? Math.min(100, Math.floor((row.bytes * 100) / row.total_bytes))
      : null;
  const average = row.elapsed_ms
    ? size((row.bytes * 1000) / row.elapsed_ms) + "/s"
    : "—";
  return (
    <tr>
      <td>
        <TransferContent row={row} />
      </td>
      <td className="transfer-peer">
        <Button
          variant="ghost"
          onClick={() => selectPeer(row.peer)}
          aria-label={`Filter by ${row.peer}`}
        >
          {row.peer}
        </Button>
      </td>
      <td>
        <span className="transfer-state" data-state={row.state}>
          {live ? <Clock3 /> : complete ? <CircleCheck /> : <CircleMinus />}
          {live
            ? progress === null
              ? "In progress"
              : `${progress}%`
            : complete
              ? "Complete"
              : "Interrupted"}
        </span>
        {progress !== null && (
          <progress value={progress} max={100} aria-label="Transfer progress" />
        )}
      </td>
      <td>
        {size(row.bytes)}
        {live && !!row.total_bytes && (
          <span className="transfer-total"> / {size(row.total_bytes)}</span>
        )}
      </td>
      <td className="transfer-average">{average}</td>
      <td className="transfer-elapsed">
        {row.elapsed_ms < 1000
          ? row.elapsed_ms
            ? `${row.elapsed_ms} ms`
            : "<1 ms"
          : duration(row.elapsed_ms)}
      </td>
      <td>
        {live
          ? "Now"
          : row.age_ms < 1000
            ? "Just now"
            : `${duration(row.age_ms)} ago`}
      </td>
    </tr>
  );
}

function TransferLog({ transfers }: { transfers: Transfer[] }) {
  const [filter, setFilter] = useState("all");
  const [expanded, setExpanded] = useState(false);
  const [peer, setPeer] = useState<string>();
  const recent = peer
    ? transfers.filter((row) => row.peer === peer)
    : transfers;
  const rows = recent.filter(
    (row) =>
      filter === "all" || filter === row.direction || filter === row.state,
  );
  const limit = Math.max(
    6,
    rows.filter((row) => row.state === "active").length,
  );
  return (
    <section className="transfer-log">
      <div className="transfer-line">
        <h3>
          Transfer history{" "}
          <Help label="transfer history">
            Active transfers appear first, followed by the last 50 that ended. A
            row can represent a batch of posts, a file or a proof update. Hover,
            focus or tap the content for a preview. Choose a peer to see its
            recent totals. An interruption can mean another peer answered first.
          </Help>
        </h3>
        <SegmentedControl
          aria-label="Filter transfers"
          value={filter}
          onValueChange={(value) => {
            setFilter(value ?? "all");
            setExpanded(false);
          }}
        >
          <SegmentedControlItem value="all">All</SegmentedControlItem>
          <SegmentedControlItem value="active">Active</SegmentedControlItem>
          <SegmentedControlItem value="upload">Uploads</SegmentedControlItem>
          <SegmentedControlItem value="download">
            Downloads
          </SegmentedControlItem>
        </SegmentedControl>
      </div>
      {peer && (
        <div className="transfer-session peer-filter">
          <Button
            variant="secondary"
            onClick={() => setPeer(undefined)}
            aria-label="Clear peer filter"
          >
            {peer} <X size={13} />
          </Button>
          <span>Recent transfers · {recent.length}</span>
          <span>
            <ArrowUp className="up" aria-label="Uploaded" />
            {size(
              recent.reduce(
                (sum, t) => sum + (t.direction === "upload" ? t.bytes : 0),
                0,
              ),
            )}
          </span>
          <span>
            <ArrowDown className="down" aria-label="Downloaded" />
            {size(
              recent.reduce(
                (sum, t) => sum + (t.direction === "download" ? t.bytes : 0),
                0,
              ),
            )}
          </span>
        </div>
      )}
      {rows.length ? (
        <>
          <div
            className="transfer-scroll"
            tabIndex={0}
            role="region"
            aria-label="Peer transfer details"
          >
            <table>
              <thead>
                <tr>
                  <th>Content</th>
                  <th>Peer</th>
                  <th>Status</th>
                  <th>Transferred</th>
                  <th className="transfer-average">Avg. speed</th>
                  <th className="transfer-elapsed">Duration</th>
                  <th>Activity</th>
                </tr>
              </thead>
              <tbody>
                {(expanded ? rows : rows.slice(0, limit)).map((row) => (
                  <Row row={row} key={row.id} selectPeer={setPeer} />
                ))}
              </tbody>
            </table>
          </div>
          {rows.length > limit && (
            <Button
              variant="ghost"
              className="transfer-more"
              onClick={() => setExpanded(!expanded)}
            >
              {expanded ? "Show fewer" : `Show all ${rows.length} transfers`}
            </Button>
          )}
        </>
      ) : (
        <p className="transfer-empty">
          {filter === "all"
            ? peer
              ? "This peer has no transfers left in recent history."
              : "No transfers yet. Your first exchange with a peer will appear here."
            : filter === "active"
              ? "No transfers in progress."
              : `No ${filter}s in recent history.`}
        </p>
      )}
    </section>
  );
}

function Limits({ seeding }: { seeding: SeedingStatus }) {
  const { limits, config, remaining_burst_bytes: remaining } = seeding;
  const mode = {
    off: "Off",
    auto: "Automatic",
    full: "Full",
    light: "Light",
    plugged: "Light when plugged in",
  }[config.mode];
  const power = {
    external: "Plugged in",
    battery: "On battery",
    unknown: "Power unknown",
  }[seeding.power];
  return (
    <section className="transfer-limits">
      <div className="transfer-line">
        <h3>
          Sharing limits{" "}
          <Help label="sharing limits">
            MDT reserves space in the upload budget before sending a response.
            It refills gradually. A large file may need to wait for more
            capacity or another peer.
          </Help>
        </h3>
        <span>
          {mode} · {power}
        </span>
      </div>
      {limits.connections > 0 ? (
        <>
          <div className="transfer-budget">
            <span>Upload budget available</span>
            <strong>
              {size(remaining)} of {size(limits.burst_bytes)}
            </strong>
          </div>
          <meter
            min={0}
            max={limits.burst_bytes}
            value={remaining}
            aria-label="Available upload budget"
          />
          <dl>
            <div>
              <dt>Refill rate</dt>
              <dd>{size(limits.bytes_per_minute)}/min</dd>
            </div>
            <div>
              <dt>Per connection</dt>
              <dd>{size(limits.session_bytes)}</dd>
            </div>
            <div>
              <dt>Incoming connections</dt>
              <dd>{limits.connections} max</dd>
            </div>
            <div>
              <dt>Requests</dt>
              <dd>{limits.requests_per_minute}/min</dd>
            </div>
          </dl>
        </>
      ) : (
        <p>The upload budget is unavailable while sharing is paused.</p>
      )}
    </section>
  );
}

function Guide({ traffic }: { traffic: Traffic }) {
  return (
    <details className="transfer-guide">
      <summary>How does peer sharing work?</summary>
      <h4>What am I sharing?</h4>
      <p>
        When another device asks for a public post or file you have, MDT can
        send a copy. This is called seeding. Proofs let devices verify a post’s
        signature. Peer transfers exclude private drafts.
      </p>
      <h4>Who wrote the post?</h4>
      <p>
        Content shows the name on the signed post when MDT can identify a single
        author. The peer is the device sending or receiving a copy. Hover, focus
        or tap the name to read an excerpt or preview a local file. MDT checks
        downloads before showing them.
      </p>
      <h4>Does my ratio matter?</h4>
      <p>
        There’s no minimum ratio to download. When several peers have a copy,
        MDT considers response time and gives peers with lower ratios more
        chances to share. When you seed, peers can request a smoothed ratio,
        currently {ratio(traffic.selection_ratio_milli / 1000)}×. It starts at
        1× and stays between 0.25× and 4×. Your precise totals stay here.
      </p>
      <h4>Why can the numbers differ?</h4>
      <p>
        Session counts include partial transfers. All-time downloads count
        verified data, and uploads count bytes sent even if the other device
        disconnects. These numbers exclude connection overhead, tracker
        downloads and social imports. A KiB is 1,024 bytes.
      </p>
      <p>
        The graph, peer labels and history live in memory until the peer session
        ends. MDT saves only aggregate upload and download totals for this view.
      </p>
    </details>
  );
}

export function Transfers({
  openNetwork,
  preferences,
}: {
  openNetwork: () => void;
  preferences: BackgroundPreferences;
}) {
  const [frozen, setFrozen] = useState(false);
  const [settings, setSettings] = useState(false);
  const { snapshot, stale } = useTransfers(frozen);
  if (!snapshot)
    return (
      <div className="transfers" role="status">
        {stale
          ? "Couldn’t read transfer statistics. Retrying…"
          : "Checking peer activity…"}
      </div>
    );
  const { activity, seeding, traffic } = snapshot;
  const paused = seeding?.limits.connections === 0;
  return (
    <div className="transfers">
      <div className="transfer-line transfer-top">
        <h2>Peer activity</h2>
        <span
          className="transfer-status"
          data-live={!stale && !frozen && !!activity}
        >
          {stale
            ? "Reconnecting"
            : frozen
              ? "Frozen"
              : activity
                ? "Live"
                : "Local mode"}
        </span>
        {activity && (
          <>
            <Button
              variant="ghost"
              onClick={() => setFrozen(!frozen)}
              disabled={stale}
              className="transfer-freeze"
            >
              {frozen ? <Play /> : <Pause />}
              {frozen ? "Resume live" : "Freeze view"}
            </Button>
          </>
        )}
        <BackgroundSettings preferences={preferences} />
        {activity && (
          <Button
            variant="secondary"
            onClick={() => setSettings(true)}
            aria-label="Sharing settings"
          >
            <SlidersHorizontal />
            <span>Sharing settings</span>
          </Button>
        )}
      </div>
      {stale && (
        <p role="alert">
          Updates stopped. Showing the last reading while MDT retries.
        </p>
      )}
      {frozen && (
        <p role="status">View frozen. Transfers continue in the background.</p>
      )}
      {paused && (
        <p role="status">
          Uploads paused · {seeding.paused_reason ?? "Sharing unavailable"}.
          Downloads are still available.
        </p>
      )}
      {traffic.checkpoint_error && (
        <p role="alert">
          MDT couldn’t save your totals. Recent activity may be lost on restart.
        </p>
      )}
      <div className="transfer-overview">
        <Summary activity={activity} traffic={traffic} />
        {activity ? (
          <TransferChart activity={activity} />
        ) : (
          <div className="transfer-offline">
            <p>
              Peer networking hasn’t started. These are the last totals saved on
              this device.
            </p>
            <Button variant="secondary" onClick={openNetwork}>
              Open Network
            </Button>
          </div>
        )}
      </div>
      {activity && (
        <>
          <TransferLog transfers={activity.transfers} />
          <Limits seeding={seeding} />
        </>
      )}
      <Guide traffic={traffic} />
      {settings && (
        <Sheet title="Sharing settings" close={() => setSettings(false)}>
          <div className="transfer-settings">
            <Seeding />
          </div>
        </Sheet>
      )}
    </div>
  );
}
