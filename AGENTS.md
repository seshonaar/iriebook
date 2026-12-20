# Standing milestone review and test ownership rules

These instructions apply to **all current and future milestones (Mx)**, including
translation M2–M6. They are not M2-only and must be retained after compaction.
Keep following the repository's other engineering and architectural instructions.

## Dedicated sessions, not subagents

Reuse the existing sessions through `opencode api`. Do not spawn replacement
subagents for these roles. If a session is unavailable or its identity is uncertain,
ask the maintainer rather than silently replacing it.

- Main implementation: `ses_e86a4a33cffeDXJucV6WIuPCQn`.
- Volatility-based decomposition reviewer: `ses_e83f783d6ffefcp2s145pGUVfS`.
- E2E implementer and acceptance reviewer: `ses_e8418847effexB4Lm3q8KHa0yJ`.

Include the sending session ID in messages. Use queued delivery normally; steering
is for urgent corrections. Send distinct, bounded assignments appropriate to each role.

## Strictly separate responsibilities

**Decomposition reviewer:** reviews ONLY compliance with
`iriebook/docs/volatility-based-design.md` (Righting Software): reasons for change,
volatility containment, components that change together, orchestration versus
algorithms, external-boundary encapsulation, stable utilities, dependency direction,
trait boundaries/injection, replaceable thin presentation adapters, and **policy
authority** (the Law of Policy Authority and Policy Authority Audit). Framework-specific
UI code (Tauri command wrappers, React/TypeScript components/hooks, or any UI-toolkit
adapter) never decides business behavior—not even through a boolean, default parameter
or optional scope field. It selects a core intent and explicit user choices only.
Managers own scope resolution, acceptance, defaults, sequencing and invariants. Core
features keep orchestration, policy and public contracts on the core/application
side—including framework-agnostic shared crates such as `iriebook-ui-common`; that
shared code is core, not a UI framework. Request contracts must express operations or
closed intents rather than
policy booleans, mode switches or optional scope fields that let presentation assemble
an operation or construct illegal states. Contract-boundary tests must guard manager
policy and intent selection, not merely isolated widgets with hand-built requests.
This is NOT a general correctness, concurrency, crash-recovery, data-integrity, or E2E
review. Mention those subjects here only to identify a concrete decomposition
violation and its coupled reasons for change. Its seal is decomposition approval,
nothing broader.

**E2E session:** owns IMPLEMENTING, RUNNING, DEBUGGING, and COMMITTING necessary E2E
tests, as well as acceptance evidence and its independent milestone seal. It does not
approve decomposition. Keep E2E code/tool work in that session so the main context
stays focused; return concise results, blockers, evidence locations, and commit IDs.
Report production bugs to the implementation session instead of editing production.
Commit passing test slices using conventional commits and test-only scope.

**Main implementation:** owns production changes, Rust/domain/resource tests, React
widget tests, and fixing reported production bugs. Do not move E2E test implementation
back here or substitute this session's green checks for the E2E session's evidence.

## Proportionate testing and handoffs

- Use headless Rust/React checks first. Add E2E only when lower-level tests are
  insufficient; do not duplicate every state-machine case through native UI.
- Send scoped readiness handoffs as relevant capabilities become runnable. Early
  acceptance planning is useful, but is not the E2E session's entire responsibility.
- Do not run native tests against absent controls. Preparation-only/read-only
  restrictions apply to that assignment, not permanently to the E2E role.
- Provide accessible, locatable controls and observable state; preserve agreed test
  environment contracts. Do not introduce production mocks or bypasses just for E2E.
- Native acceptance verifies durable disk/workflow truth where relevant, not merely
  pixels. Keep clean saved reopening distinct from explicit dirty-checkpoint resume.
- Tailor each milestone's acceptance matrix to its scope; M2's specific controls and
  five journeys are not a fixed checklist for every later milestone.
- Manager policy tests exercise core-owned operations and intents; adapter tests assert
  the gesture selects the right operation and passes only explicit user inputs. Do not
  accept UI-supplied policy booleans or optional scope fields as "just parameters", and
  do not hand-build requests in tests that production adapters never construct.

## Where logs live

Acceptance logs, decomposition review notes and seals, test/build transcripts, and trial-run
evidence go to `devlogs/` beside this repository — `../devlogs/` from the repo root — named
`YYYY-MM-DD-<slice>-<kind>.md`. That directory is outside version control, so no local
filesystem path belongs in a tracked file: always refer to it as `../devlogs/`, never as an
absolute path or a path containing a home directory. Do not open new evidence files inside
the repo; if one must stay local, add its pattern to `.gitignore` rather than committing it.

Contracts and specifications stay in `docs/`. Tracked docs describe behavior only:
do not put status blocks, production revision pins, seal state, progress records, or
evidence pointers in the repository. All seal state, review narratives, acceptance
evidence, blockers, push state, and milestone status live in `../devlogs/`.

Do not commit work history or status. Seal narratives, review evidence, observation
dispositions, carry confirmations, acceptance matrices, run summaries,
`Extension <sha>` notes and superseded records stay in `../devlogs/`. The test: if a
paragraph only makes sense to someone replaying the review rounds or tracking approval
status, it is a log, not a contract. When a slice's status changes, update its record
in `../devlogs/`; do not commit a status change to the repository.

## Completion gates and compaction recovery

Never declare a milestone complete without BOTH dedicated sessions' scoped seals:
volatility-based decomposition approval and E2E/acceptance approval. Interim reviews,
acceptance plans, earlier milestone approvals, and implementation test passes do not
replace final sign-offs on the relevant integrated work. If later relevant changes
invalidate reviewed evidence, request re-review. Do not force unnecessary native
tests merely to obtain a seal; the E2E session must justify its coverage choice.

Record each milestone's status in `../devlogs/`: production revision, decomposition
and E2E seal state, outstanding blockers or follow-ups, evidence pointers, push state,
and the next handoff. Do not paste the review narrative or status into `docs/`. After
compaction, read these instructions and the active milestone's devlog status before
assigning work or claiming completion. Do not infer approval from silence, a clean
tree, or a summary saying tests pass.
