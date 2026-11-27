# Native Shell versus Tauri for MDT

Measured November 26, 2026. **Keep Tauri + React for the current app; retain Native Shell as a serious candidate.** Native Shell (NSH) wins this macOS startup and memory comparison. It does not yet win the complete MDT feature comparison: switching would replace the requested React UI SDK, require a Mermaid renderer, and leave mobile integration unproven.

## Measurements

Both release applications use the same 1,000 synthetic posts, show 50 per page, and provide an editable Markdown preview in a 1,000 × 800 window. Tauri uses MDT's actual React Markdown component and UI SDK controls. NSH uses native Input and TextView. Neither includes SQLite, OAuth, media transfer, or the P2P node; these measure the frontend choice, not full MDT.

Apple M1 Max, 64 GiB, macOS 26.7; NSH 0.7.1, Tauri 2.12.7, Rust 1.97.1. Five warm launches per app, alternating order. Raw measurements and process attribution are checked in at [benchmarks/ui/results/macos-m1-max.json](../benchmarks/ui/results/macos-m1-max.json).

| Measurement | Native Shell | Tauri + React |
| --- | ---: | ---: |
| Median launch to readiness marker | 368 ms | 669 ms |
| Observed readiness range | 348–456 ms | 630–686 ms |
| Median summed process RSS | 128.3 MiB | 243.1 MiB |
| Median macOS physical footprint | 41.5 MiB | 123.6 MiB |
| Packaged app disk allocation | 45.4 MiB | 7.1 MiB |

NSH reaches the marker about 45% sooner and uses about 47% less summed RSS in this fixture. Tauri uses the operating system's WebKit; its smaller app bundle does not include that system framework. NSH's default packaged runtime includes native capabilities absent from this small fixture. Neither size is a minimum achievable build.

The marker follows two animation callbacks. It is **not measured first-pixel presentation**: NSH logs to its application log, polled every 2 ms; Tauri sends a small IPC message to stdout. Memory is sampled two seconds afterward. Tauri attribution includes its main process plus the three newly created WebKit helpers, whose recorded process names were inspected. Summed RSS can double-count shared pages; macOS `footprint` provides an additional measure. This was a normal workstation, not an isolated performance lab. Cold cache, energy, scrolling, IME input, and mobile behavior were not measured.

A single interactive run of the 60-update preview proxy gave NSH median 33.5 / p95 51.6 ms and Tauri median 35.0 / p95 84.0 ms. Both explicitly wait two animation callbacks, so approximately 33 ms is a scheduling floor at 60 Hz. Those exploratory observations do **not** establish typing latency or an editing-performance winner.

## Feature and migration comparison

| MDT requirement | Native Shell evidence | Current Tauri evidence |
| --- | --- | --- |
| Native text editing | Native input and live preview worked in packaged macOS app | System WebKit textarea and live preview worked |
| Markdown and math | Packaged TextView rendered both | Existing Markdown/KaTeX rendered both |
| Mermaid | Fenced source displayed as code; needs an extension or a web renderer | Existing renderer displayed the diagram |
| Accessibility | Native headings/text exposed; tested math was absent from its paragraph's accessibility text | Tested math had an accessible representation; Mermaid node labels exposed |
| Vercel UI SDK / shadcn React | UI must be rewritten for NSH's signal/component runtime | Current SDK controls work; Tailwind semantic tokens already in use |
| Rust core and CLI | Reusable through a new NSH Rust module | Existing Tauri commands and independent CLI |
| OAuth, secure credentials, file pickers | Platform integration must be implemented and validated | Existing native bridge can expose shared Rust services |
| iOS and Android | Documented targets; not tested for MDT | Documented Tauri targets; not tested for MDT |

NSH's TSX looks familiar but runs on QuickJS with its own reactivity and native components. It is not a drop-in React runtime. Its [getting-started guide](https://nsh.dev/docs/getting-started/) describes the TSX/Rust architecture; [TextView documentation](https://nsh.dev/elements/text-view/) describes Rust Markdown parsing and native rendering. Its [performance report](https://nsh.dev/docs/performance-report/) is vendor evidence, separate from the measurements above.

## Decision

Stay on Tauri for the current login/import and rich Markdown implementation. The measured NSH advantages justify keeping the runnable spike, not discarding it. Reconsider a switch after an NSH vertical slice proves the following without losing the memory advantage:

- [x] Matched macOS release build, paging, native editing, Markdown, and math.
- [x] Repeatable startup and memory measurements with raw results.
- [ ] Rust core integration: signed post, attached media, and peer synchronization.
- [ ] Safe Mermaid rendering and accessible math.
- [ ] Browser OAuth return, secure credential storage, and file/media selection.
- [ ] Device-level iOS and Android keyboard, OAuth, media, background/resume testing.
- [ ] Explicit acceptance of replacing the requested React component library.

The CLI remains independent of either shell:

```mermaid
flowchart TD
  CLI[mdt CLI] --> Core[Rust core: signed documents and storage]
  Tauri[Tauri + React: current application] --> Core
  NSH[NSH: isolated comparison spike] -. future Rust module .-> Core
  CLI --> Social[Shared social login and import]
  Tauri --> Social
  Core --> Network[Iroh peer and media transfer]
```

The benchmark source is intentionally isolated under [benchmarks/ui](../benchmarks/ui/README.md); MDT's production frontend has not been switched.
