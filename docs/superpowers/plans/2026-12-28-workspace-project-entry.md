# Workspace Project Entry Implementation Plan

**Goal:** One native project context for chat, files, terminals and annotation.
**Spec:** `docs/superpowers/specs/2026-12-28-workspace-project-entry-design.md` (approved conversation requirements).
**Method:** Inline TDD; one independent final reviewer, then RED→GREEN fixes/full regression; real native workflow evidence before claim. No push. Continue existing clean private annotai/dev; core and desktop unchanged unless actual host limit demands separately documented adjustment.

- [x] 1. Current-workspace binding: route validation, auto read-only open/missing/error/enable states, no arbitrary root dialogs, safe settings selection. Tests mismatched input, stale project replies, missing-no-create, unknown drafts retained.
- [x] 2. Native entry: host draft slot + session create only on click, same-server/directory validation, no prompts/model or draft erasure; project/example navigation through native host. Session routing and cache lifecycle verified.
- [x] 3. Shared management selection: bounded persisted workspace settings used by GUI andAgent, stale/conflicting selection fails closed, no change of Human/Agent authority. Advanced settings explicit only.
- [x] 4. Native draft/existing/missing/enable and actual2.6.4backend tested, A/B stale/ownership covered in production-module tests (physical project picker and crosswindow UI not claimed). Full regression06all8PASS; one independentreview5Important fixed RED→GREEN, docs/localcommit. NoLLM/wholemilestoneacceptance.

Review focus: actual native project flow not isolated editor setup; GUI-Agent same root+management; route changes across awaits never retarget I/O; pending gestures/errors not evicted; permissions/no model calls; imported/existing project data unchanged.
