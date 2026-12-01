# Knowledge-review budget acceptance

Scoped acceptance for `eb65f4e` (`fix(translation): budget knowledge review by its compact answer`).

## Decision

The E2E matrix needs **one service-level acceptance case**, not a new native journey.

The failure was a deterministic budget choice inside the UI service. A native case would need a
full 33k-token chapter, accepted translation, and before draft just to reach the same arithmetic;
that duplicates the core regression and makes the native suite slow and fragile. The service
test exercises the real `TranslationKnowledgeRevisionService::start` with a medium-effort,
million-window connection and a whole-chapter review.

## Evidence

- `iriebook/tests/translation_knowledge_revision.rs`:
  `a_full_chapter_review_fits_the_review_budget_not_the_translation_one` — **PASS**
  - assessment budget refuses the whole chapter at medium effort;
  - review budget plans it.
- `iriebook-ui-common/tests/translation_knowledge_revision_service.rs`:
  `a_medium_effort_large_window_knowledge_review_is_planned_by_the_service` — **PASS**
  - real UI service returns `planned`;
  - context window remains 1,000,000;
  - available input is above 900,000 tokens.
- `npm run build` — **PASS** on the current shared working tree.
- `e2e-guided-workflow-test.js` — **PASS** on the current shared working tree (existing guided
  knowledge UI journey remains healthy).

No production edits. Test-only.
