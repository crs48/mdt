// Run after building the desktop client, using the same setup as workspace.cjs.
// MDT_PROFILE_SHOTS=<directory> also saves sample profiles for visual review.
const assert = require("node:assert/strict");
const path = require("node:path");
const workspace = require("./workspace.cjs");

// Use the same signing keys and posts in the feed, profile and question index.
function profiles() {
  const api = window.__TAURI_INTERNALS__;
  const invoke = api.invoke;
  let me, eli, people, profiles, questions, interests;
  window.previewPosts = ({ posts, make }) => {
    const note = (text, days) => make(5, text, days * 1440);
    posts.unshift(
      note(
        "I’m collecting the sound of front doors closing. Each one is a little portrait of a house.",
        1,
      ),
      note(
        "The best map I own was drawn on a napkin by a stranger in a train station.",
        3,
      ),
      note(
        "Leave a chair at the edge of the dance floor for the people who like to watch.",
        5,
      ),
    );
    people = [
      ...new Map(
        posts.map(({ metadata: { author, name } }) => [
          author,
          { author, name },
        ]),
      ).values(),
    ];
    const key = (name) => people.find((p) => p.name === name).author;
    me = key("Taylor Lane");
    eli = key("Eli Brooks");
    const mutuals = ["Mira Chen", "Noa Rivera", "Alex Kim"].map(key);
    const profile = (author, fields, captions) => {
      const rows = posts
        .filter((p) => p.metadata.author === author && !p.metadata.reply_to)
        .slice(0, 3);
      return {
        id: crypto.randomUUID().replaceAll("-", "").repeat(2),
        name: rows[0].metadata.name,
        following: null,
        posts: rows,
        next: null,
        featured: captions.map((caption, i) => ({
          id: rows[i].id,
          post: rows[i],
          caption,
        })),
        ...fields,
      };
    };
    profiles = {
      [key("Mira Chen")]: profile(
        key("Mira Chen"),
        { id: null, bio: "", now: "", url: "", interests: [], theme: "dusk" },
        [],
      ),
      [eli]: profile(
        eli,
        {
          bio: "I draw maps, make small tools for friends, and take the long way home. Usually somewhere near the water.",
          url: "https://elibrooks.example/studio",
          now: "Recording the sounds of the Bay at sunrise.",
          interests: [
            "Field recording",
            "Maps",
            "Small software",
            "Gardens",
            "Poetry",
            "Social dancing",
          ],
          theme: "dusk",
          following: [...mutuals, me, key("Rae Morgan")],
        },
        ["On the morning crossing", "A library made of friends"],
      ),
      [me]: profile(
        me,
        {
          bio: "Sound artist and occasional cartographer. Oakland, CA.",
          url: "https://taylor.example",
          now: "Making an audio postcard for every block.",
          interests: ["Field recording", "Maps", "Dance"],
          theme: "meadow",
        },
        ["Listening at home", "Finding my way"],
      ),
    };
    const topic = (label, post, kind) => ({
      key: label.toLowerCase(),
      label,
      original: label,
      hidden: false,
      score: 0.8,
      recent: 1,
      previous: 0,
      evidence: [
        { id: post.id, kind, at: Math.floor(post.metadata.created_at) },
      ],
    });
    const [doors, map] = profiles[me].posts;
    const gardens = profiles[eli].posts[2];
    interests = {
      expressed: [
        topic("Sound design", doors, "post"),
        topic("Cartography", map, "post"),
      ],
      engaged: [topic("Gardening", gardens, "bookmark")],
      tracking: false,
    };
    if (location.origin === "https://mdt.test")
      localStorage.setItem("saved:" + me, JSON.stringify([gardens.id]));
    const question = (text, choices, theirs, mine, asker = 1) => {
      const options = choices.map((label, i) => ({ id: "option" + i, label }));
      const mode = options.length ? "single" : "text";
      const prompt = { v: 1, prompt: text, mode, scope: "shared", options };
      const post = make(asker, text, 4000);
      post.metadata.interaction = { kind: "question", ...prompt };
      const answers = [];
      const counts = {};
      for (const [author, value] of [
        [1, theirs],
        [5, mine],
      ]) {
        if (value === undefined) continue;
        const choice = options[value];
        const selection = { profile: true };
        if (choice) {
          selection.choice_ids = [choice.id];
          counts[choice.id] = (counts[choice.id] || 0) + 1;
        }
        const reply = make(
          author,
          choice ? "**My answer: " + choice.label + "**" : value,
          3000,
          post.id,
        );
        reply.metadata.interaction = { kind: "answer", v: 1, ...selection };
        answers.push({ selection, post: reply });
      }
      const kind =
        mine === undefined
          ? "only_one"
          : mode === "text"
            ? "written"
            : mine === theirs
              ? "same"
              : "different";
      return {
        kind,
        post,
        answers,
        counts,
        prompt,
        fingerprint: post.id,
        answer_to: post.id,
        current: true,
        askers: 1,
        instances: 1,
        total: answers.length,
        unresolved: 0,
      };
    };
    questions = [
      question(
        "What makes a place feel like home?",
        [],
        "Running into someone I know on the way to buy bread.",
        "Hearing the same birds outside my window each morning.",
        2,
      ),
      question(
        "Where do your best ideas happen?",
        ["On a walk", "At the desk", "In the shower"],
        0,
        0,
      ),
      question(
        "How do you like to start a project?",
        ["Alone", "With a friend"],
        1,
        0,
      ),
      question(
        "What would you bring to a potluck?",
        [],
        "A bowl of lemons and a jar of olives.",
      ),
    ];
  };
  window.profileUpdates = [];
  window.interestCalls = [];
  const reads = new Set();
  const contacts = new Set();
  api.invoke = async (cmd, args = {}) => {
    const { author, query } = args;
    if (
      cmd === "network_request" &&
      args.request.method === "onboarding_status"
    ) {
      const data = await invoke(cmd, args);
      return {
        ...data,
        community: {
          root: me,
          author: me,
          members: people.map((p) => p.author),
          available: 2,
          pending: [],
          bluesky: [],
          endorsements: [],
          contributors: 0,
          conflicts: 0,
          pinned: null,
        },
      };
    }
    if (cmd === "snapshot") {
      const data = await invoke(cmd, args);
      if (!contacts.size) data.contacts.forEach((p) => contacts.add(p.author));
      return {
        ...data,
        contacts: people.filter((p) => contacts.has(p.author)),
      };
    }
    if (cmd === "follow") {
      if (args.enabled) contacts.add(author);
      else contacts.delete(author);
      return;
    }
    if (cmd === "public_profile" && profiles[author])
      return structuredClone(profiles[author]);
    if (cmd === "interest_read_enabled") return interests?.tracking ?? false;
    if (cmd === "record_interest_read") {
      window.interestCalls.push({ cmd, ...args });
      if (interests.tracking) reads.add(args.id);
      return interests.tracking;
    }
    if (cmd === "private_interests") {
      window.interestCalls.push({ cmd, ...args });
      const a = args.action;
      if (a?.type === "edit") {
        const row = interests[a.group].find((t) => t.key === a.key);
        row.label = a.label ?? row.original;
        row.hidden = a.hidden;
      }
      if (a?.type === "track_reads") interests.tracking = a.enabled;
      if (!interests.tracking || a?.type === "clear_reads") reads.clear();
      return structuredClone({
        ...interests,
        declared: profiles[me].interests,
        read_count: reads.size,
      });
    }
    if (cmd === "interest_post") {
      window.interestCalls.push({ cmd, ...args });
      return [me, eli]
        .flatMap((id) => profiles[id].posts)
        .find((p) => p.id === args.id);
    }
    if (cmd === "interest_comparison") {
      window.interestCalls.push({ cmd, ...args });
      if (author !== eli) return { related: [], recommendations: [] };
      return {
        related: profiles[me].interests.includes("Dance")
          ? [{ mine: "Dance", theirs: "Social dancing" }]
          : [],
        recommendations: [
          { post: profiles[eli].posts[1], interests: ["Maps"] },
          ...interests.engaged
            .filter((t) => !t.hidden)
            .map((t) => ({
              post: profiles[eli].posts[2],
              interests: [t.label],
            })),
        ],
      };
    }
    if (cmd === "interest_picks") {
      window.interestCalls.push({ cmd, ...args });
      const post = profiles[eli].posts[1];
      return {
        topics: ["Field recording", "Maps"],
        recommendations:
          args.ids.includes(post.id) && (!args.topic || args.topic === "Maps")
            ? [{ post, interests: ["Maps"] }]
            : [],
      };
    }
    if (cmd === "publish_profile") {
      window.profileUpdates.push(args);
      const owner = profiles[me];
      const featured = args.profile.featured.map((f) => ({
        ...f,
        post: owner.posts.find((p) => p.id === f.id),
      }));
      profiles[me] = {
        ...owner,
        ...args.profile,
        featured,
        id: "f".repeat(64),
      };
      return structuredClone(profiles[me]);
    }
    if (cmd === "profile_connections" && profiles[author]) {
      const list = author === me ? [...contacts] : profiles[author].following;
      const followers = people.filter((p) =>
        author === me ? p.author === eli : p.author !== eli && p.author !== me,
      );
      return {
        followers,
        following: list && people.filter((p) => list.includes(p.author)),
        mutuals:
          list &&
          (author === me ? followers : people).filter(
            (p) => list.includes(p.author) && contacts.has(p.author),
          ),
        follows_you: author === me || !list ? null : list.includes(me),
      };
    }
    if (cmd === "question_page") {
      const comparison = { same: 0, different: 0, written: 0, only_one: 0 };
      const items = questions.filter((q) => {
        if (query.scope === "detail") return query.id === q.post.id;
        if (query.scope === "compare") {
          if (query.person !== eli) return false;
          comparison[q.kind]++;
          return query.filter === "all" || query.filter === q.kind;
        }
        if (query.scope === "asked")
          return q.post.metadata.author === query.person;
        if (["featured", "answered"].includes(query.scope))
          return q.answers.some(
            (a) =>
              a.post.metadata.author === query.person &&
              (query.scope !== "featured" || a.selection.profile),
          );
        return true;
      });
      return { items, comparison, total: items.length, next: null };
    }
    return invoke(cmd, args);
  };
}

workspace(async (_, page) => {
  await page.clock.install();
  await page.addInitScript(profiles);
  await page.goto("https://mdt.test/");
  const profile = page.locator(".profile-page");
  const click = (name) => profile.getByRole("button", { name }).first().click();
  const visible = (text) => profile.getByText(text).first().waitFor();
  const heading = (name) =>
    profile.getByRole("heading", { name, exact: true }).waitFor();
  const screenshot = async (name) => {
    if (!process.env.MDT_PROFILE_SHOTS) return;
    await page.evaluate(() => document.fonts.ready);
    await page.screenshot({
      path: path.join(process.env.MDT_PROFILE_SHOTS, name + ".png"),
      fullPage: ["visitor", "owner", "compare", "interests"].includes(name),
    });
  };
  const fits = async () =>
    assert.ok(
      await page.evaluate(
        () => document.documentElement.scrollWidth <= innerWidth,
      ),
    );
  // Wait for lazy Markdown above the byline to settle before clicking.
  await page.locator(".feed .markdown").first().waitFor();
  await page.evaluate(() => document.fonts.ready);
  await page
    .locator(".feed button.byline")
    .filter({ hasText: "Eli Brooks" })
    .first()
    .click();
  await heading("Eli Brooks");
  await visible(/On the morning crossing/);
  await screenshot("visitor");
  await page.setViewportSize({ width: 390, height: 844 });
  await screenshot("mobile");
  await fits();
  if (process.env.MDT_PROFILE_PREVIEW) return;
  await page.setViewportSize({ width: 1240, height: 800 });
  assert.match(await profile.innerText(), /A library made of friends/);
  assert.equal(
    await profile.getByRole("button", { name: /edit profile/i }).count(),
    0,
  );
  await profile.getByText("Follows you", { exact: true }).waitFor();
  assert.equal(await profile.getByLabel("Preferred messenger").count(), 0);
  await click(/^Connect privately$/);
  const connect = page.getByRole("dialog", { name: "Connect privately" });
  await connect.getByText("Eli Brooks", { exact: true }).waitFor();
  await page.keyboard.press("Escape");
  await connect.waitFor({ state: "detached" });
  assert.equal(
    await profile.locator("a.profile-site").getAttribute("href"),
    "https://elibrooks.example/studio",
  );
  assert.equal(await profile.getByLabel("Shared interest").count(), 2);
  assert.equal(
    await profile.getByRole("button", { name: /^Interests$/ }).count(),
    0,
  );
  // Private lists stay unknown, even if we follow the profile.
  await click(/3 Mutuals/i);
  const people = page.locator("dialog[open]");
  for (const name of ["Mira Chen", "Noa Rivera", "Alex Kim"])
    await people.getByRole("button", { name: new RegExp(name) }).waitFor();
  await people.getByRole("searchbox").fill("mira");
  assert.equal(await people.locator(".profile-contact").count(), 1);
  await people.getByRole("button", { name: /Mira Chen/ }).click();
  await heading("Mira Chen");
  await click(/Mutuals/);
  await people.getByText(/hasn’t shared/).waitFor();
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: "Back", exact: true }).click();
  await heading("Eli Brooks");
  // Compare public answers without counting prose as agreement or disagreement.
  assert.deepEqual(await page.evaluate(() => window.interestCalls), []);
  await click(/^Compare$/);
  await visible(/Where do your best ideas happen/);
  await heading("Related interests");
  await heading("Posts for you");
  await visible(/hand-drawn map/);
  await visible(/Gardening/);
  const bookmark = await page.evaluate(() => {
    const key = Object.keys(localStorage).find((k) => k.startsWith("saved:"));
    return JSON.parse(localStorage[key])[0];
  });
  assert.deepEqual(
    await page.evaluate(() => window.interestCalls[0].bookmarks),
    [bookmark],
  );
  await screenshot("compare");
  const overlap = await profile.locator(".profile-overlap").innerText();
  assert.match(overlap, /Field recording · Maps/);
  assert.match(overlap, /Dance/);
  assert.match(overlap, /Gardens/);
  await page.setViewportSize({ width: 360, height: 720 });
  await fits();
  await page.setViewportSize({ width: 1240, height: 800 });
  await click(/^Same/);
  await visible(/Where do your best ideas happen/);
  assert.doesNotMatch(
    await profile.innerText(),
    /How do you like to start a project/,
  );
  await click(/^Different/);
  await visible(/How do you like to start a project/);
  assert.doesNotMatch(
    await profile.innerText(),
    /Where do your best ideas happen/,
  );
  await click(/^Written/);
  await profile.getByText(/Hearing the same birds/).waitFor();
  await profile.getByText(/buy bread/).waitFor();
  await click(/^Only one/);
  await visible(/Answer this too/);
  await click(/^Questions/);
  await visible(/What would you bring to a potluck/);
  await click(/^Answers/);
  await visible(/buy bread/);
  await click(/^Featured only/);
  await profile.getByRole("button", { name: /Show all answers/ }).waitFor();
  await click(/buy bread/);
  const questions = page.locator("dialog.questions");
  await questions
    .getByText(/What makes a place feel like home/)
    .first()
    .waitFor();
  await page.keyboard.press("Escape");
  await questions.waitFor({ state: "detached" });
  await click(/^Posts/);
  await visible(/broken chair/);
  await click(/broken chair/);
  const conversation = page.getByRole("dialog", { name: "Conversation" });
  await conversation
    .getByText(/broken chair/)
    .first()
    .waitFor();
  // No read history without opting in, even when the conversation stays open.
  await page.clock.fastForward(6000);
  const recorded = () =>
    page.evaluate(() =>
      window.interestCalls
        .filter((c) => c.cmd === "record_interest_read")
        .map((c) => c.id),
    );
  assert.deepEqual(await recorded(), []);
  await page.keyboard.press("Escape");
  await conversation.waitFor({ state: "detached" });
  await click(/^Follow$/);
  await profile
    .getByRole("button", { name: /^Following$/ })
    .first()
    .waitFor();
  await page.locator(".profile-button").click();
  await profile.getByText("Listening at home", { exact: true }).waitFor();
  // Owner-only account controls and explicit publication on a narrow display.
  await screenshot("owner");
  const editor = page.getByRole("dialog", { name: "Edit profile" });
  const declared = ["Field recording", "Maps", "Dance"];
  const reviewed = [...declared, "Sound portraits"];
  const draft = editor.getByLabel(/^Interests/);
  await click(/^Interests$/);
  const why = (label) =>
    profile.getByRole("button", { name: "Why " + label + "?", exact: true });
  await why("Sound design").click();
  assert.deepEqual(
    await page.evaluate(
      () =>
        window.interestCalls.find((c) => c.cmd === "private_interests")
          .bookmarks,
    ),
    [bookmark],
  );
  await screenshot("interests");
  await profile.getByRole("button", { name: /^Post(?!s)/ }).click();
  await conversation
    .getByText(/front doors closing/)
    .first()
    .waitFor();
  await page.keyboard.press("Escape");
  await conversation.waitFor({ state: "detached" });
  await click(/^Rename$/);
  await profile
    .getByRole("textbox", { name: "Interest name" })
    .fill("Sound portraits");
  await click(/^Save name$/);
  await why("Sound portraits").waitFor();
  await click(/^Refresh/);
  await click(/^Engaged/);
  await why("Gardening").click();
  await click(/^Hide$/);
  await why("Gardening").waitFor({ state: "detached" });
  await click(/^Hidden/);
  // Intercept local clipboard writes without touching the system clipboard.
  await page.evaluate(() => {
    Object.defineProperty(navigator, "clipboard", {
      value: {
        writeText: async (s) => {
          window.interestExport = JSON.parse(s);
        },
      },
    });
  });
  await click(/^Copy JSON/);
  const exported = await page.evaluate(() => window.interestExport);
  assert.equal(exported.expressed[0].label, "Sound portraits");
  assert.equal(exported.engaged[0].hidden, true);
  assert.equal(exported.engaged[0].evidence[0].id, bookmark);
  await click(/^Restore$/);
  await click(/^Engaged/);
  await why("Gardening").click();
  const track = profile.getByRole("checkbox", { name: "Use reading history" });
  assert.equal(await track.isChecked(), false);
  await track.check();
  await click(/^Bookmarked/);
  await conversation
    .getByText(/broken chair/)
    .first()
    .waitFor();
  await page.clock.fastForward(6000);
  assert.deepEqual(await recorded(), [bookmark]);
  await page.keyboard.press("Escape");
  await conversation.waitFor({ state: "detached" });
  await click(/^Overview$/);
  await click(/^Interests$/);
  await click(/^Clear reads/);
  await click(/^Confirm clear/);
  await visible(/^0 saved$/);
  await track.uncheck();
  await click(/^Expressed/);
  await page.setViewportSize({ width: 360, height: 720 });
  await why("Sound portraits").click();
  await fits();
  await screenshot("interests-mobile");
  await click(/^Review on profile/);
  assert.equal(await draft.inputValue(), reviewed.join(", "));
  assert.equal(await page.evaluate(() => window.profileUpdates.length), 0);
  await editor.getByRole("button", { name: "Cancel", exact: true }).click();
  await editor.waitFor({ state: "detached" });
  await page.setViewportSize({ width: 1240, height: 800 });
  await click(/^Account$/);
  await profile
    .getByRole("heading", { name: "Contacts on this device" })
    .waitFor();
  assert.equal(
    await profile.locator("#display-name").inputValue(),
    "Taylor Lane",
  );
  await click(/^Overview$/);
  await click(/Edit profile/);
  await editor.waitFor();
  // Cancelled suggestions must not be retained in regular public drafts.
  assert.equal(await draft.inputValue(), declared.join(", "));
  await screenshot("editor");
  await page.setViewportSize({ width: 360, height: 720 });
  const editorFits = async () =>
    assert.ok(await editor.evaluate((el) => el.scrollWidth <= el.clientWidth));
  await editorFits();
  await screenshot("editor-mobile");
  await editor.getByRole("button", { name: /iris/i }).click();
  await editor.getByLabel(/^Bio/).fill("Sound artist in Oakland.");
  await editor.getByRole("button", { name: /Showcase/i }).click();
  await editorFits();
  await screenshot("showcase-mobile");
  await editor
    .getByRole("button", { name: /Move up/i })
    .last()
    .click();
  await editor.getByRole("button", { name: /Sharing/i }).click();
  const disclose = editor.getByRole("checkbox", { name: /following/i });
  assert.equal(await disclose.isChecked(), false);
  await editorFits();
  const publish = editor.getByRole("button", { name: /Publish profile/i });
  await publish.click();
  await editor.waitFor({ state: "detached" });
  await profile.getByText("Sound artist in Oakland.").waitFor();
  await fits();
  await page.setViewportSize({ width: 1240, height: 800 });
  const [update] = await page.evaluate(() => window.profileUpdates);
  assert.deepEqual(update.profile.interests, declared);
  assert.equal(update.profile.following, null);
  assert.equal(update.profile.theme, "iris");
  assert.equal(update.profile.featured[0].caption, "Finding my way");
  assert.ok(update.previous);
  assert.deepEqual(Object.keys(update.profile.featured[0]).sort(), [
    "caption",
    "id",
  ]);
  await click(/Edit profile/);
  await editor.getByRole("button", { name: /Sharing/i }).click();
  await disclose.check();
  await publish.click();
  await editor.waitFor({ state: "detached" });
  const shared = await page.evaluate(
    () => window.profileUpdates[1].profile.following,
  );
  assert.equal(shared.length, 4);
  assert.ok(shared.every((key) => /^[a-f0-9]{64}$/.test(key)));

  // A changed list requires a new opt-in, even when editing only the bio.
  await page
    .locator(".directory-rail")
    .getByRole("button", { name: "Eli Brooks", exact: true })
    .click();
  await click(/^Following$/);
  await click(/^Confirm unfollow$/);
  await profile.getByRole("button", { name: "Follow", exact: true }).waitFor();
  await page.locator(".profile-button").click();
  await click(/Edit profile/);
  await editor.getByRole("button", { name: "Sharing", exact: true }).click();
  assert.equal(await disclose.isChecked(), false);
  await editor.getByRole("button", { name: "Cancel", exact: true }).click();
  assert.equal(await page.evaluate(() => window.profileUpdates.length), 2);

  // Publishing the chosen label must not publish any other private context.
  await click(/^Interests$/);
  await profile
    .getByRole("checkbox", { name: "Choose Sound portraits for profile" })
    .check();
  await click(/^Review 1 on profile/);
  await publish.click();
  await editor.waitFor({ state: "detached" });
  const approval = await page.evaluate(() => window.profileUpdates[2]);
  assert.deepEqual(approval.profile.interests, reviewed);
  assert.deepEqual(Object.keys(approval.profile).sort(), [
    "bio",
    "featured",
    "following",
    "interests",
    "now",
    "theme",
    "url",
  ]);
  assert.doesNotMatch(
    JSON.stringify(approval),
    /Gardening|Sound design|Cartography|evidence|read_count/,
  );
  assert.ok(!JSON.stringify(approval).includes(bookmark));

  // Private ranking in Explore is scoped to the loaded feed and only runs
  // after opening the panel. Clicking a match preserves profile navigation.
  await page.getByRole("button", { name: "Home", exact: true }).click();
  await page.getByText("Explore", { exact: true }).first().click();
  const picks = page.getByRole("button", {
    name: "Interest picks",
    exact: true,
  });
  const requests = () =>
    page.evaluate(() =>
      window.interestCalls.filter((c) => c.cmd === "interest_picks"),
    );
  await picks.waitFor();
  assert.deepEqual(await requests(), []);
  await picks.click();
  const filter = page.getByLabel("Filter picks by interest");
  await filter.selectOption({ label: "Field recording" });
  await page.getByText(/No matches here yet/).waitFor();
  await filter.selectOption({ label: "Maps" });
  const sent = await requests();
  assert.equal(sent[0].topic, null);
  assert.equal(sent.at(-1).topic, "Maps");
  assert.deepEqual(sent.at(-1).bookmarks, [bookmark]);
  assert.ok(sent.at(-1).ids.includes(bookmark));
  const visit = page
    .locator(".interest-picks-author")
    .filter({ hasText: "Eli Brooks" })
    .first();
  await visit.waitFor();
  await screenshot("explore");
  await page.setViewportSize({ width: 360, height: 720 });
  await fits();
  await screenshot("explore-mobile");
  await page.setViewportSize({ width: 1240, height: 800 });
  await page.locator(".picks-open").first().click();
  await conversation
    .getByText(/hand-drawn map/)
    .first()
    .waitFor();
  await page.keyboard.press("Escape");
  await conversation.waitFor({ state: "detached" });
  await visit.click();
  await heading("Eli Brooks");
  await page.getByRole("button", { name: "Back", exact: true }).click();
  await picks.waitFor();
  console.log(
    "Profile navigation, mutuals, questions, comparisons, editing, private interests, Explore picks and opt-in disclosure passed.",
  );
});
