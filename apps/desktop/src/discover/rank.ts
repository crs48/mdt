import type { Post } from "../types";

export type Labels = {
  intents: string[];
  topics: string[];
  /** Verbatim fragments for inspecting a proposed label, never a model rationale. */
  evidence: Record<string, string>;
};
export type Ranked = {
  post: Post;
  labels: Labels;
  score: number;
  reasons: string[];
};
export type RankOptions = {
  self?: string;
  following?: string[];
  include?: string[];
  exclude?: string[];
  more?: string[];
  less?: string[];
  /** Private saves keyed by exact post ID, in epoch milliseconds. */
  saves?: Record<string, number>;
  learn?: boolean;
  labels?: Record<string, Labels>;
  now?: number;
  seed?: number;
  /** Enables replay of a separate, private archive sample. */
  includeSelf?: boolean;
};

// Conservative English cues. A single post can make several different moves.
// Unmatched text stays unclassified. These guesses never decide audience or safety.
const intents: Record<string, RegExp> = {
  ask: /\b(?:(?:can|could|would|does|has) (?:anyone|somebody|anybody)|anyone (?:know|have|got|tried|able to|here)|(?:can|could|would) you (?:help|lend|share|recommend|suggest|send|teach)|looking for|in search of|(?:i|we) need (?:a|an|some|help|your)|any (?:tips|advice|recommendations)|can i borrow)\b/i,
  question:
    /[?？]|\b(?:how (?:do|does|can|would|did)|what (?:is|are|if|would)|does anyone|who (?:is|can|wants)|why (?:is|are|do|does)|has anyone)\b/i,
  offer:
    /\b(?:(?:i|we) (?:can|could|will)|happy to|willing to|glad to|i['’]ll|we['’]ll) (?:lend|share|offer|help|give|show|teach|host|trade|send|donate|repair)\b|\b(?:free to a good home|giving away|(?:i|we) have a spare|available to help)\b/i,
  invitation:
    /\b(?:join (?:me|us)|you['’]re invited|invite you|come (?:to|over|along|sing|join|dance|meet|play|by|help)|who wants to|anyone (?:up for|want to)|open invitation|let['’]s (?:meet|gather))\b/i,
  promotion:
    /\b(?:buy now|promo code|use (?:my |this )?(?:promo |discount |referral )?code|pre[- ]?order|limited time|on sale|subscribe to my|sponsored by|sign up for|discount code|affiliate link)\b|\b\d{1,3}% off\b|#(?:ad|sponsored)\b/i,
  opinion:
    /\b(?:i (?:think|believe|feel like)|in my opinion|my take|hot take|imo|imho)\b/i,
  story:
    /\b(?:when i|we used to|i used to|i remember|my first|we tried|last (?:week|year|night)|years ago)\b/i,
  update:
    /\b(?:i just|we just|just (?:finished|started|launched|released|joined)|today i|today we|life update)\b/i,
  share:
    /\b(?:worth (?:reading|watching|listening to)|here['’]s (?:the|a)|sharing (?:my|this))\b/i,
};

const topics: Record<string, RegExp> = {
  community:
    /\b(?:community|communities|neighbou?rhood|mutual aid|collective|cooperative|commons)\b/i,
  housing:
    /\b(?:hous(?:e|es|ing)|co-?living|roommates?|landlord|rent|lease|apartment|shared home)\b/i,
  music:
    /\b(?:music|concert|band|songs?|choir|guitar|piano|sing(?:ing)?|handpan|drums?|musicians?)\b/i,
  film: /\b(?:films?|cinema|movies?|screening|projector|documentary)\b/i,
  art: /\b(?:art|artists?|painting|drawing|sketch|illustration|sculpture|photography|danc(?:e|ing))\b/i,
  books: /\b(?:books?|reading|novels?|poetry|literature|library)\b/i,
  writing: /\b(?:writing|essay|blog|newsletter|journaling|writers?)\b/i,
  "social media":
    /\b(?:social (?:media|networks?)|twitter|tweets?|mastodon|bluesky|fediverse|instagram)\b/i,
  "open source": /\b(?:open[ -]source|github|free software|foss)\b/i,
  ai: /\b(?:ai|llms?|artificial intelligence|machine learning|gpt\d*|chatgpt|claude|llama|codex|language models?)\b/i,
  software:
    /\b(?:software|coding|programming|typescript|javascript|developer|web dev|python|rust|sql|databases?|api|markdown)\b/i,
  design: /\b(?:design|interface|usability|typography|ux|ui|figma)\b/i,
  work: /\b(?:jobs?|career|workplace|hiring|team|coworkers?|office|startups?|founders?|entrepreneurship)\b/i,
  money:
    /\b(?:money|wealth|investing|finance|budget|bitcoin|income|dollars?|salary)\b/i,
  politics:
    /\b(?:politics|political|elections?|democracy|government|vot(?:e|ing)|president|congress)\b/i,
  philosophy:
    /\b(?:philosophy|philosophical|ethics|consciousness|epistemology|philosophers?)\b/i,
  spirituality:
    /\b(?:spiritual(?:ity)?|meditat(?:e|ion|ing)|buddhis[tm]|prayer|religion|yoga|mindfulness|ram dass)\b/i,
  relationships:
    /\b(?:relationships?|intimacy|marriage|dating|romantic|friendships?|friends|partnership)\b/i,
  family:
    /\b(?:family|parents?|parenting|children|kids|mother|father|sisters?|brothers?)\b/i,
  health:
    /\b(?:health|wellness|nutrition|exercise|fitness|sleep|therapy|mental health)\b/i,
  science:
    /\b(?:science|research|physics|biology|astronomy|scientists?|chemistry)\b/i,
  outdoors:
    /\b(?:nature|hiking|camping|gardens?|gardening|forest|mountains?|beach|outdoors)\b/i,
  food: /\b(?:cooking|recipes?|baking|dinner|food|vegan|vegetarian|restaurants?)\b/i,
  travel:
    /\b(?:travel(?:l?ing)?|visit(?:ing)?|trips?|flights?|backpacking|vacation)\b/i,
  repair: /\b(?:repair(?:ing)?|fixing|mending|sewing|took apart)\b/i,
};

// Ignore link destinations, imported mention aliases, embedded card metadata
// and content hashes. In particular, ?account= in an X alias isn't a question.
const quoteHeader = /^\[Quote\]\(mdt:\/\/post\/([a-f0-9]{64})\)\n\n/;
const displayHeader = /^<!--mdt-display:.*?-->\n\n/;
const url = /(?:https?|mdt):\/\/[^\s)]+/gi;
function body(post: Post) {
  return post.body.replace(quoteHeader, "").replace(displayHeader, "");
}
function prose(text: string) {
  return text
    .replace(url, " ")
    .replace(/@[\p{L}\p{N}_.-]+|media\/[a-f0-9]{64}/gu, " ");
}

function classifyText(post: Post, text: string, clean: string): Labels {
  const evidence: Record<string, string> = {};
  const match = (rules: Record<string, RegExp>) =>
    Object.keys(rules).filter((key) => {
      const found = clean.match(rules[key]);
      if (!found) return false;
      evidence[key] = found[0];
      return true;
    });
  // Fit even a long, multi-subject post into the local annotation cache.
  // The limit on evidence applies to the whole record. Intents take priority.
  const result = {
    intents: match(intents),
    topics: match(topics).slice(0, 16),
    evidence,
  };
  const interaction = post.metadata.interaction;
  if (!post.metadata.source && interaction?.kind === "question") {
    if (!result.intents.includes("question")) result.intents.push("question");
    evidence.question = Array.from(interaction.prompt).slice(0, 120).join("");
  }
  const link = /https?:\/\//i.exec(text);
  if (link && !result.intents.includes("share")) {
    result.intents.push("share");
    evidence.share = link[0];
  }
  if (Object.keys(evidence).length > 10) {
    const keep = [...result.intents, ...result.topics].slice(0, 10);
    result.evidence = Object.fromEntries(
      keep.map((key) => [key, evidence[key]]),
    );
  }
  return result;
}
export function classify(post: Post): Labels {
  const text = body(post);
  return classifyText(post, text, prose(text));
}

// Deliberately aggregate a fixed vocabulary. No raw archive fragments,
// unique names, URLs or handles pass into the suggested profile.
export function suggestInterests(posts: Post[], limit = 12) {
  const counts = new Map<string, number>();
  const seen = new Set<string>();
  for (const p of posts) {
    if (seen.has(p.id) || p.metadata.withdrawal) continue;
    seen.add(p.id);
    const text = prose(body(p));
    for (const [topic, re] of Object.entries(topics)) {
      if (re.test(text)) counts.set(topic, (counts.get(topic) ?? 0) + 1);
    }
  }
  return [...counts]
    .filter(([, count]) => count > 1)
    .map(([topic, count]) => ({ topic, count }))
    .sort((a, b) => b.count - a.count || a.topic.localeCompare(b.topic))
    .slice(0, Math.max(0, limit));
}

const words = (term: string) =>
  term
    .normalize("NFKC")
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]+/gu, " ")
    .trim();
const terms = (list: string[] = []) => [
  ...new Set(list.map(words).filter(Boolean)),
];

type Item = {
  post: Post;
  labels: Labels;
  include?: string;
  more?: string;
  less?: string;
};
const week = 7 * 24 * 60 * 60 * 1000;
function learnedTopics(
  items: Item[],
  saves: Record<string, number>,
  now: number,
) {
  // Keep the two newest saves per topic so a post never boosts itself. One
  // relevant save is enough. Repeated saves cannot overwhelm explicit choices.
  const byTopic = new Map<string, { id: string; value: number }[]>();
  for (const { post, labels } of items) {
    const age = now - saves[post.id];
    if (!(age >= 0 && age < 4 * week)) continue;
    const value = Math.round(100 * 0.5 ** (age / week)) / 100;
    for (const topic of labels.topics) {
      const recent = byTopic.get(topic) ?? [];
      recent.push({ id: post.id, value });
      recent.sort((a, b) => b.value - a.value);
      byTopic.set(topic, recent.slice(0, 2));
    }
  }
  return byTopic;
}

// A trusted contact must actually have a public post or reference in this
// batch. Following someone never turns a same-name account into a connection.
const repost = /^\[Repost\]\(mdt:\/\/post\/([a-f0-9]{64})\)$/;
const reaction =
  /^\[(?:Like|Bookmark)\]\(mdt:\/\/post\/[a-f0-9]{64}(?:\/[a-f0-9]{64}){0,2}\)$/;
function introductions(items: Item[], following: Set<string>) {
  const authors = new Map(items.map(({ post: p }) => [p.id, p.metadata]));
  const reasons = new Map<string, string>();
  for (const { post: p } of items) {
    const m = p.metadata;
    if (m.source) continue;
    const quote = quoteHeader.exec(p.body);
    const id = m.reply_to ?? quote?.[1] ?? repost.exec(p.body)?.[1];
    if (!id) continue;
    const target = authors.get(id);
    if (!target || target.author === m.author) continue;
    if (following.has(m.author)) {
      reasons.set(
        id,
        `${m.name || "Someone you follow"} ${m.reply_to ? "replied to" : quote ? "quoted" : "reposted"} this`,
      );
    }
    if (following.has(target.author) && (m.reply_to || quote)) {
      reasons.set(
        p.id,
        `${m.reply_to ? "Reply to" : "Quote of"} ${target.name || "someone you follow"}`,
      );
    }
  }
  return reasons;
}

function shuffled<T>(items: T[], seed: number) {
  const result = items.slice();
  let state = seed >>> 0;
  for (let i = result.length - 1; i > 0; i--) {
    state = (Math.imul(1664525, state) + 1013904223) >>> 0;
    const j = Math.floor(((i + 1) * state) / 0x100000000);
    [result[i], result[j]] = [result[j], result[i]];
  }
  return result;
}

// Resolve nested replies once, including parents who are already followed.
// A missing parent still groups its direct replies. Avoid recursive stack growth
// on a long imported conversation, and stop at any malformed cycle.
function threadsIn(items: Item[]) {
  const parent = new Map<string, string>();
  for (const { post } of items) {
    const id = post.metadata.reply_to ?? post.metadata.revision?.root;
    if (id) parent.set(post.id, id);
  }
  const known = new Map<string, string>();
  return ({ post }: Ranked) => {
    let id = post.id;
    const path = new Set<string>();
    while (parent.has(id) && !known.has(id) && !path.has(id)) {
      path.add(id);
      id = parent.get(id)!;
    }
    const root = known.get(id) ?? id;
    for (const child of path) known.set(child, root);
    return root;
  };
}

// Defer repetitive authors and threads to the next group of ten. Keep all
// results even for a replay where every post has the same author.
function diverse(sorted: Ranked[], thread: (item: Ranked) => string) {
  const groups: Ranked[][] = [];
  const authors = new Map<string, { group: number; count: number }>();
  const threads = new Map<string, number>();
  let firstOpen = 0;
  for (const item of sorted) {
    const id = item.post.metadata.author;
    const prior = authors.get(id);
    const root = thread(item);
    let group = Math.max(
      firstOpen,
      prior ? prior.group + Number(prior.count >= 2) : 0,
      (threads.get(root) ?? -1) + 1,
    );
    while (groups[group]?.length === 10) group++;
    authors.set(id, {
      group,
      count: prior?.group === group ? prior.count + 1 : 1,
    });
    threads.set(root, group);
    (groups[group] ??= []).push(item);
    while (groups[firstOpen]?.length === 10) firstOpen++;
  }
  return groups.flat();
}

// Input must already be verified, block/withdrawal-filtered, and eligible for
// discovery. No profile or save history is transmitted, written or mutated.
export function rank(posts: Post[], options: RankOptions = {}) {
  const following = new Set(options.following);
  const include = terms(options.include),
    exclude = terms(options.exclude);
  const more = terms(options.more),
    less = terms(options.less);
  const items: Item[] = [];
  const seen = new Set<string>();
  for (const post of posts) {
    if (
      seen.has(post.id) ||
      post.metadata.withdrawal ||
      reaction.test(post.body)
    )
      continue;
    seen.add(post.id);
    const text = body(post),
      clean = prose(text);
    const labels = options.labels?.[post.id] ?? classifyText(post, text, clean);
    const tags = new Set([...labels.intents, ...labels.topics].map(words));
    const line = " " + words(clean) + " ";
    const matches = (term: string) =>
      tags.has(term) || line.includes(" " + term + " ");
    if (exclude.some(matches)) continue;
    items.push({
      post,
      labels,
      include: include.find(matches),
      more: more.find(matches),
      less: less.find(matches),
    });
  }

  const intros = introductions(items, following);
  const learned = options.learn
    ? learnedTopics(items, options.saves ?? {}, options.now ?? Date.now())
    : undefined;
  const rows: Ranked[] = [];
  for (const { post, labels, include, more, less } of items) {
    const author = post.metadata.author;
    if (
      repost.test(post.body) ||
      (!options.includeSelf &&
        (author === options.self || following.has(author)))
    )
      continue;
    let score = 0;
    const reasons: string[] = [];
    function add(points: number, reason: string) {
      score += points;
      reasons.push(`${reason} (${points > 0 ? "+" : ""}${points})`);
    }
    if (less) add(-8, `Less ${less}`);
    else if (more) add(6, `More ${more}`);
    else if (include) add(4, `Interest in ${include}`);
    const intro = intros.get(post.id);
    if (intro) add(2, intro);
    let best = 0,
      related = "";
    for (const topic of labels.topics) {
      const save = learned?.get(topic)?.find((s) => s.id !== post.id);
      if (save && save.value > best) {
        best = save.value;
        related = topic;
      }
    }
    if (best) add(best, `Recent private save about ${related}`);
    if (!reasons.length) reasons.push("Recent post in this sample");
    rows.push({ post, labels, score: Math.round(score * 100) / 100, reasons });
  }
  rows.sort(
    (a, b) =>
      b.score - a.score ||
      b.post.metadata.created_at - a.post.metadata.created_at ||
      a.post.id.localeCompare(b.post.id),
  );
  const thread = threadsIn(items);
  const forYou = [
    ...diverse(
      rows.filter((r) => r.score >= 0),
      thread,
    ),
    ...diverse(
      rows.filter((r) => r.score < 0),
      thread,
    ),
  ];
  const around = forYou.filter((r) => intros.has(r.post.id));
  const surprise = shuffled(
    rows.filter((r) => r.score >= 0),
    options.seed ?? 0,
  ).sort((a, b) => Number(a.score > 0) - Number(b.score > 0));

  const people = new Map<
    string,
    { author: string; name: string; posts: Ranked[] }
  >();
  for (const item of rows) {
    const { author, name, source } = item.post.metadata;
    // Imported posts are signed by the importing profile. A local Community
    // Archive fixture has its own isolated key space for the original writers.
    const community =
      source?.platform === "community-archive" && author.startsWith("ca:");
    if (
      item.score <= 0 ||
      author === options.self ||
      following.has(author) ||
      (source && !community)
    )
      continue;
    const candidate = people.get(author) ?? { author, name, posts: [] };
    if (
      candidate.posts.length < 2 &&
      candidate.posts.every((p) => thread(p) !== thread(item))
    )
      candidate.posts.push(item);
    people.set(author, candidate);
  }
  return {
    forYou,
    around,
    surprise,
    people: [...people.values()].filter((person) => person.posts.length === 2),
  };
}
