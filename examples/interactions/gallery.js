// Offline, in-memory product examples. No account, model, or native bridge.
"use strict";
const $ = (id) => document.getElementById(id);
const esc = (value) =>
  String(value)
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");
const icons = {
  queue: "M5 3h14M5 21h14M7 3v4l5 5-5 5v4M17 3v4l-5 5 5 5v4",
  layout: "M3 4h18v16H3zM3 10h18M10 10v10",
  pick: "M12 3a9 9 0 1 0 .01 0M12 9a3 3 0 1 0 .01 0",
  multi: "M20 12v6q0 3-3 3H6q-3 0-3-3V6q0-3 3-3h9M8 11l4 4 9-10",
  thread: "M4 5q0-2 2-2h12q2 0 2 2v10q0 2-2 2H9l-5 4zM8 8h8m-8 4h5",
  text: "M3 5h18M3 10h12M3 15h18M3 20h9",
  pair: "M3 7h17l-4-4M21 17H4l4 4",
  report: "M4 20V9M9 20V4M14 20v-6M19 20V7",
  history: "M3 4v6h6M3 10a9 9 0 1 1 2 8M12 7v5l3 2",
  social: "M12 20 3 11C-2 3 8 0 12 7c4-7 14-4 9 4z",
  edit: "M5 20h14M4 16l1-5 10-9 4 4L9 16zM12 5l4 4",
  confidence: "M4 20h17M4 20V4M8 15h1m2-5h1m5-4h1m-2 8h1",
  budget: "M3 7h7m4 0h7M3 17h12m4 0h2M10 4v6m8 4v6",
  rank: "M5 6h14M5 12h10M5 18h6",
  schedule:
    "M4 6q0-2 2-2h12q2 0 2 2v14H4zM4 10h16M8 2v5m8-5v5M9 14h1m4 0h1M9 17h1",
  custom: "M7 6l-6 6 6 6m10-12 6 6-6 6M14 3l-4 18",
  left: "M15 5l-7 7 7 7",
  right: "M9 5l7 7-7 7",
  down: "M5 9l7 7 7-7",
  up: "M5 15l7-7 7 7",
  dots: "M4 5h.1m6 0h.1m6 0h.1M4 12h.1m6 0h.1M4 19h.1m6 0h.1m6 0h.1m5 0h.1",
  bars: "M4 5h16M4 12h8M4 19h13",
  table: "M3 4h18v16H3zM3 10h18M3 15h18M14 4v16",
};
const icon = (key) =>
  `<svg class="ico" aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="${key === "dots" ? 3 : 1.7}" stroke-linejoin="round" stroke-linecap="round"><path d="${icons[key]}"/></svg>`;
const groups = ["In MDT", "Workspace preview", "Concepts"];
const pages = [
  [
    "pick",
    0,
    "Pick one",
    "What should we do with the empty shop?",
    "Our block has a storefront to share. Choose the one idea you most want to see happen.",
    "This demo updates immediately. In Home, a choice opens a draft. Publishing a revision replaces your vote. Each signing key gets one current answer.",
  ],
  [
    "multi",
    0,
    "Pick several",
    "What could you help with?",
    "Opening a shared space will take more than one set of skills. Select everything you could contribute.",
    "Each percentage uses the number of respondents. The percentages can add up to more than 100%.",
  ],
  [
    "text",
    0,
    "Written answers",
    "What would bring you back every week?",
    "A specific memory, a habit, or something you wish existed nearby.",
    "Featuring changes where the answer appears on your profile. Published answers are public either way.",
  ],
  [
    "queue",
    0,
    "Answer queue",
    "What do you think before seeing the results?",
    "Answer at your own pace. Skip a question and return to it when you’re ready. Other answers stay out of sight.",
    "In Questions → To answer, Publish & next signs a public answer. Nothing in this demo is published.",
  ],
  [
    "thread",
    0,
    "Posts & threads",
    "How does a decision fit inside a conversation?",
    "A post can hold Markdown, media, math or a Mermaid diagram. A question can branch from it, and every answer can have its own discussion.",
    "In MDT, each published reply is a separate signed file with a link to its parent. Comments never count as votes.",
  ],
  [
    "pair",
    0,
    "Profile comparison",
    "What do you and Mira have in common?",
    "Compare exact shared questions. Missing answers and written responses stay distinct from matching choices.",
    "The public profile separates Answers, Questions asked and Featured. This example shows the comparison view.",
  ],
  [
    "report",
    0,
    "Poll reports",
    "What changes when two peers compare counts?",
    "Each device can have a different subset of the conversation. Choose a peer’s snapshot to compare with your local tally.",
    "An MDT signature authenticates the signer. It cannot establish coverage or accuracy. These simulated reports carry no real signatures.",
  ],
  [
    "history",
    0,
    "Revise & withdraw",
    "What if you change your mind?",
    "Follow the history of your first poll answer. Each edit replaces its contribution to the tally, while preserving the original record.",
    "MDT can merge competing edits and exclude unresolved answers. Withdrawal cannot erase other people’s copies.",
  ],
  [
    "custom",
    0,
    "Vibe views",
    "What should your results look like?",
    "Vibe accepts your own HTML, CSS and JavaScript, or a view drafted by a model. You choose when to open a read-only preview.",
    "Vibe offers an editable source view, an isolated preview and HTML export. The visual editor and chart switcher are gallery prototypes.",
  ],
  [
    "social",
    1,
    "Social actions",
    "How would you share this invitation?",
    "Try a like, a repost, a quote or a bookmark. Notice which actions leave a public record.",
    "These social actions are present in this workspace’s desktop changes. Try them on sample data here.",
  ],
  [
    "edit",
    1,
    "Write together",
    "How could two neighbors draft one post?",
    "Switch between two writers to simulate adding lines to the same invitation. The host signs the final post with line credits.",
    "The host signs the final post. Guest names are self-reported. This demo simulates both writers locally.",
  ],
  [
    "layout",
    1,
    "Post layouts",
    "Can the same post feel different?",
    "Give a post a custom layout name and choose a built-in style. See one invitation interpreted four ways.",
    "These previews illustrate the workspace’s supported styles. A layout name carries no executable code. Use Vibe for custom behavior.",
  ],
  [
    "confidence",
    2,
    "Confidence & stance",
    "Should we sign a one-year lease?",
    "You can favor a lease and still feel uncertain. Try changing your confidence without changing your stance.",
    "Today a pick-one scale and a written explanation work. Storing confidence separately and plotting it as a second axis would be new.",
  ],
  [
    "rank",
    2,
    "Ranked choices",
    "What’s your second choice?",
    "Move the ideas into preference order. Compare the points with the first-choice votes to find a compromise.",
    "This prototype gives 3, 2, 1 and 0 points from first to last. The highest point total wins. A tie stays visible.",
  ],
  [
    "budget",
    2,
    "Allocate 100 points",
    "How should we divide a shared budget?",
    "Support several ideas at different strengths. Move points out of one category before increasing another.",
    "Every respondent has the same 100 points. The group view includes your allocation once all 100 points are assigned.",
  ],
  [
    "schedule",
    2,
    "Availability",
    "When can everyone meet?",
    "Choose as many time slots as you like. The heatmap shows where the group overlaps.",
    "A multi-choice poll already supports labeled slots. Calendar semantics and this interactive heatmap are proposed extensions.",
  ],
].map(([id, group, label, title, description, foot]) => ({
  id,
  group,
  label,
  title,
  description,
  foot,
}));
const ideas = [
  "Print studio",
  "Community kitchen",
  "Reading room",
  "Repair café",
];
const tasks = [
  "Teach a class",
  "Set up the space",
  "Host a shift",
  "Bring tools",
];
const peerCounts = [9, 6, 5, 3];
const samples = [
  [0, 2, 1, 3],
  [0, 1, 3, 2],
  [0, 3, 2, 1],
  [2, 1, 3, 0],
  [1, 2, 3, 0],
  [2, 3, 1, 0],
  [3, 2, 1, 0],
];
const colors = { iris: "#b3b0ff", jade: "#8bdaba", amber: "#ffc392" };
const fresh = () => ({
  single: -1,
  many: [],
  record: [],
  note: "",
  feature: true,
  reply: "",
  written: "",
  comments: [],
  draft: "",
  line: "",
  layout: "Poster",
  layoutName: "block.club/invitation",
  pending: [0, 1, 2],
  skipped: [],
  answers: [],
  compare: "All",
  peer: 0,
  social: new Set(),
  quote: "",
  lines: [
    ["Mira", "The shop is ours for a month."],
    ["Eli", "Come by on Saturday for the first open house."],
  ],
  writer: "Mira",
  views: {},
  rank: [0, 1, 2, 3],
  points: [15, 35, 30, 20],
  times: new Set([1, 6, 10]),
  stance: 4,
  certainty: 65,
  condition: "",
  custom: {
    display: "bars",
    hue: "iris",
    sort: false,
    heading: "Our neighborhood vote",
  },
});
let state = fresh(),
  page,
  currentChart,
  studioChart;
const nav = () =>
  groups
    .map(
      (g, i) =>
        `<h3>${g}</h3>` +
        pages
          .filter((p) => p.group === i)
          .map(
            (p) =>
              `<button data-go="${p.id}" aria-current="${p === page}">${icon(p.id)}${p.label}</button>`,
          )
          .join(""),
    )
    .join("");
const by = (name, detail = "") =>
  `<div class="byline"><span class="avatar ${name === "You" ? "you" : ""}">${esc(name[0])}</span><strong>${esc(name)}</strong>${esc(detail)}</div>`;
const reply = (who, text, detail = "") =>
  `<div class="reply">${by(who, detail)}<p>${esc(text)}</p></div>`;
const row = (title, trailing = "") =>
  `<div class="row"><h2>${title}</h2><div class="space"></div>${trailing}</div>`;
const hint = (text) => `<p class="hint">${text}</p>`;
const badge = (label, body) =>
  `<div class="note"><strong>${label}</strong><p>${body}</p></div>`;
const switcher = (key, choices, current) =>
  `<div class="switch">${choices.map((value) => `<button data-${key}="${value}" aria-pressed="${current === value}">${value}</button>`).join("")}</div>`;
const navigation = (n) =>
  pages[(pages.indexOf(page) + n + pages.length) % pages.length];
function goto(id) {
  const navigating = Boolean(page);
  page = pages.find((p) => p.id === id) || pages[0];
  document.title = page.label + " · MDT interaction gallery";
  $("mobile").value = page.id;
  $("rail").innerHTML = nav();
  $("position").textContent =
    String(pages.indexOf(page) + 1).padStart(2, "0") + " / " + pages.length;
  $("crumb").innerHTML =
    `<span data-level="${page.group}">${groups[page.group]}</span> / ${page.label}`;
  $("foot").textContent = page.foot;
  $("continue").innerHTML = `${navigation(1).label} ${icon("right")}`;
  $("stage").innerHTML =
    `<div class="enter"><h1 tabindex="-1">${page.title}</h1><p class="lead">${page.description}</p><div class="panes"><section class="panel" id="controls" tabindex="-1"></section><section class="panel" id="result" tabindex="-1"></section></div></div>`;
  render();
  if (navigating) document.querySelector("h1").focus({ preventScroll: true });
  window.scrollTo(0, 0);
}
const jump = (text, to) =>
  `<button class="jump" data-scroll="${to}">${text} ${icon(to === "result" ? "down" : "up")}</button>`;
const viewKinds = ["bars", "dots", "table"];
const pollData = () => ({
  label: "respondents",
  n: 23 + Number(state.single >= 0),
  names: ideas,
  values: peerCounts.map((v, i) => v + Number(state.single === i)),
  unit: "votes",
});
function options(names, selected, kind, field) {
  return names
    .map(
      (name, i) =>
        `<label class="pick"><input type="${kind}" name="${field}" value="${i}" ${selected.includes(i) ? "checked" : ""}>${esc(name)}</label>`,
    )
    .join("");
}
function calculate(chart) {
  return chart.names.map((name, i) => {
    const value = chart.values[i];
    return {
      name,
      value,
      pct: chart.n ? Math.round((100 * value) / chart.n) : 0,
    };
  });
}
function graph(chart, mode, sort = false) {
  const entries = calculate(chart);
  if (sort) entries.sort((a, b) => b.value - a.value);
  const show = (e) =>
    chart.unit === "points" ? e.value + " pts" : e.pct + "%";
  if (mode === "table")
    return `<table><thead><tr><th>Option</th><th>${chart.unit === "points" ? "Points" : "Count"}</th><th>Share</th></tr></thead><tbody>${entries.map((e) => `<tr><td>${esc(e.name)}</td><td>${e.value}</td><td>${e.pct}%</td></tr>`).join("")}</tbody></table>`;
  return `<div class="bars">${entries.map((e) => `<div><div class="caption"><span>${esc(e.name)}</span><em>${chart.unit === "points" ? e.pct + "%" : e.value + " / " + chart.n}</em><b>${show(e)}</b></div><div class="track ${mode}" aria-hidden="true"><i style="width:${(100 * e.value) / Math.max(1, chart.n)}%"></i></div></div>`).join("")}</div>`;
}
function chartPanel(chart, detail, heading = "Live results") {
  currentChart = chart;
  const mode = state.views[page.id] || "bars";
  return (
    row(
      heading,
      `<div class="switch">${viewKinds.map((v) => `<button data-mode="${v}" title="${v}" aria-label="Show ${v}" aria-pressed="${v === mode}">${icon(v)}</button>`).join("")}</div>`,
    ) +
    `<div class="metric" role="status"><strong>${chart.n}</strong>${chart.label}</div>${graph(chart, mode)}
 <div class="footrow"><small>${detail}</small><button class="remix" title="Gallery prototype · Create a standalone snapshot" data-action="remix">${icon("custom")} Customize</button></div>`
  );
}
const days = ["Thu", "Fri", "Sat", "Sun"],
  hours = ["9 am", "1 pm", "6 pm"];
const slotName = (i) => days[i % 4] + " " + hours[Math.floor(i / 4)];
function heatmap(input) {
  const counts = [2, 4, 7, 5, 3, 7, 6, 4, 5, 3, 7, 5].map(
    (v, i) => v + Number(state.times.has(i)),
  );
  const total = 8 + Number(state.times.size > 0);
  const best = Math.max(...counts);
  const cells = hours
    .map(
      (h, y) =>
        `<small>${h}</small>` +
        days
          .map((d, x) => {
            const i = y * 4 + x,
              n = counts[i],
              on = state.times.has(i);
            return input
              ? `<button class="cell" data-slot="${i}" aria-pressed="${on}" aria-label="${slotName(i)}">${on ? "✓" : "+"}</button>`
              : `<span class="cell" style="--v:${Math.pow(n / total, 1.6)}" title="${slotName(i)} · ${n} of ${total}">${n}</span>`;
          })
          .join(""),
    )
    .join("");
  const bestSlots = counts
    .flatMap((n, i) => (n === best ? [slotName(i)] : []))
    .join(", ");
  return (
    `<div class="heat"><span></span>${days.map((d) => `<small>${d}</small>`).join("")}${cells}</div>` +
    (input
      ? hint(state.times.size + " selected · Local time")
      : `<div style="margin-top:22px">${badge(best + " of " + total + " can attend", bestSlots)}</div>`)
  );
}
function plot() {
  const dots = [
    [1, 80],
    [1, 46],
    [2, 60],
    [2, 45],
    [2, 20],
    [3, 35],
    [3, 75],
    [4, 30],
    [4, 91],
    [4, 56],
    [5, 80],
    [5, 95],
    [5, 40],
    [state.stance, state.certainty],
  ];
  return `<svg class="plot" viewBox="0 0 340 228" role="img" aria-label="Confidence by stance for 14 example participants, including your response."><g fill="#a8a9b7" font-size="11">
 ${[0, 25, 50, 75, 100].map((v) => `<text x="30" y="${193 - v * 1.64}" text-anchor="end">${v}%</text><path stroke="#ffffff16" d="M40 ${189 - v * 1.64}H326"/>`).join("")}
 ${["No", "Lean no", "Unsure", "Lean yes", "Yes"].map((n, i) => `<text x="${58 + 62 * i}" y="215" text-anchor="middle">${n}</text>`).join("")}
 </g>${dots.map(([x, y], i) => `<circle cx="${58 + (x - 1) * 62 + (i === dots.length - 1 ? 0 : i % 2 ? 7 : -7)}" cy="${189 - y * 1.64}" r="${i === dots.length - 1 ? 8 : 5}" fill="${i === dots.length - 1 ? "#8bdaba" : "#afacff"}" stroke="#1a1b1f" stroke-width="2"><title>${i === dots.length - 1 ? "You · " : ""}${x} of 5 · ${y}% confident</title></circle>`).join("")}</svg>`;
}
const peers = [
  { name: "Mira", n: 27, values: [9, 11, 4, 3], time: "12 minutes ago" },
  { name: "Eli", n: 14, values: [3, 4, 1, 6], time: "Yesterday" },
];
const prompts = [
  [
    "How often would you visit?",
    ["Once a month", "Most weeks", "Almost every day"],
  ],
  ["Should we open on weekdays?", ["Yes", "Weekends only", "Unsure"]],
  ["Would you volunteer to host?", ["Yes", "With a friend", "Maybe later"]],
];
const confidenceLabels = ["No", "Lean no", "Unsure", "Lean yes", "Yes"];
const comparison = () =>
  [
    ["What should we do with the shop?", ideas[state.single] || "", ideas[0]],
    [
      "What could you help with?",
      state.many.map((i) => tasks[i]).join(", "),
      "Teach a class, Host a shift",
    ],
    [
      "What would bring you back every week?",
      state.written,
      "A Sunday morning repair club.",
    ],
    ["When do you have the most energy?", "Early mornings", "Early mornings"],
    ["How would you like to meet?", "In person", "A mix of both"],
  ].map(([q, you, mira], i) => ({
    q,
    you,
    mira,
    kind: !you
      ? "Only one"
      : i === 2
        ? "Written"
        : you === mira
          ? "Same"
          : "Different",
    link: ["pick", "multi", "text"][i],
  }));
function form() {
  const s = state;
  switch (page.id) {
    case "pick":
    case "multi": {
      const one = page.id === "pick",
        input = one ? [s.single] : s.many;
      return (
        row(
          "Your answer",
          `<small>${one ? "One choice" : "Multiple choices"}</small>`,
        ) +
        `<fieldset aria-label="Options">${options(one ? ideas : tasks, input, one ? "radio" : "checkbox", "vote")}</fieldset>
   <div class="actions">${jump("View results", "result")}<small class="desktop-tip">${one ? "Try another choice to revise." : "Try two or more."}</small><button data-action="clear">Clear</button></div>` +
        (one
          ? `<textarea aria-label="Explain your choice" style="margin-top:18px" placeholder="Why this idea? (optional)" data-field="note" maxlength="800">${esc(s.note)}</textarea>`
          : "")
      );
    }
    case "text":
      return (
        row("Your answer") +
        `<textarea rows="5" maxlength="600" data-field="reply" aria-label="Write your answer" placeholder="I’d come back for…">${esc(s.reply)}</textarea><div class="actions"><label><input type="checkbox" data-field="feature" ${s.feature ? "checked" : ""}> Feature on profile</label><div class="space"></div><button class="primary" data-action="write">${s.written ? "Edit answer" : "Add answer"}</button></div>` +
        hint("Your sample answer will also appear in Profile comparison.")
      );
    case "queue": {
      const prompt = prompts[s.pending[0]];
      return prompt
        ? row("Next question", `<small>${s.pending.length} remaining</small>`) +
            `<p class="headline" style="margin-bottom:16px">${prompt[0]}</p><fieldset aria-label="Your answer">${options(prompt[1], [], "radio", "quick")}</fieldset><div class="actions"><button data-action="skip">Skip</button><div class="space"></div><button data-action="answer" class="primary" disabled>Answer & next</button></div>`
        : row(
            s.skipped.length
              ? "You’ve reached the end"
              : "You’re all caught up",
          ) +
            hint(
              s.skipped.length
                ? "You can return to the prompts you set aside."
                : "You’ve answered all three questions in this set.",
            ) +
            `<div class="actions">${s.skipped.length ? '<button class="primary" data-action="revisit">Revisit skipped</button>' : '<button data-action="restart">Try again</button>'}</div>`;
    }
    case "layout":
      return (
        row("Presentation") +
        `<label>Layout name<input type="text" style="margin:8px 0 20px" data-field="layoutName" maxlength="104" value="${esc(s.layoutName)}"></label><div class="stack">${["Default", "Article", "Poem", "Poster"].map((v) => `<button class="border" data-layout="${v}" aria-pressed="${s.layout === v}">${v}</button>`).join("")}</div>`
      );
    case "thread":
      return (
        row("Mira’s post") +
        by("Mira", "Host") +
        `<div class="headline">The shop is ours for a month.</div><p style="margin-top:8px">Bring a sketchbook and your ideas. We can try out the space this weekend.</p>
 <div class="nest"><div class="reply"><button class="remix" data-go="pick">Poll · Choose a use for the shop ${icon("right")}</button></div><div class="nest">${reply("Eli", "Repair café · Can we open early on Sunday?", "Poll answer")}</div></div>
 <div class="actions"><button data-action="comment">Reply to Eli</button><button data-go="multi">Open follow-up poll</button></div>`
      );
    case "pair":
      return (
        row("You & Mira") +
        by("You", "Your sample profile") +
        by("Mira", "Studio host") +
        `<div class="stack">${["All", "Same", "Different", "Written", "Only one"].map((k) => `<button class="border" data-filter="${k}" aria-pressed="${s.compare === k}">${k}<span class="space"></span>${comparison().filter((v) => k === "All" || v.kind === k).length}</button>`).join("")}</div>` +
        hint("Answer the first three prompts to see your comparison update.")
      );
    case "report":
      return (
        row("Choose a snapshot") +
        `<div class="stack">${peers.map((p, i) => `<button class="border" data-peer="${i}" aria-pressed="${s.peer === i}">${p.name} · ${p.n} people<span class="space"></span><small>${p.time}</small></button>`).join("")}</div>` +
        hint(
          "The same people might appear on both devices. Summing these reports would count some people twice.",
        ) +
        `<div class="actions"><button data-go="pick">Change my local vote</button></div>`
      );
    case "history":
      return (
        row("Your answer") +
        `<fieldset aria-label="Revise your vote">${options(ideas, [s.single], "radio", "vote")}</fieldset><div class="actions"><button data-action="clear" ${s.single < 0 ? "disabled" : ""}>Withdraw</button><button data-go="pick">View the tally</button></div>`
      );
    case "custom":
      return (
        row("Design a view") +
        `<p>Change the first poll’s presentation without altering a response. Save the aggregate-only HTML, or adapt it in Vibe.</p>
 <div class="actions"><button class="primary" data-action="remix">${icon("custom")} Customize & export</button></div>
 <div class="nest" style="margin-top:24px"><strong>Try a connected view</strong><p>Display one published poll report at a time. The example uses sample reports in a browser and reads public reports inside Vibe.</p>
 <div class="actions"><a class="button" href="../vibe/poll-reports.html" target="_blank" rel="noopener">Open poll reports ↗</a><a class="button" href="../vibe/poll-reports.html" download="poll-reports.html">Get HTML</a></div></div>`
      );
    case "social":
      return (
        row("Public post") +
        by("Eli", "From your feed") +
        `<p class="headline">Sunday at the shop. Bring something you’d like to fix.</p><div class="actions">${["Like", "Repost", "Save privately", "Public bookmark"].map((label) => `<button data-social="${label}" aria-pressed="${s.social.has(label)}">${label}</button>`).join("")}</div><textarea aria-label="Quote" id="quote" data-field="quote" placeholder="Add a comment to quote this…" maxlength="400" style="margin-top:20px">${esc(s.quote)}</textarea>`
      );
    case "edit":
      return (
        row(
          "Simulated writers",
          switcher("writer", ["Mira", "Eli"], s.writer),
        ) +
        `<textarea rows="4" id="line" data-field="line" maxlength="180" aria-label="Add a line" placeholder="Write as ${s.writer}…">${esc(s.line)}</textarea><div class="actions"><button class="primary" data-action="line">Add to draft</button><button data-action="undo">Undo last line</button></div>` +
        hint(
          "Line credits show who contributed each part. The host is responsible for publication.",
        )
      );
    case "confidence":
      return (
        row("Your position") +
        `<div class="scale">${confidenceLabels.map((n, i) => `<button data-stance="${i + 1}" aria-pressed="${s.stance === i + 1}" aria-label="${n}">${i + 1}</button>`).join("")}</div><div class="ends"><small>No</small><small>Yes</small></div>
 <div style="margin:28px 0"><label class="budget">Confidence<span id="conf">${s.certainty}%</span><input type="range" data-field="certainty" min="0" max="100" step="5" value="${s.certainty}"></label></div>
 <label>${s.stance < 3 ? "What would change your mind?" : s.stance === 3 ? "What’s still uncertain?" : "Under what conditions?"}<textarea data-field="condition" maxlength="340" style="margin-top:10px" placeholder="Only if…">${esc(s.condition)}</textarea></label>`
      );
    case "rank":
      return (
        row("Your preference order") +
        s.rank
          .map(
            (id, i) =>
              `<div class="rank"><small>${i + 1}</small><span>${ideas[id]}</span>${[-1, 1].map((dir) => `<button data-rank="${i}" data-dir="${dir}" aria-label="Move ${ideas[id]} ${dir < 0 ? "up" : "down"}" ${i + dir < 0 || i + dir >= ideas.length ? "disabled" : ""}>${icon(dir < 0 ? "up" : "down")}</button>`).join("")}</div>`,
          )
          .join("") +
        hint("Use the arrows to reorder your choices.")
      );
    case "budget":
      return (
        row("Your allocation", '<span id="balance" class="accent"></span>') +
        ideas
          .map(
            (name, i) =>
              `<label class="budget">${name}<span id="points-${i}">${s.points[i]}</span><input type="range" data-points="${i}" min="0" max="100" value="${s.points[i]}" step="1"></label>`,
          )
          .join("") +
        `<div class="actions"><button data-action="split">Split equally</button><button data-action="zero">Clear allocation</button></div>`
      );
    case "schedule":
      return (
        row("Your availability") +
        heatmap(true) +
        `<div class="actions"><button data-action="weekend">All weekend</button><button data-action="no-times">Clear</button></div>`
      );
  }
}
function result() {
  const s = state;
  currentChart = null;
  switch (page.id) {
    case "pick":
      return (
        chartPanel(
          pollData(),
          s.single === -1 ? "23 sample voters" : "Includes your vote",
        ) +
        (s.single >= 0 && s.note.trim()
          ? reply("You", s.note, ideas[s.single])
          : "")
      );
    case "multi":
      return chartPanel(
        {
          n: 10 + Number(s.many.length > 0),
          label: "respondents",
          names: tasks,
          values: [4, 8, 6, 3].map((n, i) => n + Number(s.many.includes(i))),
          unit: "votes",
          rule: "Multiple selections allowed",
        },
        "Share of respondents",
      );
    case "text":
      return (
        row("Public answers", `<small>${s.written ? 3 : 2} answers</small>`) +
        (s.written
          ? reply("You", s.written, s.publishedFeature ? "Featured" : "Public")
          : "") +
        reply("Mira", "A Sunday morning repair club.", "Featured") +
        reply(
          "Eli",
          "Someone to trade prints with. I’ve got a box of old type waiting for a good home.",
        )
      );
    case "queue":
      return (
        row("Your progress") +
        `<div class="metric"><strong>${s.answers.length} / 3</strong>answered</div><div class="track"><i style="width:${(100 * s.answers.length) / 3}%"></i></div>` +
        hint(s.skipped.length + " skipped · Results hidden") +
        s.answers
          .map(
            ([i, v]) =>
              `<div class="reply"><small>${prompts[i][0]}</small><p>${prompts[i][1][v]}</p></div>`,
          )
          .join("")
      );
    case "layout": {
      const valid = /^[a-z0-9][a-z0-9.-]{0,62}\/[a-z0-9][a-z0-9-]{0,39}$/.test(
        s.layoutName,
      );
      return (
        row("Feed preview") +
        by("Mira", valid ? s.layoutName : "Built-in style") +
        `<article class="invitation" data-style="${s.layout}"><strong>Open house</strong><p>One empty shop.<br>One month to make it ours.<br>Bring an idea to share.</p><small>Saturday · 10 am</small></article>` +
        (!valid
          ? hint("Use a name like block.club/invitation for a custom layout.")
          : "")
      );
    }
    case "thread":
      return (
        row("A reply to an answer") +
        reply(
          "Eli",
          "Repair café · Can we open early on Sunday?",
          "Poll answer",
        ) +
        `<div class="nest">${reply("Mira", "Yes, I’ll bring the keys.")}${s.comments.map((v) => reply("You", v)).join("")}</div><textarea id="comment" data-field="draft" maxlength="500" aria-label="Reply to Eli" placeholder="Write a reply…">${esc(s.draft)}</textarea><div class="actions"><button class="primary" data-action="post">Add reply</button></div>` +
        hint("This discussion leaves the poll count unchanged.")
      );
    case "pair": {
      const items = comparison().filter(
        (v) => s.compare === "All" || v.kind === s.compare,
      );
      return (
        row(s.compare + " · " + items.length) +
        (items.length
          ? items
              .map(
                (v) =>
                  `<div class="reply"><div class="row"><small class="${v.kind === "Same" ? "good" : "accent"}">${v.kind}</small><div class="space"></div>${v.link ? `<button data-go="${v.link}" class="remix">Open question ${icon("right")}</button>` : ""}</div><strong>${v.q}</strong><p style="margin-top:8px"><em>You</em> · ${esc(v.you || "No answer here")}</p><p><span style="color:var(--amber)">Mira</span> · ${esc(v.mira)}</p></div>`,
              )
              .join("")
          : hint("Nothing in this filter yet. Try answering more questions."))
      );
    }
    case "report": {
      const p = peers[s.peer],
        local = pollData();
      return (
        row("Separate tallies") +
        `<table><thead><tr><th>Choice</th><th>Here</th><th>${p.name}</th></tr></thead><tbody>${ideas.map((v, i) => `<tr><td>${v}</td><td>${local.values[i]}</td><td class="accent">${p.values[i]}</td></tr>`).join("")}<tr><td>Respondents</td><td><strong>${local.n}</strong></td><td class="accent">${p.n}</td></tr></tbody></table>` +
        hint(
          "Each column describes a different local collection. Neither is a global count.",
        )
      );
    }
    case "history":
      return (
        row("History · newest first") +
        (s.record.length
          ? s.record
              .slice()
              .reverse()
              .map(
                (v, i) =>
                  `<div class="reply"><small class="${!i ? "good" : ""}">${i ? "Earlier" : "Current"} · ${s.record.length - i}</small><p>${v < 0 ? "Withdrawn" : ideas[v]}</p></div>`,
              )
              .join("")
          : badge(
              "No answer yet",
              "Choose an option, change it, then withdraw it. The previous versions stay in this example.",
            )) +
        hint("Public respondents now · " + pollData().n)
      );
    case "custom":
      return (
        row("Result preview") +
        designMarkup(pollData(), s.custom) +
        hint("Sample data · Use Customize & export to change the design.")
      );
    case "social":
      return (
        row("Activity") +
        `<div class="stack">${badge("Public", esc([...s.social].filter((v) => v !== "Save privately").join(" · ") || "No public actions"))}${s.quote.trim() ? reply("You", s.quote + "\n↳ Sunday at the shop…", "Quote") : ""}${badge("Only on your device", s.social.has("Save privately") ? "In your private bookmarks" : "No private bookmark")}</div>`
      );
    case "edit":
      return (
        row("Shared draft") +
        s.lines.map(([n, t]) => reply(n, t)).join("") +
        hint("Host · Mira")
      );
    case "confidence":
      return (
        row("Stance × confidence") +
        plot() +
        `<div class="ends"><small class="good">● You · ${confidenceLabels[s.stance - 1]} · ${s.certainty}%</small><small class="accent">● 13 peers</small></div>` +
        (s.condition.trim() ? reply("You", s.condition) : "")
      );
    case "rank": {
      const votes = [...samples, s.rank];
      const values = ideas.map((_, i) =>
        votes.reduce((total, order) => total + 3 - order.indexOf(i), 0),
      );
      const first = ideas.map(
        (_, i) => votes.filter((order) => order[0] === i).length,
      );
      const leaders = (counts) =>
        ideas.filter((_, i) => counts[i] === Math.max(...counts)).join(" and ");
      const insight = `Most points · ${leaders(values)} (${Math.max(...values)})<br>Most first-place votes · ${leaders(first)} (${Math.max(...first)})`;
      return (
        chartPanel(
          {
            n: 6 * votes.length,
            label: "points · 8 people",
            names: ideas,
            values,
            unit: "points",
            rule: "3 / 2 / 1 / 0 scoring",
          },
          "3 / 2 / 1 / 0 scoring",
          "Ranked points",
        ) + hint(insight)
      );
    }
    case "budget": {
      const remaining = 100 - s.points.reduce((a, b) => a + b, 0);
      $("balance").textContent = remaining + " left";
      const names = ideas,
        values = [85, 140, 65, 110].map(
          (v, i) => v + (!remaining ? s.points[i] : 0),
        );
      return chartPanel(
        {
          n: remaining ? 400 : 500,
          label: "points · " + (remaining ? 4 : 5) + " people",
          names,
          values,
          unit: "points",
          rule: "100 per person",
        },
        remaining ? "Your draft is excluded" : "Includes your 100 points",
        "Group allocation",
      );
    }
    case "schedule":
      return row("People available") + heatmap(false);
  }
}
function draw() {
  const target = $("result");
  const previousDot = target.querySelector(".plot circle:last-child");
  const widths = [...target.querySelectorAll(".track i")].map(
    (n) => n.style.width,
  );
  target.innerHTML = result() + jump("Back to controls", "controls");
  if (!matchMedia("(prefers-reduced-motion: reduce)").matches) {
    const dot = target.querySelector(".plot circle:last-child");
    if (previousDot && dot) {
      const dx = previousDot.cx.baseVal.value - dot.cx.baseVal.value,
        dy = previousDot.cy.baseVal.value - dot.cy.baseVal.value;
      if (dx || dy)
        dot.animate(
          [
            { transform: `translate(${dx}px,${dy}px)` },
            { transform: "translate(0)" },
          ],
          { duration: 145, easing: "ease-out" },
        );
    }
    target.querySelectorAll(".track i").forEach((n, i) =>
      n.animate([{ width: widths[i] || "0%" }, { width: n.style.width }], {
        duration: 320,
        easing: "cubic-bezier(.16,.88,.3,1)",
      }),
    );
  }
}
function render() {
  const current = document.activeElement;
  const key = current?.getAttribute("aria-label");
  const field = current?.dataset;
  const jumps = {
    text: "View answers",
    queue: "Your progress",
    thread: "View replies",
    edit: "See draft",
    history: "View history",
    social: "View activity",
    custom: "View preview",
    layout: "View preview",
    pair: "Compare answers",
  };
  $("controls").innerHTML =
    form() +
    (["pick", "multi"].includes(page.id)
      ? ""
      : jump(jumps[page.id] || "View results", "result"));
  draw();
  if (key || field) {
    const restored = [...$("stage").querySelectorAll("button")].find((v) =>
      key
        ? v.getAttribute("aria-label") === key
        : field &&
          Object.keys(field).length &&
          Object.keys(field).every((k) => field[k] === v.dataset[k]),
    );
    restored?.focus({ preventScroll: true });
  }
}

function designMarkup(chart, settings) {
  return `<div class="design" style="--color:${colors[settings.hue]}">
 <h2>${esc(settings.heading || "Results")}</h2>
 <p class="hint">Sample data · ${chart.n} ${esc(chart.label)}${chart.rule ? " · " + esc(chart.rule) : ""}</p>
 ${graph(chart, settings.display, settings.sort)}</div>`;
}
// Keep the download self-contained, including when the gallery is opened via file://.
function snapshot(chart, settings) {
  return `<!doctype html>
<html lang="en">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'">
<title>${esc(settings.heading || "Results")}</title>
<style>
body { background:#131417;color:#f3f3f5;font:15px/1.55 system-ui,sans-serif;max-width:540px;margin:8vh auto;padding:20px;font-variant-numeric:tabular-nums;overflow-wrap:anywhere }
h2 { margin:0;line-height:1.25 }
p,em,th { color:#abadba;font-size:13px;font-style:normal;font-weight:400 }
p { margin:5px 0 28px }
.bars { display:grid;gap:20px }
.caption { display:flex;align-items:baseline;gap:12px;margin-bottom:6px }
.caption span { flex:1 }
.track { height:10px;background:#ffffff10;border-radius:3px }
.track i { display:block;height:100%;border-radius:3px;background:var(--color) }
.dots { mask-image:radial-gradient(ellipse 38% 44%,black 94%,transparent 100%);mask-size:calc(100% / 30) 100% }
table { width:100%;border-collapse:collapse }
td,th { text-align:right;padding:10px 0;border-bottom:1px solid #ffffff1a }
td:first-child,th:first-child { text-align:left }
td:last-child { color:var(--color) }
</style>
<body>${designMarkup(chart, settings)}</body>
</html>`;
}
function updateStudio() {
  const settings = {
    heading: $("heading").value,
    display: $("display").value,
    hue: $("hue").value,
    sort: $("sort").checked,
  };
  $("preview").innerHTML = designMarkup(studioChart, settings);
  $("code").value = snapshot(studioChart, settings);
  $("copy").textContent = "Copy HTML";
  if (page.id === "custom") {
    state.custom = settings;
    draw();
  }
}
function sourceVisible(show) {
  $("code").hidden = !show;
  $("source").textContent = show ? "Hide source" : "Show source";
  $("source").setAttribute("aria-expanded", String(show));
}
function customize() {
  studioChart = currentChart || pollData();
  const settings =
    page.id === "custom"
      ? state.custom
      : {
          heading: page.title,
          display: state.views[page.id] || "bars",
          hue: "iris",
          sort: false,
        };
  for (const id of ["heading", "display", "hue"]) $(id).value = settings[id];
  $("sort").checked = settings.sort;
  sourceVisible(false);
  updateStudio();
  $("studio").showModal();
  $("studio").scrollTop = 0;
}
$("studio").addEventListener("input", updateStudio);
$("close").onclick = () => $("studio").close();
$("source").onclick = () => sourceVisible($("code").hidden);
$("copy").onclick = async () => {
  try {
    await navigator.clipboard.writeText($("code").value);
    $("copy").textContent = "Copied";
  } catch {
    sourceVisible(true);
    $("code").select();
    $("copy").textContent = "Selected · copy now";
  }
};
$("save").onclick = () => {
  const a = document.createElement("a");
  a.href = URL.createObjectURL(
    new Blob([$("code").value], { type: "text/html;charset=utf-8" }),
  );
  a.download = "mdt-" + page.id + "-results.html";
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 15000);
};

let toastTimer;
function say(message) {
  clearTimeout(toastTimer);
  $("toast").textContent = message;
  toastTimer = setTimeout(() => ($("toast").textContent = ""), 2100);
}
function show(id) {
  if (location.hash === "#" + id) goto(id);
  else location.hash = id;
}
$("mobile").innerHTML = groups
  .map(
    (g, i) =>
      `<optgroup label="${g}">${pages
        .filter((p) => p.group === i)
        .map((p) => `<option value="${p.id}">${p.label}</option>`)
        .join("")}</optgroup>`,
  )
  .join("");
$("mobile").onchange = (e) => show(e.target.value);
$("prev").innerHTML = icon("left");
$("next").innerHTML = icon("right");
$("prev").onclick = () => show(navigation(-1).id);
$("next").onclick = $("continue").onclick = () => show(navigation(1).id);
$("reset").onclick = () => {
  state = fresh();
  goto(page.id);
  say("Sample data reset");
};
window.addEventListener("hashchange", () => {
  $("studio").close();
  goto(location.hash.slice(1));
});
function vote(choice) {
  if (choice === state.single) return;
  state.single = choice;
  state.record.push(choice);
}
function toggle(set, value) {
  if (set.has(value)) set.delete(value);
  else set.add(value);
}
$("stage").addEventListener("input", (e) => {
  const target = e.target,
    d = target.dataset;
  if (target.name === "quick") {
    document.querySelector("[data-action=answer]").disabled = false;
    return;
  }
  if (target.name === "vote") {
    if (page.id === "multi")
      state.many = [...document.querySelectorAll("[name=vote]:checked")].map(
        (v) => Number(v.value),
      );
    else vote(Number(target.value));
  } else if (d.field) {
    state[d.field] =
      target.type === "checkbox"
        ? target.checked
        : target.type === "range"
          ? target.valueAsNumber
          : target.value;
    if (d.field === "certainty") $("conf").textContent = state.certainty + "%";
    if (["reply", "feature", "draft", "line"].includes(d.field)) return;
  } else if (d.points !== undefined) {
    const i = Number(d.points),
      other = state.points.reduce(
        (sum, v, index) => sum + (index === i ? 0 : v),
        0,
      );
    const updated = Math.min(100 - other, target.valueAsNumber);
    target.value = updated;
    state.points[i] = updated;
    $("points-" + i).textContent = updated;
  } else return;
  draw();
});
document.addEventListener("click", (e) => {
  const button = e.target.closest("button");
  if (!button || button.disabled) return;
  const d = button.dataset,
    s = state;
  if (d.go) return show(d.go);
  if (d.scroll) {
    $(d.scroll).focus({ preventScroll: true });
    return $(d.scroll).scrollIntoView({
      behavior: matchMedia("(prefers-reduced-motion: reduce)").matches
        ? "instant"
        : "smooth",
      block: "start",
    });
  }
  if (d.mode) s.views[page.id] = d.mode;
  else if (d.filter) s.compare = d.filter;
  else if (d.peer !== undefined) s.peer = Number(d.peer);
  else if (d.layout) s.layout = d.layout;
  else if (d.writer) s.writer = d.writer;
  else if (d.stance) s.stance = Number(d.stance);
  else if (d.social) toggle(s.social, d.social);
  else if (d.slot !== undefined) toggle(s.times, Number(d.slot));
  else if (d.rank !== undefined) {
    const i = Number(d.rank),
      j = i + Number(d.dir);
    [s.rank[i], s.rank[j]] = [s.rank[j], s.rank[i]];
    render();
    const dir = j === 0 ? 1 : j === s.rank.length - 1 ? -1 : Number(d.dir);
    document
      .querySelector(`[data-rank="${j}"][data-dir="${dir}"]`)
      ?.focus({ preventScroll: true });
    return;
  } else
    switch (d.action) {
      case "answer": {
        const choice = document.querySelector("[name=quick]:checked");
        if (!choice) return;
        s.answers.push([s.pending.shift(), Number(choice.value)]);
        break;
      }
      case "skip":
        s.skipped.push(s.pending.shift());
        break;
      case "revisit":
        s.pending = s.skipped;
        s.skipped = [];
        break;
      case "restart":
        s.answers = [];
        s.pending = [0, 1, 2];
        break;
      case "remix":
        return customize();
      case "clear":
        if (page.id === "multi") s.many = [];
        else {
          vote(-1);
          s.note = "";
        }
        break;
      case "write":
        if (!s.reply.trim()) {
          say("Write an answer first");
          return document.querySelector("[data-field=reply]").focus();
        }
        s.written = s.reply.trim();
        s.publishedFeature = s.feature;
        break;
      case "comment":
        return $("comment").focus();
      case "post":
        if (!s.draft.trim()) {
          say("Write a reply first");
          return $("comment").focus();
        }
        s.comments.push(s.draft.trim());
        s.draft = "";
        break;
      case "line":
        if (!s.line.trim()) {
          say("Write a line first");
          return $("line").focus();
        }
        s.lines.push([s.writer, s.line.trim()]);
        s.line = "";
        break;
      case "undo":
        s.lines.pop();
        break;
      case "split":
        s.points.fill(25);
        break;
      case "zero":
        s.points.fill(0);
        break;
      case "weekend":
        for (let i = 0; i < 12; i++) if (i % 4 >= 2) s.times.add(i);
        break;
      case "no-times":
        s.times.clear();
        break;
      default:
        return;
    }
  render();
});
goto(location.hash.slice(1));
