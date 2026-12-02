"use strict";
const cards = [
  "If I open an app because I feel lonely, helping me call a friend counts as a successful visit, even if I close the app right away.",
  "I want the people who run a social network to decide which kinds of interactions deserve more visibility.",
  "When friends disagree, the most useful next question is “What are you trying to protect?”",
  "Discovering an agreement should feel good enough that I want to come back tomorrow.",
  "Before an AI summary says we agree, each of us should get to say what the wording leaves out.",
  "When I miss a commitment, I want a friend to ask what happened before offering advice.",
];
const options = ["Yes", "No", "Depends", "Pass"];
const key = "pro-social.cohere.round1.v1";
const safeRead = (storage, name) => {
  try {
    return window[storage].getItem(name);
  } catch {
    return null;
  }
};
const safeWrite = (storage, name, value) => {
  try {
    window[storage].setItem(name, value);
  } catch {}
};
const validRound = (value) =>
  typeof value === "string" && /^[0-3]{6}$/.test(value);
const saved = safeRead("localStorage", key);
let votes =
  saved && /^[0-3_]{6}$/.test(saved)
    ? Array.from(saved)
    : Array(cards.length).fill("_");
const incoming = new URLSearchParams(location.hash.slice(1)).get("round");
if (validRound(incoming)) safeWrite("sessionStorage", key + ".peer", incoming);
let peer = validRound(incoming)
  ? incoming
  : safeRead("sessionStorage", key + ".peer");
if (!validRound(peer)) peer = null;
let current = Math.max(0, votes.indexOf("_"));
let showResults = !votes.includes("_");
const board = document.getElementById("board");
function el(tag, cls, words) {
  const node = document.createElement(tag);
  if (cls) node.className = cls;
  if (words !== undefined) node.textContent = words;
  return node;
}
function button(label, cls, action) {
  const node = el("button", cls, label);
  node.type = "button";
  node.addEventListener("click", action);
  return node;
}
function go(focus = true) {
  board.replaceChildren();
  if (showResults) results();
  else card();
  if (focus) board.querySelector("h3").focus({ preventScroll: true });
}
function heading(cls, text) {
  const h = el("h3", cls, text);
  h.tabIndex = -1;
  return h;
}
function card() {
  if (peer)
    board.append(
      el(
        "p",
        "notice",
        "Your friend’s round is here. Finish yours to see both sets of answers.",
      ),
    );
  const meta = el("div", "cardmeta");
  const title = el("span", "", "Card " + (current + 1) + " of " + cards.length);
  const pips = el("div", "pips");
  pips.setAttribute("aria-hidden", "true");
  votes.forEach((vote, i) =>
    pips.append(
      el(
        "i",
        "pip" + (vote !== "_" ? " on" : "") + (i === current ? " current" : ""),
      ),
    ),
  );
  meta.append(title, pips);
  const line = heading("cardtext", cards[current]);
  line.id = "statement";
  const answers = el("div", "answers");
  answers.setAttribute("role", "group");
  answers.setAttribute("aria-labelledby", "statement");
  const nav = el("div", "gamenav");
  const back = button("Back", "plain", () => {
    current--;
    go();
  });
  back.disabled = current === 0;
  const next = button(
    current === cards.length - 1 ? "See my round" : "Next card",
    "button dark",
    () => {
      if (current < cards.length - 1) current++;
      else if (!votes.includes("_")) showResults = true;
      else current = votes.indexOf("_");
      go();
    },
  );
  next.disabled = votes[current] === "_";
  options.forEach((option, i) => {
    const node = button(option, "choice", () => {
      votes[current] = String(i);
      safeWrite("localStorage", key, votes.join(""));
      Array.from(answers.children).forEach((item, k) =>
        item.setAttribute("aria-pressed", String(k === i)),
      );
      pips.children[current].classList.add("on");
      next.disabled = false;
    });
    node.setAttribute("aria-pressed", String(votes[current] === String(i)));
    answers.append(node);
  });
  nav.append(back, next);
  board.append(meta, line, answers, nav);
}
function results() {
  board.append(heading("", peer ? "Compare your rounds" : "Your round"));
  board.append(
    el(
      "p",
      "hint",
      peer
        ? "Pick an answer that surprised you. What would each of you want the other to understand?"
        : "Trade round links when you’re both ready. Open your friend’s link in the same browser to compare.",
    ),
  );
  const list = el("ol", "resultlist");
  cards.forEach((statement, i) => {
    const li = el("li", "", statement);
    const yours = options[Number(votes[i])];
    const theirs = peer ? " · Friend: " + options[Number(peer[i])] : "";
    li.append(el("small", "", "You: " + yours + theirs));
    list.append(li);
  });
  const actions = el("div", "sharebar");
  const status = el("p", "status");
  status.setAttribute("role", "status");
  const share = button("Copy my round link", "button dark", async () => {
    const url = new URL(location.href);
    url.search = "";
    url.hash = "round=" + votes.join("");
    try {
      await navigator.clipboard.writeText(url.href);
      status.textContent = "Link copied. It includes your six answers.";
    } catch {
      status.replaceChildren(
        document.createTextNode("Copy this link to share your six answers."),
      );
      const field = el("input", "manual");
      field.readOnly = true;
      field.value = url.href;
      field.setAttribute("aria-label", "Your round link");
      status.append(field);
      field.focus();
      field.select();
    }
  });
  const edit = button("Edit answers", "plain", () => {
    current = 0;
    showResults = false;
    go();
  });
  actions.append(share, edit);
  board.append(
    list,
    actions,
    status,
    el(
      "p",
      "hint",
      "Your round stays in this browser. Anyone you send your round link to can read its answers.",
    ),
  );
  if (peer)
    board.append(
      el(
        "p",
        "guide",
        "Try rewriting one statement together. Would you both answer the new version the same way?",
      ),
    );
}
go(false);
