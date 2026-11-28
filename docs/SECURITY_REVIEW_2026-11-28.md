# MDT prelaunch security review — 2026-11-28

Status: review in progress. Source baseline: `919fd47`. This report is not a certification.

## Review checklist

- [x] Record baseline, scope, and repository instructions.
- [ ] Map architecture, assets, attacker capabilities, and trust boundaries.
- [ ] Review signed documents, canonicalization, revisions, and withdrawals.
- [ ] Review identities, secret storage, filesystem operations, and media.
- [ ] Review Iroh replication, discovery, tracker, and public cache.
- [ ] Review Bluesky identity bindings and fallback discovery.
- [ ] Review X/Bluesky/Substack authentication, imports, and crossposting.
- [ ] Review local API, CLI, MCP, and Tauri desktop/mobile capabilities.
- [ ] Review Markdown, Mermaid, LaTeX, public viewer, Vibe, and execution boundaries.
- [ ] Review dependencies, CI, release artifacts, and deployment configuration.
- [ ] Validate findings with isolated reproductions and targeted tests.
- [ ] Prioritize remediations, breaking changes, and regression tests; document gaps.

## Scope and safety

Review the checked-out implementation, including reachable Rust, TypeScript, native,
CI, and deployment paths. Use synthetic keys and temporary profiles only. Do not
modify real accounts, probe public infrastructure with exploits, expose credentials
or personal records, or change repository visibility. The intentionally public,
ad-hoc-signed Apple silicon preview is part of the release threat model.

## Architecture and threat model

Pending implementation tracing.

## Findings

Pending validation. Confirmed vulnerabilities, hardening opportunities, and
unverified concerns will be distinguished explicitly.

## Validation record and coverage gaps

Pending tests and review.

## Prelaunch remediation sequence

Pending prioritized findings.
