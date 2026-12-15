# MDT interaction gallery

Open [index.html](index.html) in a browser. It works offline. The gallery uses fictional people and in-memory data. Reset demo clears all examples. It never signs, publishes or syncs anything.

Try [voting on the storefront](index.html#pick), [comparing with Mira](index.html#pair), then [changing or withdrawing your answer](index.html#history). The three screens share one answer. Open [the report comparison](index.html#report) to see why your change affects only the local column.

## What works today

The gallery illustrates the interactions. The desktop controls and publication steps are described in [Questions and polls](../../docs/QUESTIONS.md). In Home, picking an option opens a draft. The gallery recalculates instantly so you can experiment.

| Try it | What MDT stores or displays |
| --- | --- |
| [Posts and threads](index.html#thread) | Markdown and media, with support for diagrams, formulas and nested replies. A poll can branch from a post. Discussion under a vote leaves the tally alone. |
| [One choice](index.html#pick) and [several choices](index.html#multi) | A poll has 2–20 choices. A response carries choice IDs and can include a written explanation. Percentages divide by respondents, so multiple selections can produce a sum above 100%. |
| [Written answers](index.html#text) | A public Markdown response. Featuring an answer highlights it on your profile. Unfeatured public answers remain visible. |
| [Answer queue](index.html#queue) | Answer without seeing other votes, skip for now and revisit later. |
| [Profiles](index.html#pair) | Browse Answers, Questions asked and Featured. Compare sets of choices for the same question version. Written responses stay side by side, and missing responses stay separate. |
| [Edits and withdrawals](index.html#history) | One current answer per signing key per exact question. Unresolved branches stay out of totals until resolved. Copies already distributed can persist. |
| [Poll reports](index.html#report) | Local counts and shares, excluded responses and separate peer snapshots. Inspect a signed claim in Questions without retrieving all its underlying ballots. |
| [Vibe views](index.html#custom) | Handwritten or model-drafted HTML, CSS and JavaScript in a separate preview. The gallery adds its own chart switcher, visual editor and static result export. |

The gallery focuses on posts and responses. The app also supports following and blocking authors, invitations, sponsorship, and exchanging files.

**Workspace preview.** This group illustrates desktop changes present in this checkout during development. [Social actions](index.html#social) covers likes, quotes, reposts and private or public bookmarks. [Write together](index.html#edit) simulates a host-signed post with line credits. Guest names are self-reported. [Post layouts](index.html#layout) maps a name such as `block.club/invitation` to a built-in default, article, poem or poster style. The name never runs code. The workspace also has multi-post chains and opt-in tag alerts.

## How much nuance can a response carry?

| Prototype | Expressible today | What a native extension would need |
| --- | --- | --- |
| [Stance and confidence](index.html#confidence) | A five-point poll with a reason or a condition | Two independently validated values, conditional prompts and a scatter plot |
| [Ranked choices](index.html#rank) | Pick a favorite and explain alternatives | An ordered list with no repeats. The demo awards 3, 2, 1 and 0 points and also shows which option won the most first-place votes. Multiple-choice answers preserve a set. Selection order has no meaning. |
| [Allocate a budget](index.html#budget) | Select acceptable options | Nonnegative allocations totaling 100 per respondent. The demo excludes unfinished allocations. |
| [Availability](index.html#schedule) | Use labeled time slots in a multiple-choice poll | Time zone and interval semantics. The demo heatmap counts each respondent at most once per slot and shows all ties. |

All four are experiments. MDT currently signs question, answer and poll report fields in the v5 TOML table `[metadata.interaction]`. A new response type would need versioned fields, validation and a deterministic counting rule, with readable Markdown alongside. A custom chart can then change the presentation while every client still knows how to count a ballot.

## Make your own view

1. Open [Poll reports](../vibe/poll-reports.html) in a browser for a sample, or download its source from [Vibe views](index.html#custom).
2. In MDT, choose **Vibe → Public posts** before pasting. Changing data access clears the chat and view.
3. Paste the HTML into **View** and choose **Open / refresh preview**. You can edit by hand without a model. To try a model, give it the source and ask for a change such as the one below.

> Add a toggle to sort the bars by share. Keep an accessible table with exact counts. Show the reporter, timestamp, original denominator and unverified status in both modes. Display only one report at a time. Use inline assets and textContent for post data.

```mermaid
flowchart LR
  Q[Signed poll] --> A[Signed answer replies]
  A --> I[Local validated index]
  I --> T[Native option totals]
  T -->|Optional publication| R[One signed report]
  R -->|Public local catalog| V[Vibe view of one claim]
  Q -->|Option labels by ID| V
  R -->|Check against exact poll| C[Native verification]
  D[Gallery samples] --> S[Static HTML snapshot]
```

[The Vibe API](../../docs/VIBE.md#visualize-a-poll-report) offers scoped search, read and stats. The example searches up to 20 candidates per page, then reads the selected public report and the question identified by `post.reply_to`. It pairs `post.interaction.counts` with the question’s option labels by ID and shows the shared or independent scope. A shared report lists the covered question posts in `post.interaction.question_ids`. If the question is unavailable, it shows option IDs. The view labels peer claims unverified. Use **Questions → Poll reports → Compare totals** to check a report against the question. Peer counts may overlap and must stay separate.

Native counts use an incremental local index. Opening a chart does not require downloading the network’s answers. Building a local tally still requires seeing the underlying answers at least once. A future read-only query for a bounded, validated poll summary could give custom charts the same totals without exposing individual answers. Publishing and signing should stay in the native client.
