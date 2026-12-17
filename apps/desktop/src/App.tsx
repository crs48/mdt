import { InterestPicks } from "./InterestPicks";
import { useInterestReading } from "./useInterestReading";
import { ProfilePage, type ProfileLocation } from "./ProfilePage";
import { useConnections, type Person } from "./connect";
import {
  ConnectProfile,
  ConnectSheet,
  ConnectionActivity,
  SendRoom,
  ShareViaContact,
} from "./ConnectPanel";
import { Network } from "./Network";
import { Questions, type Destination } from "./Questions";
import { QuestionFormats, questionCommands, useQuestionPosts } from "./QuestionPost";
import { WebsiteSettings } from "./Website";
import { AiBadge } from "./AiBadge";
import type { Place, Visit, Preview } from "./vibe-feed";
import { MorningEditor, explain, type Recipe, type Proposal } from "./Morning";
import { ActivityAlerts, useActivityAlerts } from "./ActivityAlerts";
import { Circles, circleAddress } from "./Circles";
import { readAudience } from "./audience";
import { Directory, TagActivity, useDirectory } from "./Directory";
import { Mark } from "./Mark";
import {
  ComposerEditor,
  requiresSource,
  DraftPreview,
  draftValue,
  restore,
  prepare,
} from "./ComposerEditor";
import type { LiveRoom } from "./live";
import { LivePanel } from "./LivePanel";
import { chosen, strip, type Choices } from "./display";
import { Gallery } from "./Media";
import { relation, quoteBody } from "./relations";
import {
  Activity,
  Reactions,
  countLabel,
  RichPost,
  QuotePreview,
  ShareOptions,
  useConversation,
  type Kind,
  type Tools,
} from "./Social";
import { motion, useReducedMotion, AnimatePresence } from "motion/react";
import {
  ArrowLeft,
  Bell,
  Settings,
  Copy,
  Paperclip,
  Rows3,
  AlignLeft,
  Bookmark,
  House,
  Compass,
  UsersRound,
  ArrowDownUp,
  LibraryBig,
  Clapperboard,
  UserRound,
  Plus,
  PanelRight,
  ArrowRight,
  FileText,
  Check,
  Reply,
  Search,
  RefreshCw,
  Keyboard,
  MessagesSquare,
  SquarePen,
} from "lucide-react";
import { modifier } from "./KeyTips";
import { parseSearch } from "./search";
import {
  Seal,
  Excerpt,
  Sheet,
  Conversation,
  shortcuts,
  timeLabel,
} from "./FeedTools";
import { Transfers } from "./Transfers";
import { useBackgroundPreferences, useReleasedPreviews } from "./Background";
import {
  lazy,
  Suspense,
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useMemo,
  useState,
} from "react";
import { convertFileSrc, invoke, isTauri } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import {
  Button,
  Field,
  FieldLabel,
  Input,
  Textarea,
  Separator,
  Tabs,
  TabsList,
  TabsTab,
  TabsPanel,
  SegmentedControl,
  SegmentedControlItem,
} from "./components/ui";
import { Notifications, useNotifications } from "./components/notifications";
import { ConnectedPlatforms } from "./ConnectedPlatforms";
import { Contacts } from "./Contacts";
import { CrosspostOptions, SocialDeliveries } from "./Crossposting";
import { PostContent, TextBudget } from "./PostContent";
import { PostActions } from "./PostActions";
import { QuickActions } from "./QuickActions";
import { SetupProgress, type OnboardingState } from "./Onboarding";
import {
  watchInvites,
  parseInvite,
  parseFollow,
  type Invitation,
} from "./invites";
const Join = lazy(() => import("./Join"));
const Clips = lazy(() => import("./clips/Clips"));
const Discover = lazy(() => import("./discover/Discover"));
const Vibe = lazy(() => import("./Vibe"));
import type { Attachment, Cursor, Post, Snapshot } from "./types";

function removeReference(text: string, a: Attachment) {
  return text.replace(
    new RegExp(String.raw`!?\[(?:\\.|[^\]\\\n])*\]\(media/${a.hash}\)`, "g"),
    "",
  );
}
type ThreadPart = {
  options?: Choices;
  key: string;
  text: string;
  files: Attachment[];
};
type View = Place["view"];
type IconName =
  | "discover"
  | "clips"
  | "search"
  | "refresh"
  | "keys"
  | "peek"
  | "edit"
  | "feed"
  | "network"
  | "transfers"
  | "library"
  | "profile"
  | "plus"
  | "arrow"
  | "file"
  | "check"
  | "reply";
const icons = {
  clips: Clapperboard,
  feed: House,
  discover: Compass,
  network: UsersRound,
  transfers: ArrowDownUp,
  library: LibraryBig,
  profile: UserRound,
  plus: Plus,
  arrow: ArrowRight,
  file: FileText,
  check: Check,
  reply: Reply,
  search: Search,
  refresh: RefreshCw,
  keys: Keyboard,
  peek: MessagesSquare,
  edit: SquarePen,
};
function Icon({ name }: { name: IconName }) {
  const Glyph = icons[name];
  return <Glyph size={16} strokeWidth={1.65} aria-hidden />;
}
const short = (s: string) => `${s.slice(0, 8)}…${s.slice(-4)}`;
const size = (n: number) =>
  n < 1024
    ? `${n} B`
    : n < 1024 * 1024
      ? `${Math.max(1, Math.round(n / 1024))} KB`
      : `${(n / 1024 / 1024).toFixed(1)} MB`;

export function App({
  onboarding,
  onSetup,
}: {
  onboarding?: OnboardingState;
  onSetup: () => void;
}) {
  const [inCall, setInCall] = useState("");
  const [view, setView] = useState<View>("feed");
  const [data, setData] = useState<Snapshot>();
  useEffect(() => {
    if (data?.discover_pilot) setView("discover");
  }, [data?.discover_pilot]);
  const [profilePath, setProfilePath] = useState<ProfileLocation[]>([]);
  const profileOrigin = useRef<View>("feed");
  const currentProfile = profilePath.at(-1);
  const [live, setLive] = useState<LiveRoom>();
  const [questionVersion, updateQuestions] = useState(0);
  const [questions, showQuestions] = useState<Destination>();
  useEffect(() => () => live?.stop(), [live]);
  const [body, setBody] = useState("");
  const [options, configure] = useState<Choices>({});
  function editBody(text: string) {
    setBody(text);
    if (!text.trim() && options.ai) configure({ ...options, ai: undefined });
  }
  const draftText = draftValue(body, options);
  const [copyState, setCopyState] = useState("");

  async function copyText() {
    const text = document.querySelector<HTMLElement>(
      ".composer .preview .markdown",
    )?.innerText;
    if (!text) {
      setCopyState("Preview loading…");
      return;
    }
    try {
      await navigator.clipboard.writeText(text);
      setCopyState("Copied");
    } catch {
      setCopyState("Select text to copy");
    }
  }

  const [preview, setPreview] = useState(false);
  useEffect(() => {
    setCopyState("");
  }, [body, preview]);
  const [composing, setComposing] = useState(false);
  const [savedDraft, setSavedDraft] = useState("");
  const [failedDraft, setFailedDraft] = useState<string | null>(null);
  const [attachments, setAttachments] = useState<Attachment[]>([]);
  const [attachTarget, setAttachTarget] = useState<{ index?: number }>();
  const [parts, setParts] = useState<ThreadPart[]>([]);
  const [localFiles, setLocalFiles] = useState<Record<string, string>>({});
  const [circleId, setCircleId] = useState("");
  const [replyTo, setReplyTo] = useState<string | null>(null);
  const [morningSelected, setMorning] = useState(false);
  const [proposal, setProposal] = useState<Proposal>();
  const [visit, setVisit] = useState<Visit>();
  const [clearSearch, clearLiveSearch] = useState<{ id: string }>();
  const [draftPreview, displayDraft] = useState<Preview>();
  const [liveError, showLiveError] = useState("");
  const [compareSaved, compare] = useState(false);
  const [chatDocked, setChatDocked] = useState(false);
  const [appliedDraft, setAppliedDraft] = useState<Proposal>();
  const [providerRevision, updateProvider] = useState(0);
  const [chatRequest, openChat] = useState<{
    chooseModel?: boolean;
    morning: boolean;
    writing?: { target: string | null; thread: Post[]; draft: string };
  }>();
  const [following, setFollowing] = useState(false);
  const [explore, setExplore] = useState(false);
  const community = onboarding?.community;
  const membership = community?.members.join(",");
  const homeLabel = community
    ? community.root
      ? "Community"
      : "My posts"
    : "All posts";
  const [busy, setBusy] = useState(false);
  const [destinations, setDestinations] = useState<string[]>([]);
  const [lastCrosspost, setLastCrosspost] = useState<string>();
  const [validated, setValidated] = useState<string>("");
  const projectionKey = useMemo(
    () => JSON.stringify([body, attachments, destinations]),
    [body, attachments, destinations],
  );
  const crosspostValid =
    destinations.length === 0 || validated === projectionKey;
  const setCrosspostValid = useCallback(
    (ok: boolean) => setValidated(ok ? projectionKey : ""),
    [projectionKey],
  );
  const pendingAction = useRef(false);
  const snapshotRequest = useRef(0);
  const [person, setPerson] = useState("");
  const [tag, setTag] = useState("");
  const morning = morningSelected && !person && !tag;
  const scope = JSON.stringify([
    following,
    person,
    tag,
    morning,
    explore,
    membership,
  ]);
  const currentFilter = useRef(scope);
  useLayoutEffect(() => {
    currentFilter.current = scope;
  }, [scope]);
  const scrollPositions = useRef<Partial<Record<View, number>>>({});
  const publishRequest = useRef({ content: "", key: "" });
  const { toaster, setNotice, setError } = useNotifications();
  const preferences = useBackgroundPreferences(setError);
  const released = useReleasedPreviews(
    view === "feed" && !!preferences.saved?.release_previews,
  );
  const [ticket, setTicket] = useState("");
  const [peer, setPeer] = useState("");
  const [name, setName] = useState("");
  const initialized = useRef(false);
  const draftTimer = useRef<ReturnType<typeof setTimeout> | undefined>(
    undefined,
  );
  const draftQueue = useRef<Promise<unknown>>(Promise.resolve());
  const composer = useRef<HTMLElement>(null);
  function focusWriting() {
    requestAnimationFrame(() =>
      composer.current
        ?.querySelector<HTMLElement>(".rich-editor :is(.bn-editor,textarea)")
        ?.focus({ preventScroll: true }),
    );
  }
  const editor = useRef<HTMLTextAreaElement>(null);
  const quoteId = replyTo?.startsWith("quote:") ? replyTo.slice(6) : null;
  const parent = quoteId ? null : replyTo;
  const signedBody = quoteId ? quoteBody(quoteId, body) : body;
  const bytes = new TextEncoder().encode(signedBody).length;
  const articleMode = body.startsWith("# ");
  const [composeError, setComposeError] = useState("");
  const [notificationSettings, setNotificationSettings] = useState(false);
  const [activity, setActivity] = useState(false);
  const desktop = isTauri() && data?.mobile === false;
  const alerts = useActivityAlerts(desktop, activity, setActivity);
  const connections = useConnections(
    desktop ? data?.author : undefined,
    activity,
  );
  const [calling, setCalling] = useState<Person>();
  const [writingWith, setWritingWith] = useState<Person>();
  const updates = alerts.unread || connections.unread;
  const [help, setHelp] = useState(false);
  const [searching, setSearching] = useState(false);
  const [query, setQuery] = useState("");

  const [selected, select] = useState("");
  const [peek, setPeek] = useState<Post>();
  const [trail, setTrail] = useState<Post[]>([]);
  function drillInto(next: Post) {
    if (composing) {
      if (busy || live) return;
      closeComposer();
    }
    if (peek && peek.id !== next.id)
      setTrail((previous) => [...previous.slice(-23), peek]);
    setPeek(next);
  }
  function backToThread() {
    setPeek(trail.at(-1));
    setTrail((previous) => previous.slice(0, -1));
  }
  const searchInput = useRef<HTMLInputElement>(null);
  const posts = data?.feed.posts ?? [];
  const [feedUpdate, setFeedUpdate] = useState("");
  const ranking = useMemo(
    () => new Map(data?.morning?.entries.map((e) => [e.id, e])),
    [data?.morning],
  );
  const [savedOnly, setSavedOnly] = useState(false);
  const [bookmarks, setBookmarks] = useState<string[]>([]);
  useEffect(() => {
    if (!data?.author) return;
    try {
      const ids: unknown = JSON.parse(
        localStorage.getItem("saved:" + data.author) || "[]",
      );
      if (Array.isArray(ids))
        setBookmarks(ids.filter((id) => typeof id === "string"));
    } catch {
      setError("Could not read saved posts on this device.");
    }
  }, [data?.author, setError]);
  function bookmark(id: string) {
    if (!data) return;
    const ids = bookmarks.includes(id)
      ? bookmarks.filter((x) => x !== id)
      : [id, ...bookmarks];
    try {
      localStorage.setItem("saved:" + data.author, JSON.stringify(ids));
      setBookmarks(ids);
    } catch {
      setError("Could not save this bookmark on your device.");
    }
  }
  const term = searching ? query.trim().toLowerCase() : "";
  const criteria = useMemo(() => parseSearch(term), [term]);
  const filtered = useMemo(
    () =>
      posts.filter(
        (p) =>
          (!savedOnly || bookmarks.includes(p.id)) &&
          (!person || p.metadata.author === person) &&
          criteria.matches(p),
      ),
    [posts, person, criteria, savedOnly, bookmarks],
  );
  const lens = view === "feed" ? visit?.location : undefined;
  const draft = lens?.draft;
  const showingDraft = draft && !compareSaved && draftPreview;
  const movements = useMemo(() => {
    if (!showingDraft) return new Map<string, string>();
    const before = new Map(showingDraft[0].current.map((e, i) => [e.id, i]));
    return new Map(
      showingDraft[0].proposed.map((e, i) => {
        const was = before.get(e.id);
        const change =
          was === undefined
            ? "New"
            : was > i
              ? "↑ " + (was - i)
              : was < i
                ? "↓ " + (i - was)
                : "";
        return [
          e.id,
          [change, e.reasons.join(" · ")].filter(Boolean).join("  ·  "),
        ];
      }),
    );
  }, [showingDraft]);
  const liveQuery = lens?.search || "";
  const visible = useMemo(() => {
    const source = showingDraft ? showingDraft[1] : filtered;
    if (!liveQuery) return source;
    const search = parseSearch(liveQuery.toLowerCase());
    return source.filter(search.matches);
  }, [filtered, showingDraft, liveQuery]);
  const target = visible.find((p) => p.id === selected) ?? visible[0];
  const [wide, setWide] = useState(
    () => matchMedia("(min-width: 1100px)").matches,
  );
  useEffect(() => {
    const screen = matchMedia("(min-width: 1100px)");
    const update = () => setWide(screen.matches);
    screen.addEventListener("change", update);
    return () => screen.removeEventListener("change", update);
  }, []);
  const [showReader, setShowReader] = useState(() => {
    try {
      return localStorage.getItem("mdt-reader") === "on";
    } catch {
      return false;
    }
  });
  const split = wide && showReader && view === "feed" && !chatDocked;
  const [source, setSource] = useState<Post>();
  const [readerThread, setReaderThread] = useState<Post>();
  const inlineReader = !!(
    split &&
    composing &&
    parent &&
    readerThread &&
    !peek
  );
  const reading = split ? (inlineReader ? readerThread : target) : undefined;
  const thread =
    peek ?? (composing && parent && !inlineReader ? source : undefined);
  useInterestReading(
    data?.author,
    !composing && !questions && !help && !activity && !searching &&
      (view === "feed" || view === "profile")
      ? (peek ?? reading)?.id
      : undefined,
  );
  function capture(): Place {
    return {
      view,
      following,
      explore,
      morning,
      savedOnly,
      person,
      tag,
      query,
      searching,
      selected: peek?.id || selected,
      y: window.scrollY,
      reader: showReader,
    };
  }
  const restorePosition = useRef<number | undefined>(undefined);
  function showVisit(next: Visit, restore = false) {
    const origin = next.location.origin;
    const changed = next.location.search || next.location.draft;
    if (
      restore ||
      next.id !== visit?.id ||
      next.location.search !== visit?.location.search ||
      draft !== next.location.draft
    ) {
      setFollowing(origin.following);
      setExplore(!!origin.explore);
      setMorning(origin.morning);
      setPerson(origin.person);
      setTag(origin.tag);
      setSavedOnly(origin.savedOnly);
      setQuery(origin.query);
      setSearching(origin.searching);
      select(origin.selected);
      setShowReader(origin.reader);
      setView(restore || !changed ? origin.view : "feed");
      restorePosition.current = restore || !changed ? origin.y : 0;
    }
    if (restore || next.id !== visit?.id || draft !== next.location.draft) {
      displayDraft(undefined);
      showLiveError("");
      compare(false);
    }
    setVisit(restore ? undefined : next);
  }
  useLayoutEffect(() => {
    if (restorePosition.current !== undefined) {
      window.scrollTo({ top: restorePosition.current, behavior: "instant" });
      restorePosition.current = undefined;
    }
  }, [view, visit]);
  useEffect(() => {
    if (!draft) return;
    let active = true,
      pending = false;
    const update = async () => {
      if (pending || document.hidden) return;
      pending = true;
      try {
        const result = await invoke<Preview>("morning_preview", {
          base: draft.base.revision,
          plan: draft.plan,
        });
        if (active) {
          displayDraft(result);
          showLiveError("");
        }
      } catch (e) {
        if (active) {
          displayDraft(undefined);
          showLiveError(String(e));
        }
      } finally {
        pending = false;
      }
    };
    void update();
    const timer = setInterval(update, 5000);
    return () => {
      active = false;
      clearInterval(timer);
    };
  }, [draft, data]);
  function toggleReader() {
    const index = readerIndex();
    const id = (reading ?? visible[index] ?? target)?.id;
    if (id) select(id);
    setShowReader(!showReader);
    try {
      localStorage.setItem("mdt-reader", showReader ? "off" : "on");
    } catch {}
    requestAnimationFrame(() => {
      const row = rowAt(visible.findIndex((p) => p.id === id));
      row?.scrollIntoView({ block: "nearest" });
      if (!searching) row?.focus({ preventScroll: true });
    });
  }
  const social = useConversation(data?.feed.posts, thread ?? reading, setError);
  const {
    rows: threadPosts,
    index: postIndex,
    setSession: setSessionPosts,
  } = social;
  const replyAudience =
    parent && source ? readAudience(source.body)?.id : undefined;
  const targetCircle = replyTo ? "" : circleId;
  const targeted = !!(targetCircle || replyAudience);
  function audienceName(id: string) {
    const joined = data?.circles?.filter((c) => !c.pending && c.id === id);
    return joined?.length === 1 ? circleAddress(joined[0]) : id;
  }

  function react(p: Post, kind: Kind) {
    void social.react(p, kind, (added, removed) => {
      setData((current) =>
        current
          ? {
              ...current,
              feed: {
                ...current.feed,
                posts: [
                  ...(current.morning ? [] : added),
                  ...current.feed.posts.filter((item) => !removed.has(item.id)),
                ],
              },
            }
          : current,
      );
      if (peek && removed.has(peek.id)) closePeek();
      if (!added.length && !removed.size) return;
      setNotice(
        added.length
          ? kind === "bookmark"
            ? "Bookmarked publicly on MDT"
            : kind === "like"
              ? "Liked publicly on MDT"
              : "Reposted to MDT"
          : kind === "bookmark"
            ? "Public bookmark withdrawn"
            : kind === "like"
              ? "Like withdrawn"
              : "Repost withdrawn",
      );
    });
  }
  const motionOff = useReducedMotion();
  const [compact, setCompact] = useState(() => {
    try {
      return localStorage.getItem("density") === "compact";
    } catch {
      return false;
    }
  });
  function toggleDensity() {
    const next = !compact;
    const index = readerIndex();
    const y = rowAt(index)?.getBoundingClientRect().top;
    setCompact(next);
    try {
      localStorage.setItem("density", next ? "compact" : "comfortable");
    } catch {}
    requestAnimationFrame(() => {
      const row = rowAt(index);
      if (row && y !== undefined)
        window.scrollBy(0, row.getBoundingClientRect().top - y);
    });
  }
  const replyCounts = useMemo(() => {
    const counts = new Map<string, number>();
    for (const {
      metadata: { reply_to },
    } of threadPosts)
      if (reply_to) counts.set(reply_to, (counts.get(reply_to) ?? 0) + 1);
    for (const [id, stats] of Object.entries(social.counts))
      if (stats.replies) counts.set(id, stats.replies);
    return counts;
  }, [threadPosts, social.counts]);
  const directory = useDirectory(data, setError);
  const { people } = directory;
  function rowAt(index: number) {
    return document.querySelectorAll<HTMLElement>(".feed>.post")[index];
  }
  function readerIndex() {
    const rows = document.querySelectorAll<HTMLElement>(".feed>.post");
    const active = visible.findIndex((p) => p.id === selected);
    const inFrame = (row: HTMLElement) => {
      const box = row.getBoundingClientRect();
      return box.bottom > 125 && box.top < innerHeight - 65;
    };
    return rows[active] && inFrame(rows[active])
      ? active
      : Array.from(rows).findIndex(inFrame);
  }
  function move(step: number, mode: "search" | "peek" | "read") {
    const i =
      mode === "read" && !split
        ? readerIndex()
        : visible.findIndex(
            (p) => p.id === (mode === "peek" ? peek?.id : target?.id),
          );
    const index = Math.min(
      visible.length - 1,
      Math.max(
        0,
        i +
          (mode === "read" && !split && visible[i]?.id !== selected ? 0 : step),
      ),
    );
    const item = visible[index];
    if (!item) return;
    select(item.id);
    if (mode === "peek") {
      setTrail([]);
      setPeek(item);
    }
    if (mode === "read") rowAt(index)?.focus({ preventScroll: true });
    rowAt(index)?.scrollIntoView({ block: "nearest" });
  }
  function closePeek() {
    setTrail([]);
    setPeek(undefined);
    const i = visible.findIndex((p) => p.id === selected);
    const dialog = document.querySelector("dialog.sheet");
    const restore = () => {
      if (searching) searchInput.current?.focus({ preventScroll: true });
      else if (i >= 0) rowAt(i)?.focus({ preventScroll: true });
    };
    if (dialog) dialog.addEventListener("close", restore, { once: true });
    else restore();
  }
  function home() {
    if (view !== "feed") {
      navigate("feed");
      return;
    }
    filter();
    setSavedOnly(false);
    setFollowing(false);
    setExplore(false);
    setMorning(false);
  }
  function filter(author = "", namespace = "") {
    setTag(namespace);
    navigate("feed");
    setQuery("");
    setSearching(false);
    setPerson(author);
    select("");
    window.scrollTo(0, 0);
  }
  const restoreFeed = useRef<Snapshot | null>(null);
  const origin = useRef({
    y: 0,
    id: "",
    person: "",
    tag: "",
    savedOnly: false,
    following: false,
    snapshot: null as Snapshot | null,
    focus: null as HTMLElement | null,
  });
  function exitSearch() {
    const start = origin.current;
    setSavedOnly(start.savedOnly);
    if (
      start.following !== following ||
      start.person !== person ||
      start.tag !== tag
    ) {
      restoreFeed.current = start.snapshot;
      if (start.snapshot) setData(start.snapshot);
      ++snapshotRequest.current;
      setFollowing(start.following);
    }
    setSearching(false);
    setQuery("");
    select(origin.current.id);
    setPerson(origin.current.person);
    setTag(start.tag);
    requestAnimationFrame(() => {
      const { focus, id, y } = origin.current;
      const row = Array.from(
        document.querySelectorAll<HTMLElement>(".feed>.post"),
      ).find((el) => el.dataset.post === id);
      const previous =
        focus?.isConnected && focus !== document.body ? focus : row;
      previous?.focus({ preventScroll: true });
      window.scrollTo(0, y);
    });
  }
  function byAuthor(author: string) {
    if (!searching) return filter(author);
    setPerson(author);
    select("");
    window.scrollTo(0, 0);
    searchInput.current?.focus();
  }
  function search() {
    if (!searching)
      origin.current = {
        y:
          view === "feed"
            ? window.scrollY
            : (scrollPositions.current.feed ?? 0),
        id: selected,
        person,
        tag,
        savedOnly,
        following,
        snapshot: data ?? null,
        focus: document.activeElement as HTMLElement,
      };
    if (view !== "feed") scrollPositions.current.feed = 0;
    navigate("feed");
    setSearching(true);
    window.scrollTo(0, 0);
    if (searching) searchInput.current?.focus();
  }
  // Keyboard commands may start a concurrent render after the dialog closes.
  // Focus the mounted field before paint, regardless of frame timing.
  useLayoutEffect(() => {
    if (searching && view === "feed") searchInput.current?.focus();
  }, [searching, view]);
  useEffect(() => {
    function key(e: KeyboardEvent) {
      if (
        invitation?.kind === "compose" ||
        e.defaultPrevented ||
        e.isComposing ||
        e.metaKey ||
        e.ctrlKey ||
        e.altKey ||
        directory.section ||
        connections.target ||
        activity ||
        notificationSettings ||
        social.share ||
        document.querySelector(
          "[role=menu],.quick-actions-dialog,.viewer[open]",
        ) ||
        composing ||
        help
      )
        return;
      const el = e.target as HTMLElement;
      if (
        el.isContentEditable ||
        el.closest("input,textarea,select,video,audio,[role=textbox]")
      )
        return;
      if (peek) {
        if (view === "feed" && (e.key === "j" || e.key === "k"))
          move(e.key === "j" ? 1 : -1, "peek");
        else if (e.key === "r") compose(peek.id);
        else if (e.key === "l" && peek && !e.repeat) react(peek, "like");
        else if (e.key === "q" && peek) compose("quote:" + peek.id);
        else if (e.key === " " && !el.closest("button,a,summary,video"))
          closePeek();
        else return;
        e.preventDefault();
        return;
      }
      if (view === "profile" && document.querySelector("dialog[open]")) return;
      if (view === "profile" && e.key === "Escape") profileBack();
      else if (e.key === "c") compose();
      else if (e.key === "v" && wide && view === "feed" && !e.repeat)
        toggleReader();
      else if (e.key === "d" && view === "feed") toggleDensity();
      else if (e.key === "/") search();
      else if (e.key === "?") setHelp(true);
      else if (
        view === "feed" &&
        e.key === "Escape" &&
        (searching || person || tag)
      )
        searching ? exitSearch() : filter();
      else if (view === "feed" && target) {
        const item = reading ?? visible[readerIndex()];
        if (e.key === "j" || e.key === "k")
          move(e.key === "j" ? 1 : -1, "read");
        else if (e.key === "b" && item) bookmark(item.id);
        else if (e.key === "r" && item) compose(item.id);
        else if (e.key === "l" && item && !e.repeat) react(item, "like");
        else if (e.key === "q" && item) compose("quote:" + item.id);
        else if (
          (e.key === " " || e.key === "Enter") &&
          item &&
          !el.closest("button,a,summary,video,[role=button]")
        ) {
          select(item.id);
          setPeek(item);
        } else return;
      } else return;
      e.preventDefault();
    }
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  });
  const canPublish =
    !busy &&
    !!data &&
    (targeted ? !!data.circle_identity : crosspostValid) &&
    !(targeted && (live || parts.length || quoteId)) &&
    (!!body.trim() || !!attachments.length) &&
    bytes <= 262144 &&
    parts.every(
      ({ text, files }) =>
        (!!text.trim() || files.length > 0) &&
        new TextEncoder().encode(text).length <= 262144,
    ) &&
    !(destinations.length && (quoteId || parts.length));

  const selections = useRef(new Map<string | null, [number, number]>());
  function rememberSelection() {
    const field = editor.current;
    if (field?.value)
      selections.current.set(replyTo, [
        field.selectionStart,
        field.selectionEnd,
      ]);
    else selections.current.delete(replyTo);
  }
  const [introduction, setIntroduction] =
    useState<ReturnType<typeof parseFollow>>();
  const [invitation, setInvitation] = useState<Invitation>();
  const receiveInvite = useRef<(link: string) => void>(() => {});
  const openInvite = useRef<(next: Invitation) => void>(() => {});
  openInvite.current = (next) => {
    if (invitation?.token === next.token && invitation.kind === next.kind) {
      if (next.kind === "call") navigate("clips");
      return;
    }
    if (inCall || invitation?.kind === "compose") {
      setError("Leave the current session before opening another invite.");
      return;
    }
    setInvitation(next);
    if (next.kind === "call") navigate("clips");
  };
  useEffect(() => {
    if (!desktop) return;
    let sequence = 0;
    const receive = async (raw: string) => {
      const id = ++sequence;
      try {
        const follow = parseFollow(raw);
        if (follow) {
          setIntroduction(follow);
          return;
        }
        const invite = parseInvite(raw);
        if (!invite) throw Error();
        // An incoming link must never select an arbitrary network destination.
        const { config } = await invoke<{ config: { url: string } }>(
          "network_request",
          { request: { method: "network_status" } },
        );
        if (id !== sequence) return;
        if (new URL(config.url).origin !== invite.origin) {
          setError(
            "This invitation uses a different tracker. Join in your browser or change your tracker in Network.",
          );
          return;
        }
        openInvite.current(invite);
      } catch {
        if (id === sequence)
          setError(
            "Could not verify this MDT invitation. Try joining in your browser.",
          );
      }
    };
    receiveInvite.current = receive;
    const stop = watchInvites(receive, () =>
      setError("Unable to open MDT invitations. Try joining in your browser."),
    );
    function paste(event: ClipboardEvent) {
      if (
        event.defaultPrevented ||
        !(event.target instanceof HTMLElement) ||
        event.target.closest(
          "input, textarea, [contenteditable], [role=textbox]",
        ) ||
        document.querySelector("dialog[open]") ||
        !document.querySelector(".clip-root:not([hidden]) .call-cover")
      )
        return;
      const raw = event.clipboardData?.getData("text/plain").trim();
      if (!raw || !parseInvite(raw)) return;
      event.preventDefault();
      void receive(raw);
    }
    window.addEventListener("paste", paste);
    return () => {
      window.removeEventListener("paste", paste);
      sequence++;
      stop();
    };
  }, [desktop, setError]);
  function startPrivate(peer: Person, kind: "call" | "write") {
    connections.show(undefined);
    setActivity(false);
    if (busy || inCall || invitation || composing || live) {
      setError("Finish your current session before inviting someone.");
      return;
    }
    const recipient = { author: peer.author, name: peer.name };
    if (kind === "call") {
      setCalling(recipient);
      navigate("clips");
      setNotice(
        "Preview your setup and create an invite for " + peer.name + ".",
      );
    } else if (targeted || parts.length || destinations.length) {
      setError("Finish the current draft before starting a shared one.");
    } else {
      setWritingWith(recipient);
      compose();
    }
  }
  function visitProfile(
    author: string,
    name?: string,
    tab?: ProfileLocation["tab"],
  ) {
    navigate("profile", { author, name, tab });
  }
  function profileBack() {
    if (profilePath.length < 2) navigate(profileOrigin.current);
    else {
      setProfilePath(profilePath.slice(0, -1));
      window.scrollTo(0, 0);
    }
  }
  function accountSettings() {
    if (data) visitProfile(data.author, data.name, "Account");
  }
  function navigate(next: View, location?: ProfileLocation) {
    if (next === "profile") {
      if (view !== "profile") profileOrigin.current = view;
      const dest = location ?? { author: data?.author ?? "" };
      const stack = location && view === "profile" ? profilePath.slice(-19) : [];
      setProfilePath([...stack, dest]);
      scrollPositions.current.profile = 0;
      if (view === "profile") {
        setTrail([]);
        window.scrollTo(0, 0);
      }
    }
    setVisit(undefined);
    if (composing) rememberSelection();
    if (next !== view) setTrail([]);
    if (view === "clips" && next !== "clips" && !inCall) setCalling(undefined);
    if (composing && !live) setWritingWith(undefined);
    if (composing && replyTo) switchDraft(null);
    setComposing(false);
    setPeek(undefined);
    if (next === view) return;
    scrollPositions.current[view] = window.scrollY;
    setView(next);
  }
  useLayoutEffect(() => {
    window.scrollTo({
      top: scrollPositions.current[view] ?? 0,
      behavior: "instant",
    });
  }, [view]);
  const drafts = useRef(
    new Map<
      string | null,
      {
        body: string;
        options: Choices;
        attachments: Attachment[];
        destinations: string[];
        parts: ThreadPart[];
      }
    >(),
  );
  function switchDraft(next: string | null, published = false) {
    if (!published && replyTo === next) return;
    if (
      published ||
      (!body && !attachments.length && !destinations.length && !parts.length)
    )
      drafts.current.delete(replyTo);
    else
      drafts.current.set(replyTo, {
        body,
        options,
        attachments,
        destinations,
        parts,
      });
    const draft = drafts.current.get(next);
    setBody(draft?.body ?? "");
    configure(draft?.options ?? {});
    setParts(draft?.parts ?? []);
    setAttachments(draft?.attachments ?? []);
    setDestinations(draft?.destinations ?? []);
    setValidated("");
    setReplyTo(next);
  }
  const replyOrigin = useRef<Post | undefined>(undefined);
  function replyWithAI(post: Post) {
    if (pendingAction.current || !data || composing) return;
    compose(post.id);
    askVibe(post, post.id, drafts.current.get(post.id)?.body ?? "");
  }
  function askVibe(origin = source, target = replyTo, draft = body) {
    const thread: Post[] = [];
    let post = origin;
    while (post && thread.length < 8 && !thread.includes(post)) {
      thread.unshift(post);
      post = post.metadata.reply_to
        ? postIndex.get(post.metadata.reply_to)
        : undefined;
    }
    openChat({
      morning: false,
      writing: { target, thread, draft },
    });
  }
  function closeComposer() {
    if (busy) return;
    if (!live) setWritingWith(undefined);
    rememberSelection();
    setComposing(false);
    if (replyTo) {
      switchDraft(null);
      setPeek(replyOrigin.current);
    }
  }
  function compose(reply: string | null = null, fromReader = false) {
    if (pendingAction.current || !data || composing) return;
    replyOrigin.current = peek;
    setReaderThread(
      !peek && reading && (fromReader || reading.id === reply)
        ? reading
        : undefined,
    );
    const sourceId = reply?.replace(/^quote:/, "");
    setSource(
      sourceId
        ? sourceId === peek?.id
          ? peek
          : postIndex.get(sourceId)
        : undefined,
    );
    switchDraft(reply);
    if (!reply && tag && !body && !attachments.length) setBody("#" + tag + " ");
    navigate("feed");
    setComposeError("");
    setComposing(true);
    if (reply && !reply.startsWith("quote:") && peek) setPeek(peek);
    setPreview(false);
  }
  useLayoutEffect(() => {
    const field = editor.current;
    if (composing && parent) {
      const reveal = () =>
        composer.current?.scrollIntoView({ block: "nearest" });
      reveal();
      requestAnimationFrame(reveal);
    }
    if (!composing || !field) return;
    const end = field.value.length;
    const [start, finish] = selections.current.get(replyTo) ?? [end, end];
    field.focus({ preventScroll: true });
    field.setSelectionRange(start, finish);
  }, [composing, replyTo, inlineReader]);
  const mediaUrls = useMemo(
    () =>
      Object.fromEntries(
        Object.entries(localFiles).map(([hash, path]) => [
          hash,
          path ? convertFileSrc(path) : "download-only",
        ]),
      ),
    [localFiles],
  );

  const postMedia = useMemo(
    () => ({ ...social.context.media, ...data?.media }),
    [social.context.media, data?.media],
  );
  const questionTools = useQuestionPosts(
    data,
    (destination) => {
      if (!destination.person) return showQuestions(destination);
      visitProfile(
        destination.person,
        undefined,
        destination.section === "asked" ? "Questions" : "Answers",
      );
    },
    [...postIndex.values()],
  );
  const tools: Tools = {
    questionTools,
    profile: visitProfile,
    groupName: audienceName,
    counts: social.counts,
    saved: bookmarks,
    bookmark,
    index: postIndex,
    open: drillInto,
    share: social.setShare,
    me: data?.author,
    talk: desktop ? connections.talk : undefined,
    like: (p) => react(p, "like"),
    busy: busy || social.busy,
    media: postMedia,
    save: (id, a) => void action(() => saveMedia(id, a)),
  };
  const refresh = useCallback(
    async (cursor: Cursor | null = null) => {
      // An earlier crosspost may finish after the user switches feed filters.
      if (scope !== currentFilter.current) return;
      const request = ++snapshotRequest.current;
      const next = await invoke<Snapshot>("snapshot", {
        cursor,
        morning,
        community:
          membership !== undefined &&
          !explore &&
          !person &&
          !tag &&
          !following &&
          !morning,
        following,
        author: person || null,
        tag: tag || null,
      });
      if (
        request !== snapshotRequest.current ||
        scope !== currentFilter.current
      )
        return;
      setData((current) =>
        cursor && current
          ? {
              ...next,
              media: { ...current.media, ...next.media },
              morning: next.morning
                ? {
                    ...next.morning,
                    first: current.morning?.first ?? next.morning.first,
                    entries: [
                      ...(current.morning?.entries ?? []),
                      ...next.morning.entries,
                    ],
                  }
                : null,
              feed: {
                ...next.feed,
                posts: [
                  ...new Map(
                    [...current.feed.posts, ...next.feed.posts].map((post) => [
                      post.id,
                      post,
                    ]),
                  ).values(),
                ],
              },
            }
          : next,
      );
      if (!cursor) {
        setSessionPosts([]);
        setFeedUpdate("");
      }
      if (!initialized.current) {
        const [text, opts] = restore(next.draft);
        if (next.draft) {
          try {
            const saved = JSON.parse(
              localStorage.getItem("mdt-draft-audience-" + next.author) || "{}",
            );
            if (typeof saved.circleId === "string") setCircleId(saved.circleId);
          } catch {}
        }
        setBody(text);
        configure(opts);
        setSavedDraft(text);
        setName(next.name);
        initialized.current = true;
      }
    },
    [following, scope, person, tag, morning, explore, membership],
  );
  useEffect(() => {
    if (restoreFeed.current) {
      setData(restoreFeed.current);
      restoreFeed.current = null;
      return;
    }
    if (isTauri()) void refresh().catch((e) => setError(String(e)));
    else
      setError(
        "Open the native MDT app with pnpm desktop to use your local identity and peer network.",
      );
  }, [refresh, setError]);
  // Onboarding already polls the native discovery worker even when Network
  // is closed. A transfer can commit posts before timing out on proofs or
  // media, in which case the worker never gets the final download counts.
  const network = onboarding?.network;
  const lastCheck = useRef(network?.busy ? undefined : network?.progress.checked_at);
  useEffect(() => {
    // Network polls independently. A check can finish between its last poll
    // and the reader returning Home, so leave it pending for the feed.
    if (!network || network.busy || view === "network") return;
    const { checked_at, received, media_received, matched, sync_pending } =
      network.progress;
    const changed = received || media_received || matched;
    const previous = lastCheck.current;
    lastCheck.current = checked_at;
    if (
      !checked_at ||
      previous === checked_at ||
      (!changed && !sync_pending) ||
      morning
    )
      return;
    // Keep loaded pages and the user's reading position intact.
    if (
      posts.length > 50 ||
      (view === "feed" && (window.scrollY > 0 || searching || busy))
    ) {
      setFeedUpdate((current) =>
        changed ? "Feed updated" : current || "Reload feed",
      );
      return;
    }
    void refresh().catch((e) => setError(String(e)));
  }, [network, view, morning, posts.length, searching, busy, refresh, setError]);
  useEffect(() => {
    if (!initialized.current || replyTo) return;
    draftTimer.current = setTimeout(() => {
      draftQueue.current = draftQueue.current
        .catch(() => undefined)
        .then(async () => {
          await invoke("save_setting", { key: "draft", value: draftText });
          setSavedDraft(body);
          setFailedDraft(null);
        });
      void draftQueue.current.catch((e) => {
        setFailedDraft(body);
        setError(`Could not save draft: ${e}`);
      });
    }, 350);
    return () => clearTimeout(draftTimer.current);
  }, [body, draftText, replyTo, setError]);

  useEffect(() => {
    if (!morning || !data?.morning || view !== "feed") return;
    const edition = data.morning;
    let active = true;
    let pending = false;
    const poll = async () => {
      if (pending || document.hidden) return;
      pending = true;
      try {
        const removed = new Set<string>();
        const posts = data.feed.posts;
        for (let i = 0; i < Math.max(posts.length, 1); i += 1000) {
          const status = await invoke<{
            generation: string;
            removed: string[];
            first: string[];
          }>("morning_status", {
            ids: posts.slice(i, i + 1000).map((p) => p.id),
          });
          if (!active) return;
          status.removed.forEach((id) => removed.add(id));
          if (status.generation !== edition.generation) {
            const first = edition.first;
            const count = status.first.filter(
              (id) => !first.includes(id),
            ).length;
            setFeedUpdate(
              count
                ? count + " new in first group"
                : JSON.stringify(status.first) !== JSON.stringify(first)
                  ? "Feed updated"
                  : "",
            );
          }
        }
        if (removed.size) {
          setData((current) =>
            current?.morning === edition
              ? {
                  ...current,
                  feed: {
                    ...current.feed,
                    posts: current.feed.posts.filter((p) => !removed.has(p.id)),
                  },
                }
              : current,
          );
          setPeek((p) => (p && removed.has(p.id) ? undefined : p));
          setTrail((previous) => previous.filter((p) => !removed.has(p.id)));
        }
      } catch {
        if (active) setFeedUpdate("Refresh to retry");
      } finally {
        pending = false;
      }
    };
    void poll();
    const interval = window.setInterval(poll, 5000);
    window.addEventListener("focus", poll);
    return () => {
      active = false;
      clearInterval(interval);
      window.removeEventListener("focus", poll);
    };
  }, [morning, data, view]);

  async function refreshWithSync() {
    await refresh();
    if (!morning && !following && !explore) return;
    const status = await invoke<{
      busy: boolean;
      config: { enabled: boolean; sync_connections: boolean };
    }>("network_request", { request: { method: "network_status" } });
    if (
      status.config.enabled &&
      status.config.sync_connections &&
      !status.busy
    ) {
      const result = await invoke<{ status: string; detail: string }>(
        "network_request",
        { request: { method: "discover" } },
      );
      if (result.status === "needs_attention") setError(result.detail);
      await refresh();
    }
  }

  function appliedMorning() {
    setVisit(undefined);
    setAppliedDraft(proposal);
    setProposal(undefined);
    filter();
    setSavedOnly(false);
    setMorning(true);
    setFollowing(false);
    if (morning) void refresh().catch((e) => setError(String(e)));
  }

  const knownCircles = useRef("");
  knownCircles.current = JSON.stringify(data?.circles ?? []);
  useEffect(() => {
    if (!isTauri()) return;
    let cancelled = false;
    const poll = async () => {
      if (document.hidden) return;
      const circles = await invoke<Snapshot["circles"]>("network_request", {
        request: { method: "circles" },
      });
      if (!cancelled && JSON.stringify(circles) !== knownCircles.current)
        await refresh();
    };
    const update = () => {
      void poll().catch(() => {});
    };
    const timer = window.setInterval(update, 15000);
    window.addEventListener("focus", update);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
      window.removeEventListener("focus", update);
    };
  }, [refresh]);
  useEffect(() => {
    if (data?.author)
      localStorage.setItem(
        "mdt-draft-audience-" + data.author,
        JSON.stringify({ circleId }),
      );
  }, [data?.author, circleId]);
  async function action(task: () => Promise<void>) {
    if (pendingAction.current) return;
    pendingAction.current = true;
    setComposeError("");
    setBusy(true);
    setError("");
    setNotice("");
    try {
      await task();
    } catch (e) {
      if (composing) setComposeError(String(e));
      else setError(String(e));
      if (task === publish) focusWriting();
    } finally {
      pendingAction.current = false;
      setBusy(false);
    }
  }
  async function publish() {
    clearTimeout(draftTimer.current);
    const root = drafts.current.get(null);
    const standalone = replyTo
      ? draftValue(root?.body ?? "", root?.options ?? {})
      : draftText;
    // Flush the latest text so a fast, failed publish still leaves a saved draft.
    draftQueue.current = draftQueue.current
      .catch(() => undefined)
      .then(async () => {
        await invoke("save_setting", { key: "draft", value: standalone });
        setSavedDraft(standalone);
        setFailedDraft(null);
      });
    // The publish command can still save the signed file if draft saving fails.
    await draftQueue.current.catch(() => setFailedDraft(body));
    const credits = await live?.freeze(body);
    const [formatted, ...thread] = await Promise.all([
      prepare(body, options, credits),
      ...parts.map((p) => prepare(p.text, p.options)),
    ]);
    const ready = quoteId ? quoteBody(quoteId, formatted) : formatted;
    const content = JSON.stringify({
      ready,
      ai: options.ai,
      parts,
      replyTo,
      attachments,
      destinations: targeted ? [] : destinations,
      circleId: targetCircle || null,
    });
    if (publishRequest.current.content !== content)
      publishRequest.current = { content, key: crypto.randomUUID() };
    const chain =
      live || parts.length || quoteId
        ? await invoke<Post[]>("publish_chain", {
            ai: options.ai,
            parts: [ready, ...thread],
            parent,
            attachments: [attachments, ...parts.map((p) => p.files)],
            idempotencyKey: publishRequest.current.key,
          })
        : null;
    const result = chain
      ? { post: chain[0], unresolved_mentions: [] }
      : await invoke<{
          post: Post;
          unresolved_mentions: string[];
        }>("publish", {
          body: ready,
          ai: options.ai,
          replyTo,
          attachments,
          destinations: targeted ? [] : destinations,
          circleId: targetCircle || null,
          idempotencyKey: publishRequest.current.key,
        });
    if (live) {
      void live
        .published(result.post.id)
        .catch(() =>
          setError(
            "Post saved. The relay could not confirm publication to guests.",
          ),
        );
      setLive(undefined);
      setWritingWith(undefined);
    }
    publishRequest.current = { content: "", key: "" };
    setLastCrosspost(
      !targeted && destinations.length ? result.post.id : undefined,
    );
    selections.current.delete(replyTo);
    if (!replyTo) setCircleId("");
    switchDraft(null, true);
    setPreview(false);
    setComposing(false);
    setSavedDraft("");
    ++snapshotRequest.current;
    setTrail([]);
    const published = chain ? [...chain].reverse() : [result.post];
    const publishedMedia = Object.fromEntries(
      published.flatMap((post) =>
        post.metadata.attachments.map((file) => [
          post.id + "/" + file.hash,
          "post:" + post.id,
        ]),
      ),
    );
    if (Object.keys(publishedMedia).length)
      setData(
        (current) =>
          current && {
            ...current,
            media: { ...current.media, ...publishedMedia },
          },
      );
    setSessionPosts((previous) => [...published, ...previous]);
    if (parent) {
      if (!inlineReader)
        setPeek(
          parts.length
            ? result.post
            : (replyOrigin.current ?? source ?? postIndex.get(parent)),
        );
    } else if (morning) setPeek(result.post);
    else {
      setData((current) =>
        current
          ? {
              ...current,
              feed: {
                ...current.feed,
                posts: [
                  ...published,
                  ...current.feed.posts.filter(
                    (p) => !published.some((newPost) => p.id === newPost.id),
                  ),
                ],
              },
            }
          : current,
      );
      if (following || parts.length || quoteId) setPeek(result.post);
    }
    setNotice(
      result.unresolved_mentions.length
        ? `Published locally. These Bluesky handles could not be verified and remain plain text: ${result.unresolved_mentions.join(", ")}.`
        : "Posted to MDT. Saved on this device and ready to share.",
    );
    if (!targeted && destinations.length)
      void invoke<Array<{ status: string }>>("deliver_post", {
        id: result.post.id,
      })
        .then((deliveries) => {
          setNotice(
            deliveries.every((value) => value.status === "sent")
              ? "Published to your selected platforms."
              : "Your MDT post is saved. Check Crossposts below for each delivery result.",
          );
        })
        .catch((error) =>
          setError(`MDT post saved. Crossposting needs attention: ${error}`),
        );
    // Start serving without making local publication depend on connectivity.
    void invoke<string>("peer_ticket")
      .then(setTicket)
      .catch((e) => setError(`Post saved; peer networking unavailable: ${e}`));
  }
  function updatePart(i: number, patch: Partial<ThreadPart>) {
    setParts((current) =>
      current.map((p, n) => (i === n ? { ...p, ...patch } : p)),
    );
  }
  async function attachFiles(stripMetadata: boolean) {
    if (!attachTarget) return;
    const { index } = attachTarget;
    setAttachTarget(undefined);
    const existing = index === undefined ? attachments : parts[index].files;
    const selected = await open({
      fileAccessMode: "copy",
      multiple: true,
      directory: false,
      title: stripMetadata
        ? "Choose JPEG, PNG, WebP or MP4 files"
        : "Attach images, videos, or files",
    });
    if (!selected) return;
    const paths = Array.isArray(selected) ? selected : [selected];
    if (paths.length + existing.length > 32)
      throw new Error("Choose up to 32 files per post.");
    const added: Attachment[] = [];
    const urls: Record<string, string> = {};
    for (const path of paths) {
      const result = await invoke<{
        attachment: Attachment;
        path: string | null;
      }>("attach", { path, stripMetadata });
      added.push(result.attachment);
      urls[result.attachment.hash] = result.path ?? "";
    }
    const total = new Map([...existing, ...added].map((a) => [a.hash, a.size]));
    if ([...total.values()].reduce((a, b) => a + b, 0) > 100 * 1024 * 1024)
      throw Error("Attachments exceed 100 MiB");
    setLocalFiles((prev) => ({ ...prev, ...urls }));
    const files = [
      ...new Map([...existing, ...added].map((a) => [a.hash, a])).values(),
    ];
    if (index === undefined) setAttachments(files);
    else updatePart(index, { files });
  }
  async function exportPost(post: Post) {
    if (data?.mobile) {
      const result = await invoke<{ saved: boolean; missing_media: string[] }>(
        "mobile_export",
        { content: { kind: "post", id: post.id } },
      );
      if (result.saved)
        setNotice(
          result.missing_media.length
            ? `Bundle exported; ${result.missing_media.length} files are unavailable.`
            : "Exported signed post and media together.",
        );
      return;
    }
    const path = await save({
      defaultPath: `${post.id.slice(0, 12)}.md`,
      filters: [
        { name: "MDT Markdown", extensions: ["md", "mdt"] },
        { name: "MDT bundle", extensions: ["zip"] },
      ],
    });
    if (path) {
      const result = await invoke<{ missing_media: string[] }>("export_post", {
        id: post.id,
        path,
      });
      setNotice(
        result.missing_media.length
          ? `Exported signed post. ${result.missing_media.length} attachments are unavailable.`
          : "Exported signed post and media.",
      );
    }
  }
  async function saveMedia(id: string, attachment: Attachment) {
    if (data?.mobile) {
      const result = await invoke<{ saved: boolean }>("mobile_export", {
        content: {
          kind: "media",
          id,
          attachment,
        },
      });
      if (result.saved) setNotice("File saved.");
      return;
    }
    const path = await save({ defaultPath: attachment.name });
    if (path) {
      await invoke("export_media", { id, attachment, path });
      setNotice("File saved.");
    }
  }
  async function importPost() {
    const path = await open({
      fileAccessMode: "copy",
      filters: [
        { name: "MDT documents and bundles", extensions: ["md", "mdt", "zip"] },
      ],
    });
    if (typeof path === "string") {
      const result = await invoke<{ missing_media: string[] }>("import_post", {
        path,
      });
      await refresh();
      setNotice(
        result.missing_media.length
          ? `Signature verified. Imported locally; ${result.missing_media.length} attachments are unavailable.`
          : "Signature verified. Imported post and media into your local library.",
      );
    }
  }
  const tabs: { view: View; label: string; icon: IconName }[] = [
    { view: "feed", label: "Home", icon: "feed" },
    { view: "discover", label: "Discover", icon: "discover" },
    { view: "network", label: "Network", icon: "network" },
    { view: "transfers", label: "Transfers", icon: "transfers" },
    { view: "library", label: "Library", icon: "library" },
    {
      view: "clips",
      label: inCall ? "Clips · " + inCall : "Clips",
      icon: "clips",
    },
    { view: "profile", label: "Profile", icon: "profile" },
  ];

  const composePanel = composing ? (
    <section
      ref={composer}
      className="composer is-expanded"
      data-quote={!!quoteId || undefined}
      aria-label={
        parent ? "Write a reply" : quoteId ? "Write a quote" : "New post"
      }
      onKeyDown={(event) => {
        if (
          inlineReader &&
          event.key === "Escape" &&
          !event.defaultPrevented &&
          !event.nativeEvent.isComposing
        ) {
          event.preventDefault();
          closeComposer();
          return;
        }
        if (
          (event.metaKey || event.ctrlKey) &&
          !event.altKey &&
          !event.shiftKey &&
          event.key === "Enter" &&
          !event.nativeEvent.isComposing
        ) {
          event.preventDefault();
          if (canPublish) void action(publish);
        }
      }}
    >
      {parent && (
        <div className="reply-label">
          <Reply size={14} />
          Replying to <strong>{source?.metadata.name || short(parent)}</strong>
          <Button variant="ghost" disabled={busy} onClick={closeComposer}>
            Cancel reply
          </Button>
        </div>
      )}
      {!live &&
        !parts.length &&
        (circleId || data?.circles?.some((c) => !c.pending)) && (
          <>
            {!replyTo && (
              <select
                aria-label="Intended audience"
                disabled={busy}
                value={circleId}
                onChange={(e) => setCircleId(e.target.value)}
              >
                <option value="">Everyone</option>
                {data?.circles
                  ?.filter((c) => !c.pending)
                  .map((c) => (
                    <option key={c.owner + c.id} value={c.id}>
                      {circleAddress(c)}
                    </option>
                  ))}
              </select>
            )}
            {circleId &&
              !replyTo &&
              data?.circles
                ?.filter((c) => c.id === circleId && !c.pending)
                .map((c) => (
                  <details key={c.owner + c.id}>
                    <summary>
                      Who’s in this circle? ({c.members.length})
                    </summary>
                    <ul>
                      {c.members.map((m) => (
                        <li key={m.author} title={m.author}>
                          {m.name || short(m.author)}
                        </li>
                      ))}
                    </ul>
                  </details>
                ))}
          </>
        )}
      {live ? (
        <LivePanel
          live={live}
          invitation={
            desktop && (
              <SendRoom
                connections={connections}
                people={people}
                kind="write"
                initial={writingWith}
                link={live.link}
                expires={live.expires}
              />
            )
          }
          disabled={busy}
          close={() =>
            action(async () => {
              try {
                await live.close();
              } catch (e) {
                setError(
                  "The link may remain active until expiry. " + String(e),
                );
              } finally {
                live.stop();
                setLive(undefined);
                setWritingWith(undefined);
              }
            })
          }
        />
      ) : null}
      <Tabs
        value={preview ? "preview" : "write"}
        onValueChange={(value) => {
          setPreview(value === "preview");
          if (value === "write") focusWriting();
        }}
      >
        <div className="editor-tabs">
          {!preview && <AiBadge ai={options.ai} />}
          <TabsList aria-label="Post editor">
            <TabsTab value="write">Write</TabsTab>
            <TabsTab value="preview">Preview</TabsTab>
          </TabsList>
          {!live && !preview && (
            <Button variant="ghost" disabled={busy} onClick={() => askVibe()}>
              <MessagesSquare size={14} />
              Ask Vibe
            </Button>
          )}
          {preview && body.trim() && (
            <Button className="copy-text" variant="ghost" onClick={copyText}>
              {copyState === "Copied" ? <Check /> : <Copy />}
              {copyState || "Copy plain text"}
            </Button>
          )}
          {!live && !body && !replyTo && !preview && (
            <Button
              variant="ghost"
              disabled={busy}
              onClick={() => {
                setBody("# ");
                focusWriting();
              }}
            >
              Write an article
            </Button>
          )}
        </div>
        <TabsPanel value="write" keepMounted>
          <ComposerEditor
            session={live?.session}
            text={body}
            options={options}
            configure={configure}
            onChange={editBody}
            files={attachments}
            media={mediaUrls}
            disabled={busy}
            placeholder={
              quoteId
                ? "Add your thoughts…"
                : replyTo
                  ? "Write a reply…"
                  : "What’s on your mind?"
            }
            source={
              <Textarea
                ref={editor}
                aria-label={articleMode ? "Article Markdown" : "Post Markdown"}
                className={articleMode ? "article-editor" : undefined}
                value={body}
                disabled={busy}
                onValueChange={editBody}

                placeholder={
                  quoteId
                    ? "Add your thoughts…"
                    : replyTo
                      ? "Write a reply…"
                      : "What’s on your mind?"
                }
                rows={4}
              />
            }
          />
        </TabsPanel>
        <TabsPanel value="preview" className="preview">
          {!!options.ai?.length && (
            <div className="preview-byline">
              <strong>{data?.name || "You"}</strong>
              <AiBadge ai={options.ai} />
            </div>
          )}
          <DraftPreview body={body} options={options}>
            {(value) => (
              <PostContent
                full
                attachments={attachments}
                media={mediaUrls}
                body={
                  value ||
                  (attachments.length ? "" : "*Your preview will appear here.*")
                }
              />
            )}
          </DraftPreview>
        </TabsPanel>
      </Tabs>
      <Gallery
        files={attachments}
        media={mediaUrls}
        body={preview ? body : ""}
        disabled={busy}
        remove={(a) => {
          setBody(removeReference(body, a));
          setAttachments((current) => current.filter((x) => x.hash !== a.hash));
        }}
      />
      {quoteId && source && <QuotePreview post={source} tools={tools} />}
      {parts.map(({ key, text, files, options: partOptions }, i) => (
        <div className="thread-part" key={key}>
          <div>
            Post {i + 2} of {parts.length + 1}
            <TextBudget text={text} />
            {!preview && (
              <button
                disabled={busy}
                onClick={() => setAttachTarget({ index: i })}
                aria-label={"Attach to post " + (i + 2)}
              >
                <Paperclip size={13} /> Attach
              </button>
            )}
            <button
              disabled={busy}
              onClick={() => setParts(parts.filter((_, n) => i !== n))}
            >
              Remove
            </button>
          </div>
          {preview ? (
            <DraftPreview body={text} options={partOptions}>
              {(value) => (
                <PostContent
                  full
                  body={value}
                  attachments={files}
                  media={mediaUrls}
                />
              )}
            </DraftPreview>
          ) : (
            <ComposerEditor
              text={text}
              options={partOptions}
              configure={(options) => updatePart(i, { options })}
              onChange={(text) => updatePart(i, { text })}
              files={files}
              media={mediaUrls}
              disabled={busy}
              placeholder="Continue the thread…"
              source={
                <textarea
                  autoFocus
                  disabled={busy}
                  aria-label={"Thread post " + (i + 2)}
                  rows={3}
                  value={text}
                  placeholder="Continue the thread…"
                  onChange={(e) => updatePart(i, { text: e.target.value })}
                />
              }
            />
          )}
          <Gallery
            files={files}
            media={mediaUrls}
            body={preview ? text : ""}
            disabled={busy}
            remove={(a) =>
              updatePart(i, {
                text: removeReference(text, a),
                files: files.filter((f) => f.hash !== a.hash),
              })
            }
          />
        </div>
      ))}
      {!live &&
        !preview &&
        !destinations.length &&
        !targeted &&
        parts.length < 24 && (
          <button
            disabled={busy}
            className="add-part"
            onClick={() =>
              setParts([
                ...parts,
                {
                  key: crypto.randomUUID(),
                  text: "",
                  files: [],
                },
              ])
            }
          >
            <Plus size={14} />
            Add another post
          </button>
        )}
      <div className="composer-tools">
        {targeted ? (
          <p className="mdt-only">
            Public · For {audienceName(targetCircle || replyAudience || "")}
            {!data?.circle_identity &&
              " · Connect Bluesky in Profile to post to this circle."}
          </p>
        ) : live ? (
          <p className="mdt-only">
            Publishing permanently locks the text and line credits.
          </p>
        ) : quoteId || parts.length ? (
          <p className="mdt-only">
            Public on MDT ·{" "}
            {parts.length
              ? "Thread drafts stay in this session"
              : "Quote includes a link to the original"}
          </p>
        ) : (
          <CrosspostOptions
            reply={!!replyTo}
            body={body}
            attachments={attachments}
            destinations={destinations}
            onChange={setDestinations}
            onValid={setCrosspostValid}
            refreshKey={data}
            disabled={busy}
            onConnect={accountSettings}
          />
        )}
        {composeError && (
          <p role="alert" className="compose-error">
            {composeError}
          </p>
        )}
        <div className="composer-footer">
          <Button
            variant="ghost"
            disabled={busy || !data}
            onClick={() => setAttachTarget({})}
          >
            <Paperclip /> Attach
          </Button>
          {data && !live && !preview && !body && !attachments.length && !parts.length &&
            !destinations.length && !targeted && !quoteId && (!replyTo || source) && (
              <div className="post-formats">
                <QuestionFormats parent={source} open={showQuestions} disabled={busy} />
              </div>
          )}
          <TextBudget text={body} />
          <span className="draft-status" role="status">
            {bytes > 240000
              ? `${size(bytes)} / 256 KiB`
              : body
                ? replyTo
                  ? "Kept this session"
                  : failedDraft === body
                    ? "Text not saved"
                    : savedDraft === body
                      ? "Text saved"
                      : "Saving text…"
                : ""}
          </span>
          <Button
            variant="primary"
            disabled={!canPublish}
            data-tip="Publish|Mod + Enter"
            pendingAnnouncement="Publishing post"
            onClick={() => action(publish)}
          >
            {parts.length
              ? "Publish thread"
              : quoteId
                ? "Publish quote"
                : !targeted && destinations.length
                  ? `Publish to ${destinations.length + 1} platforms`
                  : "Publish"}{" "}
            <kbd>{modifier} ↵</kbd>
          </Button>
        </div>
      </div>
    </section>
  ) : null;
  const replyDraft =
    composing && parent && source
      ? { target: source, editor: composePanel }
      : undefined;
  return (
    <div
      className="shell"
      data-split={split}
      data-live-dock={chatDocked && !split}
    >
      {questions && data && (
        <Questions
          initial={questions}
          me={data.author}
          known={questionTools.known}
          openProfile={(id, label) => {
            showQuestions(undefined);
            visitProfile(id, label);
          }}
          close={() => showQuestions(undefined)}
          refresh={() => {
            updateQuestions(v => v + 1);
            if (!body && !attachments.length && !destinations.length && questions.ask) {
              setComposing(false);
              setReplyTo(null);
            }
            return refresh();
          }}
          thread={(post) => {
            showQuestions(undefined);
            navigate("feed");
            compose(post.id);
          }}
        />
      )}
      {attachTarget && (
        <Sheet
          title="Attachment privacy"
          close={() => setAttachTarget(undefined)}
        >
          <div className="attachment-privacy">
            <p>
              Files and their names are public when you publish. Originals can
              include GPS coordinates and camera details.
            </p>
            <p>
              MDT can rename copies, re-encode still JPEG, PNG and WebP images,
              and remove common MP4 tags. Video and audio streams stay intact
              and may still reveal identifying details. Review the copies before
              publishing.
            </p>
            <div>
              <Button
                variant="primary"
                onClick={() => action(() => attachFiles(true))}
              >
                Remove common metadata
              </Button>
              <Button
                variant="secondary"
                onClick={() => action(() => attachFiles(false))}
              >
                Keep originals
              </Button>
            </div>
          </div>
        </Sheet>
      )}
      {introduction && data && (
        <Sheet title="Follow in MDT" close={() => setIntroduction(undefined)}>
          <div className="site-follow">
            <h3>{introduction.name}</h3>
            <p>
              This website supplied the name. Check the MDT author key before
              following.
            </p>
            <code>{introduction.author}</code>
            {data.author === introduction.author ? (
              <p>This is your profile.</p>
            ) : data.contacts.some((c) => c.author === introduction.author) ? (
              <p>Already following.</p>
            ) : (
              <Button
                variant="primary"
                disabled={busy}
                onClick={() =>
                  action(async () => {
                    await invoke("follow", { ...introduction, enabled: true });
                    await refresh();
                    setIntroduction(undefined);
                    setNotice("Following " + introduction.name);
                  })
                }
              >
                Follow {introduction.name}
              </Button>
            )}
          </div>
        </Sheet>
      )}
      {proposal && (
        <MorningEditor
          proposal={proposal}
          close={() => setProposal(undefined)}
          applied={appliedMorning}
          vibe={
            view === "feed"
              ? () => {
                  setProposal(undefined);
                  openChat({ morning: true });
                }
              : undefined
          }
        />
      )}
      {invitation?.kind === "compose" && (
        <Sheet title="Shared draft" close={() => setInvitation(undefined)}>
          <Suspense fallback="Opening draft…">
            <Join token={invitation.token} initialName={data?.name} />
          </Suspense>
        </Sheet>
      )}
      {desktop && notificationSettings && (
        <Sheet
          title="Settings · Notifications"
          close={() => setNotificationSettings(false)}
        >
          <ActivityAlerts expanded />
        </Sheet>
      )}
      {desktop && connections.target && (
        <ConnectSheet
          connections={connections}
          start={startPrivate}
          people={people}
          following={
            !!data?.contacts.some(
              (p) => p.author === connections.target?.author,
            )
          }
        />
      )}
      {activity && !notificationSettings && (
        <Sheet title="Activity" close={() => setActivity(false)}>
          {desktop && (
            <ActivityAlerts customize={() => setNotificationSettings(true)} />
          )}
          {desktop && (
            <ConnectionActivity
              connections={connections}
              start={startPrivate}
              join={(link) => {
                setActivity(false);
                receiveInvite.current(link);
              }}
              open={(post) => {
                setActivity(false);
                navigate("feed");
                setPeek(post);
              }}
            />
          )}
          <TagActivity
            tokens={directory.tokens}
            open={(post) => {
              setActivity(false);
              navigate("feed");
              setPeek(post);
            }}
          />
          <Activity
            key={alerts.version}
            open={(post) => {
              setActivity(false);
              navigate("feed");
              setPeek(post);
            }}
          />
        </Sheet>
      )}
      {social.share && (
        <Sheet title="Share post" close={() => social.setShare(undefined)}>
          {desktop && (
            <ShareViaContact connections={connections} post={social.share} />
          )}
          <ShareOptions
            post={social.share}
            reposted={!!social.counts[social.share.id]?.reposted}
            bookmarked={!!social.counts[social.share.id]?.bookmarked}
            publicSave={() => react(social.share!, "bookmark")}
            disabled={social.busy}
            toggle={() => react(social.share!, "repost")}
            quote={() => {
              compose("quote:" + social.share!.id);
              social.setShare(undefined);
            }}
          />
        </Sheet>
      )}

      {help && (
        <Sheet title="Keyboard shortcuts" close={() => setHelp(false)}>
          <div className="keys">
            {shortcuts.map(([label, key]) => (
              <div key={label}>
                {label}
                <kbd>{key}</kbd>
              </div>
            ))}
          </div>
        </Sheet>
      )}
      <aside className="sidebar">
        <Button className="brand" onClick={home} aria-label="MDT home">
          <Mark /> MDT
        </Button>
        <Button
          data-tip="Search posts|/"
          className="nav-item side-search"
          onClick={search}
        >
          <Icon name="search" />
          Search <kbd>/</kbd>
        </Button>

        <nav aria-label="Main navigation">
          {tabs.map((tab) => (
            <Button
              key={tab.view}
              aria-label={tab.label}
              className={`nav-item section-${tab.view} ${view === tab.view ? "active" : ""}`}
              aria-current={view === tab.view ? "page" : undefined}
              onClick={() =>
                tab.view === "feed" ? home() : navigate(tab.view)
              }
            >
              {view === tab.view && !motionOff && (
                <motion.span
                  className="active-rail"
                  layoutId="active-nav"
                  transition={{ type: "spring", stiffness: 550, damping: 40 }}
                />
              )}
              <Icon name={tab.icon} />
              <span>{tab.label}</span>
            </Button>
          ))}
        </nav>
        <Button
          variant="primary"
          className={`write-button ${view === "feed" && composing ? "hide-while-writing" : ""}`}
          aria-label="Write a post"
          disabled={!data || busy}
          data-tip="Write a post|C"
          onClick={() => compose()}
        >
          <Icon name="edit" />{" "}
          <span>
            {body || attachments.length || replyTo
              ? "Resume draft"
              : "New post"}
          </span>
          <kbd>C</kbd>
        </Button>
        <Directory
          state={directory}
          connect={
            desktop
              ? (author, name) => connections.show({ author, name })
              : undefined
          }
          person={view === "profile" ? currentProfile?.author ?? "" : person}
          tag={view === "profile" ? "" : tag}
          choose={(kind, id) => {
            if (kind === "People") return visitProfile(id);
            setSavedOnly(false);
            setFollowing(false);
            filter("", tag === id ? "" : id);
          }}
        />
        <div className="sidebar-bottom">
          {desktop && (
            <Button
              className="nav-item"
              onClick={() => setNotificationSettings(true)}
            >
              <Settings size={16} />
              Settings
            </Button>
          )}
          <Button
            className="nav-item"
            data-tip="Keyboard shortcuts|?"
            onClick={() => setHelp(true)}
          >
            <Icon name="keys" />
            Shortcuts <kbd>?</kbd>
          </Button>
          <div className="network-status">
            <span className="dot" />{" "}
            {onboarding?.network.config.enabled
              ? onboarding.network.progress.status === "connected"
                ? "Network connected"
                : onboarding.network.progress.status === "fallback"
                  ? "Bluesky fallback"
                  : onboarding.network.progress.status === "needs_attention"
                    ? "Network needs attention"
                    : "Network connecting"
              : ticket
                ? "Direct peer mode"
                : "Local mode"}
          </div>
        </div>
        <Button className="profile-button" onClick={() => navigate("profile")}>
          <Seal id={data?.author ?? "me"} />
          <span>
            <strong>{data?.name || "Your identity"}</strong>
            <small>{data ? short(data.author) : "Loading…"}</small>
          </span>
        </Button>
      </aside>

      <main
        className={view === "feed" ? "timeline" : "settings"}
        data-compact={compact}
      >
        <header className="page-header">
          <div>
            <h1>
              {view === "profile" ? (
                <Button
                  variant="ghost"
                  aria-label="Back"
                  data-tip="Back|Esc"
                  onClick={profileBack}
                >
                  <ArrowLeft />
                </Button>
              ) : (
                <Icon name={view} />
              )}
              {view === "clips"
                ? "Clips"
                : tabs.find((tab) => tab.view === view)?.label}
            </h1>
          </div>
          <div className="page-actions">
            {view === "feed" && (
              <Button
                variant="ghost"
                className={updates ? "activity-unread" : undefined}
                aria-label={updates ? "Activity, new updates" : "Activity"}
                data-tip="Activity"
                onClick={() => setActivity(true)}
              >
                <Bell size={16} />
              </Button>
            )}
            <Button
              variant="ghost"
              className="mobile-search"
              onClick={search}
              aria-label="Search posts"
              data-tip="Search posts|/"
            >
              <Icon name="search" />
            </Button>
            {wide && view === "feed" && (
              <Button
                variant="ghost"
                className="density"
                aria-pressed={split}
                aria-label="Reading pane"
                data-tip={
                  split ? "Close reading pane|V" : "Open reading pane|V"
                }
                onClick={toggleReader}
              >
                <PanelRight size={16} />
              </Button>
            )}
            {view === "feed" && wide && (
              <Button variant="ghost" onClick={() => showQuestions({})}>
                Questions
              </Button>
            )}
            <QuickActions
              actions={[
                ...questionCommands(showQuestions),
                {
                  id: "compose",
                  label: body ? "Resume draft" : "New post",
                  detail: "C",
                  keywords: ["write", "compose", "tweet"],
                  run: () => compose(),
                },
                {
                  id: "search",
                  label: "Search posts",
                  detail: "/",
                  run: search,
                },
                {
                  id: "tags",
                  label: "Browse tags",
                  detail: "Directory",
                  keywords: ["groups", "channels", "invite"],
                  run: () => directory.show("Tags"),
                },
                {
                  id: "people",
                  label: "Browse people",
                  detail: "Directory",
                  keywords: ["directory", "authors"],
                  run: () => directory.show("People"),
                },
                {
                  id: "activity",
                  label: "Activity",
                  detail: "Replies and reactions",
                  run: () => setActivity(true),
                },
                ...(desktop
                  ? [
                      {
                        id: "notifications",
                        label: "Notification settings",
                        detail: "Desktop",
                        keywords: ["alerts", "quiet hours", "snooze", "mute"],
                        run: () => setNotificationSettings(true),
                      },
                    ]
                  : []),
                ...(wide && view === "feed"
                  ? [
                      {
                        id: "reader",
                        label: split
                          ? "Close reading pane"
                          : "Open reading pane",
                        keywords: ["split", "preview", "thread"],
                        detail: "V",
                        run: toggleReader,
                      },
                    ]
                  : []),
                {
                  id: "density",
                  label: compact ? "Expand feed" : "Compact feed",
                  detail: "D",
                  run: () => {
                    navigate("feed");
                    toggleDensity();
                  },
                },
                {
                  id: "bookmarks",
                  label: savedOnly ? "Show all posts" : "Show saved posts",
                  detail: "In this feed",
                  run: () => {
                    filter();
                    setSavedOnly(!savedOnly);
                  },
                },
                {
                  id: "keys",
                  label: "Keyboard shortcuts",
                  detail: "?",
                  run: () => setHelp(true),
                },
                {
                  id: "vibe",
                  label: "New AI chat",
                  detail: "Vibe",
                  run: () => openChat({ morning: false }),
                },
                ...tabs.map((tab) => ({
                  id: tab.view,
                  label: tab.label,
                  keywords:
                    tab.view === "transfers"
                      ? [
                          "uploads",
                          "downloads",
                          "peers",
                          "seeding",
                          "ratio",
                          "telemetry",
                          "bandwidth",
                          "background",
                          "memory",
                          "resources",
                          "stats",
                        ]
                      : tab.view === "network"
                        ? [
                            "discovery",
                            "tracker",
                            "connect",
                            "peer ticket",
                            "invitations",
                            "find people",
                          ]
                        : tab.view === "discover"
                          ? ["Community Archive", "X likes", "X posts", "For you"]
                          : undefined,
                  detail: "Go to",
                  run: () =>
                    tab.view === "feed" ? home() : navigate(tab.view),
                })),
                {
                  id: "import",
                  label: "Import a document",
                  detail: "MDT or bundle",
                  keywords: ["file", "markdown"],
                  run: () => {
                    void action(importPost);
                  },
                },
              ]}
            />
            {view === "feed" ? (
              <Button
                variant="ghost"
                disabled={busy}
                aria-label="Refresh"
                data-tip="Refresh"
                onClick={() => action(refreshWithSync)}
              >
                <motion.span
                  animate={busy && !motionOff ? { rotate: 360 } : { rotate: 0 }}
                  transition={{
                    duration: busy ? 0.7 : 0,
                    repeat: busy ? Infinity : 0,
                    ease: "linear",
                  }}
                >
                  <Icon name="refresh" />
                </motion.span>
              </Button>
            ) : null}
          </div>
        </header>
        {view === "feed" ? (
          <>
            <SetupProgress state={onboarding} />
            {!morning && feedUpdate && (
              <Button
                variant="secondary"
                disabled={busy}
                onClick={() =>
                  action(async () => {
                    await refresh();
                    window.scrollTo(0, 0);
                  })
                }
              >
                {feedUpdate} ↑
              </Button>
            )}
            {data?.circles?.some((c) => c.pending) && (
              <Button onClick={() => navigate("network")}>
                Review circle invitations (
                {data.circles.filter((c) => c.pending).length})
              </Button>
            )}

            <div
              className="feed-tabs"
              data-community=""
              data-morning={morning}
              data-following={following}
            >
              {searching ? (
                <div className="find">
                  {(savedOnly || following || person || tag) && (
                    <span className="search-scopes">
                      {savedOnly && (
                        <button
                          onClick={() => {
                            setSavedOnly(false);
                            byAuthor(person);
                          }}
                        >
                          Saved ×
                        </button>
                      )}
                      {following && (
                        <button
                          onClick={() => {
                            setFollowing(false);
                            byAuthor(person);
                          }}
                        >
                          Following ×
                        </button>
                      )}
                      {tag && (
                        <button onClick={() => setTag("")}>#{tag} ×</button>
                      )}
                      {person && (
                        <button onClick={() => byAuthor("")}>
                          {people.find(([id]) => id === person)?.[1] ||
                            short(person)}{" "}
                          ×
                        </button>
                      )}
                    </span>
                  )}
                  <Icon name="search" />
                  <input
                    ref={searchInput}
                    aria-label="Search loaded posts"
                    placeholder="Search loaded posts and authors…"
                    value={query}
                    onChange={(e) => {
                      window.scrollTo(0, 0);
                      setQuery(e.target.value);
                      select("");
                    }}
                    onKeyDown={(e) => {
                      if (e.nativeEvent.isComposing) return;
                      if (e.key === "Escape") {
                        e.stopPropagation();
                        exitSearch();
                      }
                      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
                        e.preventDefault();
                        move(e.key === "ArrowDown" ? 1 : -1, "search");
                      }
                      if (e.key === "Enter" && target) {
                        e.preventDefault();
                        setPeek(target);
                      }
                    }}
                  />
                  <small role="status">
                    {visible.length}{" "}
                    {visible.length === 1 ? "result" : "results"}
                  </small>
                  <Button variant="ghost" onClick={exitSearch}>
                    Esc
                  </Button>
                </div>
              ) : (
                <>
                  <SegmentedControl
                    aria-label="Feed filter"
                    value={
                      morning
                        ? "morning"
                        : following
                          ? "following"
                          : explore
                            ? "explore"
                            : "all"
                    }
                    onValueChange={(value) => {
                      filter();
                      setExplore(value === "explore");
                      setFollowing(value === "following");
                      setMorning(value === "morning");
                    }}
                  >
                    <SegmentedControlItem value="all">
                      {homeLabel}
                    </SegmentedControlItem>
                    {community && (
                      <SegmentedControlItem value="explore">
                        Explore
                      </SegmentedControlItem>
                    )}
                    <SegmentedControlItem value="following">
                      Following
                    </SegmentedControlItem>
                    <SegmentedControlItem
                      value="morning"
                      className="morning-tab"
                    >
                      Morning
                    </SegmentedControlItem>
                  </SegmentedControl>
                  <button
                    className="saved-filter"
                    aria-pressed={savedOnly}
                    onClick={() => {
                      setSavedOnly(!savedOnly);
                      select("");
                      window.scrollTo(0, 0);
                    }}
                  >
                    <Bookmark size={14} /> Saved
                    {bookmarks.length ? " " + bookmarks.length : ""}
                  </button>
                  {tag ? (
                    <Button
                      className="author-filter"
                      variant="ghost"
                      data-tip={`Clear filter #${tag}`}
                      onClick={() => filter()}
                    >
                      #{tag} ×
                    </Button>
                  ) : person ? (
                    <Button
                      className="author-filter"
                      variant="ghost"
                      onClick={() => filter()}
                    >
                      {people.find(([id]) => id === person)?.[1] ||
                        short(person)}{" "}
                      ×
                    </Button>
                  ) : (
                    <span className="feed-caption">
                      {visible.length} loaded
                    </span>
                  )}
                  {desktop && person && person !== data?.author && (
                    <Button
                      variant="ghost"
                      onClick={() =>
                        connections.show({
                          author: person,
                          name:
                            people.find(([id]) => id === person)?.[1] ||
                            short(person),
                        })
                      }
                    >
                      Connect
                    </Button>
                  )}
                  <Button
                    variant="ghost"
                    className="density"
                    data-tip={compact ? "Expand feed|D" : "Compact feed|D"}
                    aria-label="Compact view"
                    aria-pressed={compact}
                    onClick={toggleDensity}
                  >
                    {compact ? <AlignLeft /> : <Rows3 />}
                  </Button>
                </>
              )}
            </div>
            {searching && !query && (
              <div className="search-syntax">
                {[
                  "from:",
                  "via:",
                  "has:link",
                  "has:media",
                  "is:reply",
                  "is:quote",
                  "is:repost",
                  "is:like",
                  "is:bookmark",
                ].map((option) => (
                  <button
                    key={option}
                    onClick={() => {
                      setQuery(option);
                      searchInput.current?.focus();
                    }}
                  >
                    {option}
                  </button>
                ))}
              </div>
            )}
            <AnimatePresence>
              {((composing && !inlineReader) || peek) && (
                <Sheet
                  back={
                    !composing && peek && trail.length
                      ? backToThread
                      : undefined
                  }
                  actionSlot={
                    !peek &&
                    !live &&
                    !targeted &&
                    !replyTo &&
                    !parts.length &&
                    !destinations.length && (
                      <Button
                        variant="ghost"
                        className="together"
                        disabled={busy}
                        onClick={() =>
                          action(async () => {
                            if (requiresSource(body))
                              throw Error(
                                "This draft uses extended Markdown. Remove unsupported blocks before sharing.",
                              );
                            const { LiveRoom } = await import("./live");
                            const session = await LiveRoom.open(
                              data!.name,
                              body,
                            );
                            // Only unfurl remote URLs on the host when the host explicitly enables them.
                            configure({
                              ...options,
                              links: chosen(body, options),
                            });
                            setLive(session);
                          })
                        }
                      >
                        <UsersRound size={15} />{" "}
                        {writingWith
                          ? "Write with " + writingWith.name
                          : "Write together"}
                      </Button>
                    )
                  }
                  title={
                    thread
                      ? "Conversation"
                      : "Public " +
                        (parts.length
                          ? "thread"
                          : quoteId
                            ? "quote"
                            : replyTo
                              ? "reply"
                              : articleMode
                                ? "article"
                                : "post") +
                        " · " +
                        (data?.name || "You")
                  }
                  close={() => {
                    if (busy) return;
                    if (live) {
                      setComposeError(
                        "Publish or end the shared session before closing.",
                      );
                      return;
                    }
                    if (composing) closeComposer();
                    else closePeek();
                  }}
                >
                  {thread ? (
                    <Conversation
                      draft={replyDraft}
                      tools={tools}
                      key={thread.id}
                      phrase={composing ? "" : criteria.phrase}
                      open={drillInto}
                      post={thread}
                      posts={threadPosts}
                      reply={compose}
                      replyWithAI={replyWithAI}
                    />
                  ) : (
                    composePanel
                  )}
                </Sheet>
              )}
            </AnimatePresence>
            {lastCrosspost && (
              <SocialDeliveries
                postId={lastCrosspost}
                refreshKey={data}
                onError={setError}
              />
            )}
            {morning && data?.morning && (
              <div className="morning-bar">
                <small>
                  Following · Ranked{" "}
                  {new Date(data.morning.updated * 1000).toLocaleTimeString()}
                </small>
                {feedUpdate && (
                  <Button
                    variant="secondary"
                    onClick={() => action(() => refresh())}
                  >
                    {feedUpdate} ↑
                  </Button>
                )}
                <Button
                  variant="ghost"
                  onClick={() =>
                    action(async () => {
                      const base = await invoke<Recipe>("morning_recipe");
                      setProposal({ base, plan: base.plan });
                    })
                  }
                >
                  Customize
                </Button>
              </div>
            )}
            {data && (explore || morning) && !searching && !showingDraft &&
              !person && !tag && !savedOnly && !liveQuery && visible.length > 0 && (
                <InterestPicks
                  key={"picks-" + scope}
                  posts={visible}
                  bookmarks={bookmarks}
                  visit={visitProfile}
                  open={drillInto}
                  manage={() => visitProfile(data.author, data.name, "Interests")}
                />
              )}
            {lens && visit && (draft || liveQuery || visit.working) && (
              <div className="live-strip" role="status">
                <div>
                  <strong>
                    {visit.working
                      ? "Updating feed…"
                      : draft
                        ? compareSaved
                          ? "Original feed"
                          : "Morning preview"
                        : "Live search"}
                  </strong>
                  <span>
                    {liveError ||
                      [
                        draft && !draftPreview
                          ? "Ranking…"
                          : visible.length +
                            (visible.length === 1 ? " post" : " posts"),
                        showingDraft ? "First group" : "Loaded feed",
                      ]
                        .filter(Boolean)
                        .join(" · ")}
                  </span>
                </div>
                {liveQuery && (
                  <button
                    className="live-query"
                    title="Clear Vibe search"
                    disabled={visit.working}
                    onClick={() => {
                      clearLiveSearch({ id: visit.id });
                      showVisit({
                        ...visit,
                        location: { ...lens, search: undefined },
                      });
                    }}
                  >
                    {liveQuery} ×
                  </button>
                )}
                {draft && draftPreview && (
                  <>
                    <button onClick={() => compare((v) => !v)}>
                      {compareSaved ? "Show draft" : "Show original"}
                    </button>
                    <button
                      className="live-review"
                      onClick={() => setProposal(draft)}
                    >
                      Review & apply
                    </button>
                  </>
                )}
                <button
                  aria-label="Return to original context"
                  title="Return to original context"
                  onClick={() => showVisit(visit, true)}
                >
                  ↩ Return
                </button>
              </div>
            )}
            <div
              className="feed"
              aria-label="Posts"
              data-vibe={!!(liveQuery || showingDraft)}
              key={scope}
            >
              {data && visible.length ? (
                visible.map((post) => (
                  <article
                    className="post"
                    key={post.id}
                    tabIndex={post === target ? 0 : -1}
                    data-post={post.id}
                    style={
                      released?.has(post.id)
                        ? { height: released.get(post.id) }
                        : undefined
                    }
                    data-current={
                      post.id === (searching || split ? target?.id : selected)
                    }
                    onFocus={() => select(post.id)}
                    onClick={(e) => {
                      if (
                        e.currentTarget.contains(e.target as Node) &&
                        !(e.target as HTMLElement).closest(
                          "button,a,input,textarea,video,audio,summary,.post-details,[role=menu],[role=menuitem]",
                        ) &&
                        !window.getSelection()?.toString()
                      ) {
                        select(post.id);
                        if (!split) setPeek(post);
                      }
                    }}
                  >
                    <div className="post-heading">
                      <button
                        className="profile-seal"
                        aria-label={`View ${post.metadata.name}’s profile`}
                        onClick={() => visitProfile(post.metadata.author, post.metadata.name)}
                      >
                        <Seal id={post.metadata.author} />
                      </button>
                      <div>
                        <button
                          className="byline"
                          data-tip={searching ? "Filter by author" : "View profile"}
                          onClick={() =>
                            searching
                              ? byAuthor(post.metadata.author)
                              : visitProfile(post.metadata.author, post.metadata.name)
                          }
                        >
                          {post.metadata.name}
                        </button>
                        <AiBadge
                          ai={post.metadata.ai}
                          feedback={post.metadata.feedback}
                        />
                        {compact && post.metadata.attachments.length > 0 ? (
                          <span title="Attachments">
                            <Icon name="file" />
                          </span>
                        ) : null}
                        <time
                          dateTime={new Date(
                            post.metadata.created_at * 1000,
                          ).toISOString()}
                        >
                          {timeLabel(post.metadata.created_at)}
                        </time>
                      </div>
                    </div>
                    {post.metadata.source ? (
                      <p
                        title="Source supplied by the importer"
                        className="import-label"
                      >
                        Imported · {post.metadata.source.platform} ·{" "}
                        {post.metadata.source.account}
                      </p>
                    ) : null}
                    {post.metadata.reply_to ? (
                      <button
                        className="reply-label"
                        disabled={!postIndex.has(post.metadata.reply_to)}
                        onClick={() =>
                          setPeek(postIndex.get(post.metadata.reply_to!))
                        }
                      >
                        {postIndex.get(post.metadata.reply_to)?.metadata
                          .author === post.metadata.author
                          ? "Show thread ↗"
                          : "Reply to " +
                            (postIndex.get(post.metadata.reply_to)?.metadata
                              .name || short(post.metadata.reply_to))}
                      </button>
                    ) : null}
                    {term || compact ? (
                      <Excerpt
                        body={
                          relation(post)
                            ? relation(post)!.kind +
                              " · " +
                              (strip(relation(post)!.text) ||
                                postIndex.get(relation(post)!.id)?.metadata
                                  .name ||
                                "Post unavailable")
                            : strip(post.body)
                        }
                        term={criteria.phrase}
                      />
                    ) : released?.has(post.id) ? null : (
                      <RichPost post={post} tools={tools} />
                    )}
                    {movements.get(post.id) && (
                      <small className="live-reason">
                        {movements.get(post.id)}
                      </small>
                    )}
                    {!showingDraft && morning && ranking.has(post.id) && (
                      <details className="morning-why">
                        <summary>Why this post?</summary>Following ·{" "}
                        {explain(ranking.get(post.id)!)}
                      </details>
                    )}
                    <PostActions
                      post={post}
                      author={data.author}
                      following={data.contacts.some(
                        (contact) => contact.author === post.metadata.author,
                      )}
                      disabled={busy}
                      onConnect={
                        desktop &&
                        post.metadata.author !== data.author &&
                        !post.metadata.source
                          ? () =>
                              connections.show({
                                author: post.metadata.author,
                                name: post.metadata.name,
                              })
                          : undefined
                      }
                      onTalk={
                        desktop &&
                        post.metadata.author !== data.author &&
                        !post.metadata.source
                          ? () => connections.talk(post)
                          : undefined
                      }
                      onExport={() => action(() => exportPost(post))}
                      onFollow={() =>
                        action(async () => {
                          await invoke("follow", {
                            author: post.metadata.author,
                            name: post.metadata.name,
                            enabled: !data.contacts.some(
                              (contact) =>
                                contact.author === post.metadata.author,
                            ),
                          });
                          await refresh();
                        })
                      }
                      onSaved={() => refresh()}
                    >
                      <Button
                        variant="ghost"
                        onClick={() => compose(post.id)}
                        data-tip="Reply|R"
                        aria-label="Reply"
                      >
                        <Icon name="reply" />
                      </Button>
                      <Button
                        variant="ghost"
                        data-tip="Open conversation|Space"
                        data-thread={replyCounts.has(post.id)}
                        aria-label="Conversation"
                        onClick={() => {
                          select(post.id);
                          setPeek(post);
                        }}
                      >
                        <Icon name="peek" />
                        {countLabel(replyCounts.get(post.id))}
                      </Button>
                      <Reactions post={post} tools={tools} />
                    </PostActions>
                  </article>
                ))
              ) : !data ? (
                <section className="empty">Loading posts…</section>
              ) : liveQuery || showingDraft ? (
                <section className="empty">
                  <h2>No matches in this view</h2>
                  <p>Try a broader search or return to your feed.</p>
                </section>
              ) : term || person || tag || following || savedOnly ? (
                <section className="empty">
                  <h2>
                    {savedOnly && !bookmarks.length
                      ? "No saved posts yet"
                      : "No matches in " + posts.length + " loaded posts"}
                  </h2>
                  {savedOnly && (
                    <p>
                      Bookmarks stay on this device. Load older posts to find
                      earlier saves.
                    </p>
                  )}
                  <Button
                    variant="ghost"
                    onClick={() => {
                      filter();
                      setSavedOnly(false);
                      setFollowing(false);
                      setMorning(false);
                      setExplore(!!community);
                    }}
                  >
                    Show all posts
                  </Button>
                </section>
              ) : (
                <section className="empty">
                  <h2>A small beginning.</h2>
                  <p>
                    Write your first post, or connect with a friend.
                    <br />
                    Your feed lives here, on your device.
                  </p>
                  <Button
                    variant="secondary"
                    onClick={() => navigate("network")}
                  >
                    Connect a peer <Icon name="arrow" />
                  </Button>
                </section>
              )}
            </div>
            {data?.feed.next && !showingDraft ? (
              <Button
                variant="secondary"
                className="next-page"
                disabled={busy}
                onClick={async () => {
                  await action(() => refresh(data.feed.next));
                  searchInput.current?.focus({ preventScroll: true });
                }}
              >
                {searching ? "Search older posts" : "Load older posts"}{" "}
                <Icon name="arrow" />
              </Button>
            ) : null}
          </>
        ) : null}

        {(view === "clips" || inCall) && (
          <div className="clip-root" hidden={view !== "clips"}>
            <Suspense fallback={<p className="panel">Opening Clips…</p>}>
              <Clips
                key={invitation?.kind === "call" ? invitation.token : "host"}
                token={
                  invitation?.kind === "call" ? invitation.token : undefined
                }
                initialName={data?.name}
                dismiss={
                  invitation?.kind === "call"
                    ? () => setInvitation(undefined)
                    : undefined
                }
                renderInvite={
                  desktop
                    ? (link, expires) => (
                        <SendRoom
                          key={link}
                          connections={connections}
                          people={people}
                          initial={calling}
                          kind="call"
                          link={link}
                          expires={expires}
                        />
                      )
                    : undefined
                }
                onActive={(status) => {
                  setInCall(status);
                  if (!status) setCalling(undefined);
                }}
              />
            </Suspense>
          </div>
        )}
        {view === "discover" && data && (
          <Suspense fallback={<p className="panel">Loading Discover…</p>}>
            <Discover
              key={data.author}
              self={data.author}
              pilot={data.discover_pilot}
              contacts={data.contacts}
              providerRevision={providerRevision}
              configure={() => openChat({ morning: false, chooseModel: true })}
              open={(post) => {
                navigate("feed");
                setPeek(post);
              }}
            />
          </Suspense>
        )}
        {view === "transfers" && (
          <Transfers
            preferences={preferences}
            openNetwork={() => navigate("network")}
          />
        )}
        {view === "network" && (
          <Network
            onContact={
              desktop
                ? (author, name) => connections.show({ author, name })
                : undefined
            }
            community={community}
            pendingCircles={data?.circles?.some((circle) => circle.pending)}
            contacts={data?.contacts ?? []}
            known={directory.people}
            peer={peer}
            setPeer={setPeer}
            ticket={ticket}
            setTicket={setTicket}
            preferences={preferences}
            refresh={refresh}
            notice={setNotice}
            transfers={() => navigate("transfers")}
            profile={accountSettings}
            visitProfile={visitProfile}
            posts={(id) => {
              setSavedOnly(false);
              setFollowing(false);
              setMorning(false);
              setExplore(false);
              filter(id);
              scrollPositions.current.feed = 0;
            }}
          >
            {data?.circles && (
              <Circles
                author={data.author}
                circles={data.circles}
                mailAddress={data.mail_address}
                identity={data.circle_identity}
                onConnect={accountSettings}
                refresh={refresh}
              />
            )}
          </Network>
        )}

        {view === "library" ? (
          <section className="panel">
            <h2>Export and import</h2>
            <p>
              Export any post as signed Markdown. Its images, videos, and files
              are saved beside it in a matching <code>.media</code> folder. Keep
              them together to carry the whole post.
            </p>
            <Button
              variant="primary"
              disabled={busy}
              onClick={() => action(importPost)}
            >
              Import a signed .md <Icon name="plus" />
            </Button>
            <Separator />
            <h3>Your publishing record</h3>
            <SocialDeliveries refreshKey={data} onError={setError} />
            {data?.deliveries.length ? (
              <ul className="delivery-list">
                {data.deliveries.map((d) => (
                  <li key={`${d.post_id}:${d.destination}`}>
                    <code>{short(d.post_id)}</code>
                    <span>{d.destination.toUpperCase()}</span>
                    <span className="pill">{d.status}</span>
                  </li>
                ))}
              </ul>
            ) : (
              <p className="muted">
                New posts will appear here after you publish.
              </p>
            )}
            <p className="small">
              “Available” means saved locally and eligible for peer sharing. It
              does not promise that another device has a copy.
            </p>
          </section>
        ) : null}

        {view === "profile" && data ? (
          <ProfilePage
            key={[data.author, profilePath.length, currentProfile?.author, currentProfile?.tab].join(":")}
            location={currentProfile?.author ? currentProfile : { author: data.author }}
            snapshot={data}
            bookmarks={bookmarks}
            known={people}
            visit={visitProfile}
            question={showQuestions}
            post={setPeek}
            feed={(id) => {
              setSavedOnly(false);
              setFollowing(false);
              setMorning(false);
              setExplore(false);
              filter(id);
              scrollPositions.current.feed = 0;
            }}
            refresh={refresh}
            notice={setNotice}
            report={setError}
            questionVersion={questionVersion}
            published={() => {
              void invoke<string>("peer_ticket")
                .then(setTicket)
                .catch((e) =>
                  setError("Profile saved. Peer networking unavailable. " + String(e)),
                );
            }}
            connect={
              desktop
                ? (author, name) => connections.show({ author, name })
                : undefined
            }
            website={desktop && <WebsiteSettings data={data} />}
          >
            <section className="panel">
              <h2>Account settings</h2>
              {!onboarding?.setup.provider && (
                <Button variant="primary" onClick={onSetup}>
                  Connect an account and join MDT
                </Button>
              )}
              <Field>
                <FieldLabel>Display name</FieldLabel>
                <Input
                  id="display-name"
                  value={name}
                  maxLength={80}
                  onValueChange={setName}
                />
              </Field>
              <Button
                variant="primary"
                disabled={busy || !name.trim()}
                onClick={() =>
                  action(async () => {
                    await invoke("save_setting", { key: "name", value: name });
                    await refresh();
                    setNotice(
                      "Name saved for future posts. Publish your profile again to update its name.",
                    );
                  })
                }
              >
                Save name
              </Button>
              <Separator />
              {desktop && (
                <>
                  <ConnectProfile connections={connections} people={people} />
                  <Separator />
                </>
              )}
              <h3>Your public key</h3>
              <p>
                Each post carries your signature. Anyone can verify it, even
                without MDT.
              </p>
              <code className="public-key">{data?.author}</code>
              <p className="small">
                This prototype stores your private key on this device in a
                restricted file. Key recovery and multi-device identity are still
                in development.
              </p>
              <Separator />
              <Contacts />
              <Separator />
              <ConnectedPlatforms
                onChanged={refresh}
                onError={setError}
                onNotice={setNotice}
              />
            </section>
          </ProfilePage>
        ) : null}
        {view === "profile" && peek && (
          <Sheet
            title="Conversation"
            close={closePeek}
            back={trail.length ? backToThread : undefined}
          >
            <Conversation
              key={peek.id}
              post={peek}
              tools={tools}
              posts={threadPosts}
              phrase=""
              open={drillInto}
              reply={compose}
              replyWithAI={replyWithAI}
            />
          </Sheet>
        )}
      </main>
      {split && (
        <aside className="reader" aria-label="Reading pane">
          <header>
            <strong>Conversation</strong>
            {reading && (
              <span>
                {visible.indexOf(reading) + 1} / {visible.length}
              </span>
            )}
            <Button
              variant="ghost"
              aria-label="Close reading pane"
              data-tip="Close reading pane|V"
              onClick={toggleReader}
            >
              <PanelRight size={15} />
            </Button>
          </header>
          {reading ? (
            <div className="reader-body" key={reading.id}>
              <Conversation
                post={reading}
                draft={inlineReader ? replyDraft : undefined}
                tools={tools}
                posts={threadPosts}
                phrase={peek ? "" : criteria.phrase}
                open={drillInto}
                reply={(id) => compose(id, true)}
                replyWithAI={replyWithAI}
              />
            </div>
          ) : (
            <p>No post selected</p>
          )}
        </aside>
      )}
      {data && (
        <Suspense fallback={null}>
          <Vibe
            key={data.author}
            mobile={data.mobile}
            feedback={{
              author: data.name || short(data.author),
              names: [
                data.name,
                data.author,
                ...data.contacts.map((c) => c.name),
              ],
              area:
                (data.mobile ? "Mobile" : "Desktop") +
                " · " +
                (morning ? "Morning" : view),
              refresh: () => void refresh().catch((e) => setError(String(e))),
              openChannel: (channel) => {
                setFollowing(false);
                setSavedOnly(false);
                setMorning(false);
                filter("", channel);
              },
            }}
            writing={{
              target: composing ? replyTo : null,
              current: body,
              ai: options.ai,
              blocked: !!(
                live ||
                busy ||
                (peek && !parent) ||
                (!composing &&
                  (replyTo ||
                    attachments.length ||
                    parts.length ||
                    destinations.length ||
                    circleId))
              ),
              insert: (text, ai) => {
                if (!composing) compose();
                setBody(text);
                configure((prev) => ({ ...prev, ai }));
                setPreview(false);
                setValidated("");
                requestAnimationFrame(focusWriting);
              },
            }}
            request={chatRequest}
            onProviderChange={() => updateProvider((v) => v + 1)}
            capture={capture}
            onVisit={showVisit}
            onDockChange={setChatDocked}
            visit={visit}
            clearSearch={clearSearch}
            appliedDraft={appliedDraft}
            reviewing={!!proposal}
            onProposal={setProposal}
            page={
              view === "feed"
                ? proposal
                  ? "Morning"
                  : tag
                    ? "#" + tag
                    : person
                      ? data.contacts.find((c) => c.author === person)?.name ||
                        "Author"
                      : savedOnly
                        ? "Saved"
                        : morning
                          ? "Morning"
                          : following
                            ? "Following"
                            : explore
                              ? "Explore"
                              : homeLabel
                : view[0].toUpperCase() + view.slice(1)
            }
            posts={view === "feed" ? filtered : []}
            selected={
              peek ??
              (view === "feed"
                ? (reading ?? visible.find((p) => p.id === selected))
                : undefined)
            }
            morning={view === "feed" && (morning || !!proposal)}
          />
        </Suspense>
      )}
      <Notifications toaster={toaster} />
    </div>
  );
}
