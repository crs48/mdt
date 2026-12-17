import { useState, type ReactNode } from "react";
import { TrackerCommunities } from "./TrackerCommunities";
import {
  ArrowDown,
  ArrowRight,
  ArrowUp,
  ArrowUpDown,
  Cable,
  ChevronRight,
  CircleAlert,
  Heart,
  Inbox,
  LoaderCircle,
  Radar,
  RefreshCw,
  Settings2,
  SlidersHorizontal,
  UserPlus,
  UsersRound,
} from "lucide-react";
import { CommunityPanel, type Community } from "./Community";
import { type BackgroundPreferences, BackgroundSettings } from "./Background";
import {
  DiscoverySettings,
  discoveryLabel,
  useDiscovery,
  type DiscoveryState,
} from "./Discovery";
import { Sheet, timeLabel } from "./FeedTools";
import { type Person, NetworkPeople, PersonDetails } from "./NetworkPeople";
import { PeerConnection } from "./PeerConnection";
import { SharingOptions, useSeeding } from "./Seeding";
import { size, ratio } from "./transferStats";
import type { Snapshot } from "./types";
import { Button } from "./components/ui";
import "./network.css";

type Panel =
  | "peer"
  | "discovery"
  | "sharing"
  | "invite"
  | "requests"
  | "community"
  | Person;
type Open = (panel: Panel) => void;

function DiscoverySummary({
  discovery: d,
  open,
  discover,
  profile,
}: {
  discovery: DiscoveryState;
  open: Open;
  discover: () => void;
  profile: () => void;
}) {
  const { config, progress } = d.state ?? {};
  const checking = d.busy && d.operation !== "seen";
  const checked = progress?.checked_at;
  const needsHelp =
    progress &&
    ["fallback", "needs_attention", "interrupted"].includes(progress.status);
  return (
    <section className="net-box net-discovery">
      <div className="net-line">
        <h3>
          <Radar />
          Discovery
        </h3>
        <Button
          variant="ghost"
          aria-label="Discovery settings"
          data-tip="Discovery settings"
          onClick={() => open("discovery")}
          disabled={!config}
        >
          <SlidersHorizontal />
        </Button>
      </div>
      {d.unavailable ? (
        <p role="alert">
          Can’t read discovery status.{" "}
          <button onClick={() => void d.load()}>Retry</button>
        </p>
      ) : !config ? (
        <p>Checking discovery…</p>
      ) : !config.enabled ? (
        <p>Find people you know from your connected accounts.</p>
      ) : (
        <>
          <p className="net-source">
            {progress?.status === "fallback"
              ? "Bluesky"
              : config.url.replace(/^https?:\/\//, "")}{" "}
            ·{" "}
            {checking
              ? "Checking…"
              : checked
                ? "Checked " + timeLabel(checked).toLowerCase()
                : "First check pending"}
          </p>
          {!needsHelp && d.state && (
            <div className="net-last-check">
              <span data-tip="Verified account matches in discovery">
                <UsersRound />
                {d.state.matches.length}{" "}
                {d.state.matches.length === 1 ? "match" : "matches"}
              </span>
              <span data-tip="Sync posts from people you follow">
                <RefreshCw />
                Auto-sync {config.sync_connections ? "on" : "off"}
              </span>
            </div>
          )}
          {needsHelp && (
            <div className="net-warning">
              <CircleAlert />
              <span>{progress.detail || "Check your discovery settings."}</span>
            </div>
          )}
        </>
      )}
      <div className="net-actions">
        <Button
          variant="secondary"
          disabled={!config || d.busy || d.unavailable}
          onClick={discover}
        >
          {checking && <LoaderCircle className="net-spinner" />}
          {checking
            ? "Finding people…"
            : config?.enabled
              ? "Find people"
              : "Set up discovery"}
        </Button>
        <Button
          variant="ghost"
          onClick={profile}
          data-tip="Manage connected accounts in Profile"
        >
          Accounts
          <ChevronRight />
        </Button>
      </div>
    </section>
  );
}

function CommunitySummary({
  community: c,
  open,
}: {
  community: Community;
  open: Open;
}) {
  const member = c.members.includes(c.author);
  return (
    <section className="net-box net-community">
      <div className="net-line">
        <h3>
          <UsersRound />
          Community
        </h3>
        {member && (
          <button onClick={() => open("community")}>
            {c.members.length} {c.members.length === 1 ? "member" : "members"}
            <ChevronRight />
          </button>
        )}
      </div>
      {member ? (
        <button className="net-thanks" onClick={() => open("invite")}>
          <span>
            <Heart /> {c.contributors}{" "}
            {c.contributors === 1 ? "thank you" : "thanks"}{" "}
          </span>
          <span className="net-dashes" aria-hidden="true">
            {Array.from({ length: 9 }, (_, i) => (
              <i key={i} data-active={i < c.contributors} />
            ))}
          </span>
          <small>
            {c.contributors >= 9
              ? "All five invitations unlocked"
              : `${3 - (c.contributors % 3)} more ${c.contributors % 3 === 2 ? "member" : "members"} to unlock another invitation`}
          </small>
        </button>
      ) : (
        <p>Join with a friend’s invitation or request one.</p>
      )}
      {c.conflicts > 0 && (
        <p role="alert">
          There are conflicting invitations. Check community details.
        </p>
      )}
      <button className="net-request" onClick={() => open("requests")}>
        <Inbox />
        {member ? "Invitation requests" : "Request an invitation"}
        <ChevronRight />
      </button>
    </section>
  );
}

function SharingSummary({
  controls,
  open,
  transfers,
  preferences,
}: {
  controls: ReturnType<typeof useSeeding>;
  open: Open;
  transfers: () => void;
  preferences: BackgroundPreferences;
}) {
  const { status, busy, enabled, change, serving, error, dedicated } = controls;
  const traffic = status?.traffic;
  const total = traffic && traffic.uploaded_bytes + traffic.downloaded_bytes;
  return (
    <section className="net-box net-sharing">
      <div className="net-line">
        <h3>
          <ArrowUpDown />
          Sharing
        </h3>
        <button
          className="net-toggle"
          role="switch"
          aria-checked={enabled}
          aria-label="Allow seeding"
          data-tip={enabled ? "Pause seeding" : "Enable automatic seeding"}
          disabled={!status || busy}
          onClick={() => void change(enabled ? "off" : "auto")}
        />
      </div>
      <p role="status">
        {!status
          ? "Checking sharing…"
          : serving
            ? dedicated
              ? "Dedicated seeder"
              : "Seeding public posts and media"
            : (status.paused_reason ?? "Sharing paused")}
      </p>
      {error && <p role="alert">{error}</p>}
      {traffic && (
        <>
          <button
            className="net-traffic"
            onClick={transfers}
            aria-label="View live transfers"
          >
            <span data-tip="Uploaded bytes divided by downloaded bytes">
              Share ratio{" "}
              <strong>
                {ratio(traffic.ratio)}
                {traffic.ratio !== null ? "×" : ""}
              </strong>
            </span>
            <span className="net-balance" aria-hidden="true" data-idle={!total}>
              <i
                style={{
                  width:
                    (total ? (100 * traffic.uploaded_bytes) / total : 0) + "%",
                }}
              />
            </span>
            <span>
              <span>
                <ArrowUp aria-label="Uploaded" />
                {size(traffic.uploaded_bytes)}
              </span>
              <span>
                <ArrowDown aria-label="Downloaded" />
                {size(traffic.downloaded_bytes)}
              </span>
            </span>
            <span className="net-view-transfers">
              View live transfers <ArrowRight />
            </span>
          </button>
          {traffic.checkpoint_error && (
            <p role="alert">Couldn’t save transfer totals.</p>
          )}
        </>
      )}
      <div className="net-controls">
        <Button variant="ghost" onClick={() => open("sharing")}>
          <Settings2 />
          Sharing settings
        </Button>
        <BackgroundSettings preferences={preferences} />
      </div>
    </section>
  );
}

type NetworkProps = {
  children?: ReactNode;
  pendingCircles?: boolean;
  onContact?: (author: string, name: string) => void;
  community?: Community;
  contacts: Snapshot["contacts"];
  known: [string, string][];
  preferences: BackgroundPreferences;
  ticket: string;
  peer: string;
  setTicket: (ticket: string) => void;
  setPeer: (ticket: string) => void;
  refresh: () => Promise<void>;
  notice: (text: string) => void;
  posts: (id: string) => void;
  transfers: () => void;
  profile: () => void;
  visitProfile: (id: string, name: string) => void;
};
export function Network({
  children,
  pendingCircles,
  onContact,
  community,
  contacts,
  known,
  preferences,
  refresh,
  notice,
  posts,
  transfers,
  profile,
  visitProfile,
  ...peer
}: NetworkProps) {
  const [panel, open] = useState<Panel>();
  const discovery = useDiscovery(refresh, notice);
  const sharing = useSeeding();
  const member = community?.members.includes(community.author);
  const status = discoveryLabel(discovery);
  const close = () => open(undefined);
  const connect = () => open("peer");
  const invite = () => open("invite");
  function discover() {
    if (discovery.state?.config.enabled && !discovery.unavailable) {
      close();
      void discovery.run("discover");
    } else if (discovery.state) open("discovery");
    else void discovery.load();
  }

  return (
    <div className="network-view">
      <div className="net-toolbar">
        <div className="net-title">
          <h2>Your network</h2>
          <span
            className="net-status"
            role="status"
            data-status={status}
            data-tip="Discovery connection"
          >
            {status}
          </span>
        </div>
        <div className="net-actions">
          <Button variant="secondary" onClick={connect}>
            <Cable />
            Connect peer
          </Button>
          {community && (
            <Button
              variant="primary"
              onClick={invite}
              aria-label={member ? "Invite friends" : "Join community"}
            >
              <UserPlus />
              {member ? "Invite friends" : "Join community"}
              {member && (
                <span className="net-invite-count" aria-hidden="true">
                  {community.available}
                </span>
              )}
            </Button>
          )}
        </div>
      </div>
      {discovery.error && panel !== "discovery" && (
        <p className="net-error" role="alert">
          <CircleAlert />
          {discovery.error}
        </p>
      )}
      {pendingCircles && <div className="panel net-services">{children}</div>}
      <div className="net-layout">
        <NetworkPeople
          discovery={discovery}
          contacts={contacts}
          known={known}
          select={open}
          discover={discover}
          invite={community ? invite : undefined}
        />
        <div className="net-side">
          <DiscoverySummary
            discovery={discovery}
            open={open}
            discover={discover}
            profile={profile}
          />
          <SharingSummary
            controls={sharing}
            open={open}
            transfers={transfers}
            preferences={preferences}
          />
          {community && <CommunitySummary community={community} open={open} />}
        </div>
      </div>
      <div className="panel net-services">
        {!pendingCircles && children}
        <TrackerCommunities configuredUrl={discovery.state?.config.url} />
      </div>
      {panel === "peer" && (
        <Sheet title="Direct connection" close={close}>
          <PeerConnection
            {...peer}
            contacts={contacts}
            posts={posts}
            paused={
              sharing.status && !sharing.serving
                ? sharing.enabled
                  ? sharing.status.paused_reason ?? "Sharing is paused."
                  : "Turn on Allow seeding in Network to share your posts."
                : undefined
            }
            onSynced={async () => {
              await Promise.all([refresh(), discovery.load()]);
            }}
          />
        </Sheet>
      )}
      {panel === "discovery" && discovery.state && (
        <Sheet title="Discovery settings" close={close}>
          <DiscoverySettings
            initial={discovery.state.config}
            discovery={discovery}
            close={close}
          />
        </Sheet>
      )}
      {panel === "sharing" && (
        <Sheet title="Sharing settings" close={close}>
          <div className="net-sharing-form">
            <SharingOptions controls={sharing} />
          </div>
        </Sheet>
      )}
      {community &&
        (panel === "invite" ||
          panel === "requests" ||
          panel === "community") && (
          <Sheet title="Invitations" close={close}>
            <CommunityPanel
              community={community}
              networkView
              initialSection={panel}
            />
          </Sheet>
        )}
      {typeof panel === "object" && (
        <Sheet title="Connection details" close={close}>
          <PersonDetails
            person={panel}
            profile={() => visitProfile(panel.id, panel.name)}
            onContact={
              onContact &&
              (() => {
                close();
                onContact(panel.id, panel.name);
              })
            }
            refresh={refresh}
            posts={() => posts(panel.id)}
            connect={connect}
            discover={discover}
          />
        </Sheet>
      )}
    </div>
  );
}
