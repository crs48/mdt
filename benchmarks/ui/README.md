# MDT UI framework benchmark

Matched NSH and Tauri/React applications. See [the decision and limitations](../../docs/UI_FRAMEWORK_COMPARISON.md) before interpreting results. This is a UI fixture, not the full MDT app.

Prerequisites: MDT's root dependencies (`pnpm install --frozen-lockfile`), Rust 1.97.1, NSH 0.7.1, and macOS/Xcode tools for these bundles. Install NSH from its [official installation instructions](https://nsh.dev/docs/installation/). The tested macOS arm64 release archive had SHA-256 `28e349b59c0b46e964010c8f858a78af5db4d26012d213c03d15ce28ddff0650`.

From the repository root:

```sh
nsh check benchmarks/ui/nsh
nsh test benchmarks/ui/nsh
nsh package benchmarks/ui/nsh --target macos --id sh.mdt.bench.nsh --out output/qa/nsh-bundle
```

From `benchmarks/ui/tauri`:

```sh
RUSTUP_TOOLCHAIN=1.97.1-aarch64-apple-darwin ../../../node_modules/.bin/tauri build --bundles app
```

Then, from the repository root, substituting the Tauri bundle path if using `CARGO_TARGET_DIR`:

```sh
python3 benchmarks/ui/measure.py \
  --nsh 'output/qa/nsh-bundle/MDT NSH Bench.app' \
  --tauri 'benchmarks/ui/tauri/src-tauri/target/release/bundle/macos/MDT Tauri Bench.app' \
  --runs 5 --out output/qa/ui-comparison
```

Close existing copies of the benchmark apps first and leave unrelated WebKit apps idle. The script launches only the supplied applications and terminates the processes it started. NSH readiness is read from `~/Library/Application Support/sh.mdt.bench.nsh/logs/app.log`; Tauri emits its marker over stdout. Inspect recorded process lists before accepting the memory attribution. `footprint` output is retained alongside each run.

For interactive inspection, open each packaged application and use **Run update benchmark**. This is a two-animation-callback update proxy, not an input-latency benchmark. Test real editing, selection, paging, math, and Mermaid separately. NSH's headless test covers paging; packaged native rendering must also be checked.

The committed JSON contains measurements and process basenames, not machine-specific paths or logs. Generated packages, build products, and local profiling logs are ignored.
