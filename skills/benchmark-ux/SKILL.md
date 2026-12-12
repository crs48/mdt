---
name: benchmark-ux
description: Improve a working product against one or more reference applications. Use when the user wants benchmark-level interaction design, motion, density, or usability through repeated implementation, independent critique and demonstrated results. Supports a review-only request.
---

# Benchmark UX

## Establish the comparison before editing

1. Identify the product, audience, devices, key outcomes and reference applications from the request and project. Ask only for missing decisions that materially change the work. Respect review-only scope.
2. Study actual reference flows at comparable viewport and input method where accessible. Read first-party design notes, shortcut docs, demos and independent user critiques. Identify what creates value for this audience. Separate direct observation, testimony and hypotheses. Label unavailable evidence. Preserve original identity and real capabilities.
3. Map each task to its strongest relevant benchmark. For example, compare opening and returning from a record with Linear, editing the record with Notion. Where references disagree, decide by task frequency, risk and user intent. Never average a weak flow away. Document a concrete pass condition and falsifying test per comparison before making changes.
4. Capture a baseline with realistic varied data. Measure how much useful content fits, time and actions to first outcome, what must be remembered, and what survives an interruption. Include keyboard-only, pointer and touch where supported. Record the state before, during and after. Use isolated fixtures for writes. Never send, publish or charge to make a demo.

## Run the loop

Use at least twelve substantive iterations for an open-ended implementation unless the user sets another scope. Each requires an observed problem, a testable change or alternative, and inspection of the resulting running build. Keep a short evidence log with revision, scenario, before/after result, decision and regressions. A file edit, unrelated check, or a new label on the same build does not qualify. Revert weaker variants. Continue past the minimum while any release condition fails.

- Try materially different structures early. Eliminate redundant controls. Compare scan density against comprehension, line length and reach. Test the smallest viewport, real content, extremes and empty states.
- Keep action targets, focus, selection and reading position stable. Preserve unfinished work across switching, backtracking and failures. Surface audience, cost, destructive effects and async state before commitment. Verify correct content reaches the correct target exactly once.
- Give each transition a purpose, origin, destination and interruption behavior. Use the existing motion system or a suitable library. Inspect frames around open, reversal, commit and dismissal. Keep repeated input immediate, eliminate flashes and reflow, support reduced motion and verify focus and contrast.
- Test beyond the intended demo. Include stale responses, lost connectivity, repeated keys, rapid reversals, long text, zoom, a second page, scoped empty search and re-entry with an existing draft. Preserve evidence of failures. Never use a mocked service as proof of live integration.
- Run relevant build, regression and accessibility checks. Add repeatable regression tests for reproduced blockers when possible.

## Independent release review

When delegation is authorized, use fresh independent critics for visual hierarchy and interaction, task continuity and keyboard accessibility, and domain-specific correctness. Give each the task, running build, necessary fixtures, benchmark evidence and unedited recording sections. Withhold previous verdicts and the intended fix. Require direct interaction for behavioral claims. Use this brief.

> Try to disprove parity. Complete the task cold, interrupt it, return by another path and test failure recovery. Compare the strongest relevant reference at the same scale. Identify what to remove. Cite specific actions, screens or frames, measured evidence and any uncertainty. Give PASS, FAIL or UNVERIFIED per criterion. A smooth clip cannot establish the correctness of an unseen state. Missing evidence stays unverified.

Use independent self-audit passes if delegation is unavailable and disclose that limit. Reproduce objections, resolve them at their cause and review the affected workflows and adjacent regressions again. Keep the same bar across rounds. Never replace a dissenting reviewer to obtain approval. Require every in-scope criterion to pass on the final build with no unresolved consequential defect. If evidence is genuinely blocked, report the gap and the strongest supported conclusion. Distinguish expert assessment from user research.

Deliver the working changes, concise comparison and iteration evidence, remaining limitations and a real walkthrough when requested. Show cause and effect at normal speed, include recovery and keyboard paths, and verify final duration. Never claim universal parity from a sample.
