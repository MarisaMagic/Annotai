# Annotation Workbench Refactor Implementation Plan

> **For agentic workers:** Use `executing-plans` inline. One independent whole-change review after native visual verification. Track progress in the plan-owned ledger.

**Goal:** Restore the approved A layout in the real desktop without regressing reliable annotation operations.
**Architecture:** Focused CommonJS UI components in the existing opt-in native plugin; reuse core/actions and add bounded presentation/navigation/follow state.
**Tech Stack:** Pinned Rune GUI contract1.22, existing private Bun, Rust/SQLite core, PowerShell owned-process capture.
**Spec:** `docs/superpowers/specs/2026-12-28-annotation-workbench-refactor-design.md` (approved conversation design transcribed).

## Global Constraints

- Keep data contracts, original sources, official environment and existing user work intact.
- No new renderer/service/dependency or model calls. No fake task/review/quality state.
- 1000 complete boxes,2048 canvas operations, bounded labels and caches. No tests inside desktop.
- Same-image1440×900 native visual evidence before further feature expansion.
- No push/publish. Do not stop to repeat settled design questions.

## Review Focus

- Hidden objects cannot receive selection/deletion through stale selection.
- Follow/navigation completions cannot steal focus or overwrite a newer Human draft.
- Cross-page browsing must retain explicit export scope and bounded image handles.
- Dense/clipped/Unicode labels must not obscure selected handles or drop geometry.
- Native rendering/keys and text/IME focus must be examined separately from pure test results.

## Tasks

- [x] **1 / R0–R1: Native workbench and same-frame proof.** Add `layout.js`, `presentation.js`, focused `components/`, custom icons; replace `panel.js`. RED layout/label budget/selection behavior tests; GREEN; run original GUI suite. Prepare fresh local visual project from existing authorized road assets via core operations. Capture real native main/inspector at1440×900 and inspect. Do not progress on visual mismatch.
- [x] **2 / R2: Complete usable editing.** Extend `actions.js`, `gallery.js`, `project_state.js`, localized menus/dialogs/empty/error/history/export. RED real actions for hidden hit filtering, focused shortcuts, cross-page navigation, open/select and save ownership; GREEN full GUI/core suites. Provide repeatable local examples through documented script and simple UI entry.
- [x] **3 / R3: Real event following.** Add explicit follow machine and route matching Agent submissions including noncurrent images through it. RED manual takeover/busy/late/source/project tests; GREEN. Display factual update counts only, no fabricated review or task controls.
- [x] **4 / R4: Acceptance, documentation, review.** Native captures and independent workflow/persistence checks completed; full regression03 all8groupsPASS, independent review6Important fixed with RED→GREEN. Examples separately opt-inPASS. PhysicalOS/IME,LLM and200MiB/longGPU gates remain explicitly open, not acceptance claims. Evidence retained. No publication.

For every task: failing behavior test → observe failure → implementation → passing task tests → existing suites → ledger evidence. UI is accepted by actual native captures, not constructor stubs.
