# Questions, polls and public profiles

Explore the [offline interaction gallery](../examples/interactions/README.md) to try voting, comparing profiles, revising an answer and visualizing results with sample data.

A question is a signed post. A poll is a question with choices. An answer is a signed direct reply to one exact version of that question. Posts, answers, comments and signed poll reports can travel in the same thread. A profile and a comparison are views over those posts.

## Ask once or run a separate poll

Choose **Shared** for a profile question such as “What makes a perfect Sunday?” People who have already answered see their existing response when another person asks the same question. Choose **Separate** for a new decision such as a meetup vote. You can run it every week with identical options and a fresh tally.

As you type, MDT offers up to three shared questions from the public, unblocked posts on your device. **Ask this too** previews the exact existing wording and options before you publish. You can add your own context and stay in the current thread. **Ask separately** keeps your own draft and starts a separate vote. The text you type stays on your device during search.

| Situation | What happens |
| --- | --- |
| Two devices ask the same shared question offline | After sync, Browse, To answer and comparisons show one question. Each asker's post stays in their thread and on their profile. |
| Case, spacing or punctuation differs | A suggestion may appear. Reuse the offered version to share responses. |
| Response mode, option IDs, order or labels differ | The two definitions have separate answers, even if the question titles match. |
| Same text has different meanings in different threads | Choose Separate. The shared definition excludes commentary, attachments, author, thread and date. |
| You change your profile answer | Edit the signed answer. The change appears across copies that share the tally. |

Search uses an exact fingerprint and local SQLite full-text search with word prefixes. Related wording is advisory. The matcher does not use an embedding service. A paraphrase with no words in common can be missed. No search result can cause an automatic merge.

```mermaid
flowchart LR
    A[Mira asks] -->|shared| F[Same signed definition]
    B[Eli asks in another thread] -->|shared| F
    C[Meetup vote] -->|independent| P[Separate tally]
    F --> D[One response per signing key]
    D --> T[Shared results]
    D --> V[Profile comparison]
```

See the [original question](examples/questions/question.mdt), [reuse in another thread](examples/questions/reuse.mdt), [independent poll](examples/questions/independent.mdt) and [report covering both shared versions](examples/questions/shared-report.mdt). The original and the reuse share two respondents in the example set. The independent poll has none.

## Using the desktop app

| Goal | Where to go | What happens |
| --- | --- | --- |
| Read Home | Scroll past a note, a poll or an answer | An ordinary post keeps its Markdown. A poll from the composer shows choices and a local count. An answer links back to its question and its author's answers. |
| Ask in context | Start a post or reply to a post, then choose **Question** or **Poll** in the empty composer | The question can start a thread or branch from an ordinary post. Use **Add context** for Markdown above the choices. You can also use **Questions → Ask a question**. |
| Answer a poll in Home | Select a choice | It opens a draft. Add an explanation or feature it on your profile, then publish. Selecting an option in Home never publishes a vote. |
| Just answer | **Questions → To answer** or **Answer questions** in Quick actions | Work through unanswered prompts without seeing vote totals or other responses. **Skip** sets a question aside for this session. **Publish & next** saves and advances. Revisit skipped questions at the end. |
| Read a person's posts | Open their name in Questions, or the profile link on a question or answer | **Answers** includes unfeatured public answers. **Questions asked** shows their prompts. **Featured** is their chosen subset. Expand the signing key to disambiguate names. |
| Compare | Open another person's profile and choose **Compare with me** | Same and Different compare sets of choice IDs. Written answers appear side by side. Only one means only one valid answer is available here. Counts include matches beyond the loaded page. |
| Discuss | Choose **Open thread** on the question or **Reply** on an answer | Ordinary replies never add to the tally. |
| See results | Open a question in **Browse** | Counts include eligible public answers on this device. Each percentage uses respondents as the denominator. With several choices per person the percentages can add up to more than 100%. Written questions have a count and a list of responses. |
| Compare with another device | **Poll reports → Compare totals** | Open a portable signed report, paste one, or supply an already synced report ID. Check the expected signing key. The app shows the two tallies separately. |
| Share results | **Poll reports → Share my tally** | Save a signed `.mdt` file or copy the signed text without posting. You can also publish a snapshot as a public reply. A report is immutable. Generate another to update it. |

Use **J / K** to browse, **/** to search, **S** to skip in the queue, **C** to compare, **1–5** to filter comparisons, and **⌘ / Ctrl + Enter** to submit a focused editor. **Esc** cancels an edit, goes back or closes. Draft answers stay in the app session. **All published answers are public**, including those you leave unfeatured. Edits and withdrawals cannot erase other people's copies.

## How the files fit together

```mermaid
flowchart TD
  P[Ordinary public post] -->|reply| Q[Question or poll]
  Q -->|typed answer| A[One answer by Mira]
  Q -->|typed answer| B[One answer by Eli]
  Q -->|ordinary reply| C[Discussion]
  A -->|ordinary reply| D[Discussion of Mira's answer]
  A -->|revision| E[Mira's edited answer]
  Q -->|signed snapshot| R[Peer report]
  B --> T[Local tally]
  E --> T
  E --> M[Mira's public answers]
  T --> V[Compare counts side by side]
  R --> V
```

Arrows show the reading order. On disk, a reply's `metadata.reply_to` points **back** to its parent. There is no collection of votes inside the question, so two people can answer offline without editing a shared file.

Open a real [ordinary post](examples/questions/post.mdt), [question](examples/questions/question.mdt), [first answer](examples/questions/answer.mdt), [second answer](examples/questions/other.mdt) and [report](examples/questions/report.mdt). These portable examples use disposable signing identities. The question stands on its own in this set. Both answers and the report reference its ID. A [round-trip test](../crates/mdt-core/tests/poll_report.rs) verifies the report with zero ballots, then independently reproduces it from the two answers.

The portable envelope is the normal `mdt.post.v5` TOML header plus Markdown. The detachable proof is the second line of a portable export. The ID is the SHA-256 digest of the canonical Markdown with that proof line removed. Use `Document::to_markdown` and `Document::from_markdown` to exchange self-contained files. Keep the exact bytes. Managed storage can hold the proof separately.

### One optional TOML table

An ordinary post omits `metadata.interaction`. Add a table to describe how a reader can respond. The signed `prompt` supplies the authoritative wording. Markdown holds context and can repeat the question and choices for ordinary readers. The following excerpt uses inline tables for brevity. The signed example uses the equivalent TOML array of tables.

```toml
[metadata.interaction]
kind = "question"
v = 1
prompt = "What makes a perfect Sunday?"
scope = "shared"
mode = "single"
options = [
  { id = "o0", label = "A long walk" },
  { id = "o1", label = "A crowded table" },
  { id = "o2", label = "A quiet morning" },
]
```

Use `scope = "independent"` to start a new tally. For deliberate reuse, copy the original shared definition and set `reuse_of` to the full source post ID. The new post's own `metadata.reply_to` can still refer to a different thread. A local author must have access to the exact shared source to reuse it. A received copy carries the complete definition so that it works on its own. A missing or inconsistent attribution cannot redirect answers to another definition.

The answer is another post. Set `reply_to` in its parent `[metadata]` table to the question's exact ID. The selected IDs and profile preference live in the answer's own table.

```toml
[metadata.interaction]
kind = "answer"
v = 1
profile = true
choice_ids = ["o0"]
```

The answer body can simply say **My answer: A long walk** and explain why. The composer includes readable choices so a plain Markdown reader can follow along. A comment that copies the same prose or contains a JSON marker has no vote. In an [unsigned draft](FILES.md#where-to-put-data), use `[interaction]` at the end of the header.

| Question mode | Answer |
| --- | --- |
| `text` | Omit options or use an empty list. Write the response in Markdown and omit `choice_ids`. |
| `single` | Select exactly one listed ID. |
| `multiple` | Select one or more distinct listed IDs. Every selection gets a count. Each author contributes one respondent. |

The [parser](../crates/mdt-core/src/questions.rs) accepts 2–20 options for a poll. IDs are unique, start with a lowercase ASCII letter, then use lowercase letters, digits or underscores, with at most 32 bytes in total. The name `constructor` is reserved. Labels allow at most 120 UTF-8 bytes and no control characters. The signed option order controls presentation. Counting and comparison use IDs. Imported social posts cannot create votes.

## What counts

The unit is **one eligible answer per signing identity per shared definition or independent poll**. One person can control several signing identities. Each ballot still points to an exact signed post. A response to a blocked, withdrawn or unavailable parent cannot count by virtue of another visible copy. Incoming replies become eligible when the missing question and ancestry arrive.

The app checks the local answer under the writer lock. A retry with the same key and content reuses its result. If devices signed replies offline, the following rules apply.

- Equal selections by the same identity in separate replies to a shared question count once, regardless of choice order or explanatory prose. Written answers must have byte-identical bodies.
- Prefer a featured answer for display, breaking ties by the lowest signed ID. All original files remain available.
- Different selections, different written answers, multiple roots on an independent poll, divergent heads and invalid current edits require resolution. Unresolved identities stay out of the tally. Withdraw redundant answers or merge branches of the same answer. The app never picks the latest timestamp as a winner.
- A changed prompt, mode or choice definition starts a different tally. Updating only commentary preserves a shared definition. Independent polls always use the exact version ID.

The [protocol](PROTOCOL.md#shared-question-identity) defines the fingerprint. The [convergence tests](../crates/mdt-core/tests/shared_questions.rs) include a fixed test vector, disconnected peers, retractions, conflicting responses and index recovery.

## What a signed report proves

```toml
[metadata.interaction]
kind = "poll_report"
v = 1
scope = "public_local"
question_ids = ["3067b4625049e325ffc44cc869c6c754528e6c1d50c7a05ac09a1c2fa2c296d1"]
respondents = 2
unresolved = 0
counts = { o0 = 2, o1 = 0, o2 = 0 }
```

The complete [report](examples/questions/report.mdt) also includes a canonical readable result. The [verifier](../crates/mdt-core/src/poll_report.rs) checks the proof, expected author, exact question, option set, arithmetic, readable text, timestamp bounds, local blocks and known withdrawals. Reports are original, attachment-free poll replies. The report reader accepts up to 32 KiB. `question_ids` lists every version in the signer's local tally in sorted order. The signer refuses to export more than 128 versions in one report to avoid silent truncation. This limit applies to versions, not voters. A verifier checks every listed question locally, verifies the common definition and requires the report to cover both its reply parent and the selected question. They carry the reporter's identity, time, respondent count, per-choice counts and number excluded. They omit individual ballots, explanations and respondent lists. Small groups can still reveal choices by inference.

**Trust the signer only as far as you would trust their observation.** The signature authenticates a claim. It cannot establish that the author counted honestly, synced every response or has the latest revision. Even a valid old report may be stale. If two peers each report ten respondents, those could be the same ten people. Adding snapshots would double-count overlap. There is no global denominator in a partially replicated network.

| What you need | Minimum data | Trade-off |
| --- | --- | --- |
| Read a peer's claim | Covered question files, expected signing identity, signed report | Size grows with versions and options. No ballot download is required. Verifying a pasted file does not import it. |
| Audit a tally yourself | Relevant signed question, answers and their revision, publication and withdrawal history | Work scales with received evidence. Equal visible histories and block policies converge on the same result. |
| Compare two people | Available valid answers by those two identities to exact shared questions | Other participants' answers do not need to cross the desktop bridge. Missing answers can reflect incomplete replication. |

The app does not contact a central poll service or silently fetch all participants. Ordinary peer sync can still bring in a wider set of posts. For a low-bandwidth exchange, send the covered questions and signed report directly. The recipient needs those versions available publicly on their device and can check the report offline. If correctness matters more than bandwidth, sync the underlying records. Report verification alone cannot identify missing votes.

## Storage and performance

```mermaid
flowchart LR
  A[Signed documents and public log] --> B[Pending interactions and changed roots]
  B --> I[Exact fingerprint and shared prompt search]
  B --> C[Validate affected question and author pairs]
  C --> D[Current answers and unresolved slots]
  D --> E[Per-option counters]
  D --> F[Profile and comparison queries]
  E --> G[Local totals and optional signed reports]
  F --> H[Paged desktop results]
```

The [SQLite projection](../crates/mdt-core/src/questions/schema.sql) can be rebuilt. Installing it initially scans for typed questions and answers. The first read after a large sync can be noticeably slower because it processes accumulated changes under the store lock. Later reads reuse indexed visibility, current answers and counters. Edits subtract the previous selection before adding the new one. Out-of-order delivery, block changes and withdrawals invalidate affected entries. Storage scales with indexed questions, answer heads, authors and options.

The suggestion index holds one entry per current shared definition. Reusing a popular question cannot fill the search results with identical copies. Per-pool counters and the viewer’s answer status are available without loading all the answers.

The desktop asks for 20 items by default, up to 50 per page, with a 4 MiB body budget checked between items. One large item and the viewer's own heads can exceed that target. The detail view retrieves additional respondents on demand. Feed badges use batches of up to 100 question IDs. Totals read the small per-option map. Search and exact filter counts can still scan matching index rows. Comparing very active profiles and rebuilding after a large import remain more expensive than reading a poll count.

### Earlier v4 measurements

These numbers describe the previous file format. See [v5 file verification](FILES.md#verification-cost) for the new header measurements.

Two runs on an Apple M1 Max used an optimized v4 build and a temporary public library. Both included 100 polls with all votes on a single two-option poll. Each voter used a distinct signing key and supplied about 1 KiB of explanation. The small library had 100 ordinary posts and 500 voters. The larger library had 10,000 ordinary posts and 5,000 voters.

| Read | 500 voters | 5,000 voters | JSON bytes at 5,000 |
| --- | ---: | ---: | ---: |
| First detail, including pending index work | 82.15 ms | 701.59 ms | 148,132 |
| Warm detail, 20 respondents | 4.45 ms | 4.39 ms | 148,132 |
| Warm browse, 20 questions | 4.57 ms | 4.25 ms | 122,288 |
| Warm two-option totals only | 0.009 ms | 0.009 ms | 55 |
| Totals after one new ballot | 5.35 ms | 0.47 ms | 55 |

The timings include the Rust query and JSON serialization. They exclude fixture creation, signing, transfer, ingestion, IPC and rendering. Warm rows are medians of 50 runs. The initial read and the update are single observations under variable machine load. The faster update in the larger run does not imply that larger libraries update faster.

The full tests took 72 and 926 seconds respectively, including generating keys and signed documents, ingesting local batches of 32, measuring reads and cleaning up. This illustrates the up-front work involved in keeping a verifiable replica. Neither duration estimates a network download. After indexing, the two runs had similar read costs because the number of requested answers and options stayed the same.

The 55 bytes measure an internal tally result. A portable signed [report](examples/questions/report.mdt) in this example set is 6,054 bytes including proof and readable text. The UI still loads a bounded page when you open a question. If all you need is another peer's observation, you can skip syncing their individual answers.

Run the [benchmark](../crates/mdt-core/tests/question_performance.rs) against a disposable profile. Set `MDT_BENCH_POSTS`, `MDT_BENCH_POLLS` and `MDT_BENCH_VOTES` to vary the workload.

```sh
cargo test -p mdt-core --profile lab --test question_performance -- --ignored --nocapture
MDT_BENCH_POSTS=10000 MDT_BENCH_VOTES=5000 cargo test -p mdt-core --profile lab --test question_performance -- --ignored --nocapture
cargo test -p mdt-core --test questions --test shared_questions --test poll_report
```

For larger networks, the next improvements would be background indexing in short transactions with a visible freshness indicator, and opt-in per-question subscriptions with signed change manifests. A manifest could identify missing revisions to request from several peers. It would still require a defined scope and evidence to establish completeness. Neither feature is required for the current offline paths.
