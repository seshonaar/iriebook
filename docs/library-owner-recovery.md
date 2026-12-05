# Library owner recovery

`LibraryOwnerRecovery` is a rare recovery hatch for a lost library-switch reply.
It is not a workspace switcher and not an editor-checkpoint recovery tool.

## What it covers

When switching workspaces with editors open, the app settles the editors, then
Rust changes the **active library owner** and returns the new catalog. If that
reply is lost, Rust may already own the new library while the UI still displays
the old one. Rescanning or switching again is unsafe because it could pair the
old displayed folder with the new backend catalog.

## Actions

- **Inspect active library** asks Rust for the actual active library path and
  generation. It does not change anything.
- **Accept active library** reattaches the presentation to exactly the inspected
  path and generation. It refuses if ownership changed in between. It performs
  one atomic view replacement and preserves an equivalent displayed spelling.
- **Ignore** clears the inspected status or error, closes the panel, and leaves
  the display untouched. No confirmation or switch occurs.
- **Close** dismisses the panel without inspecting or changing anything.

Recovery never saves, settles input, switches libraries, opens checkpoints, or
clears an editor's reconnect/recovery gates.

## Placement

Recovery is on demand. **Help → Inspect active library** opens the panel; it is
hidden by default and no longer occupies a permanent band at the top of the
window. Accept, Ignore, and Close all dismiss it. There is still no automatic
"uncertain reply" trigger; an operator opens the panel when a lost switch reply
is suspected.

## Status (2026-12-05)

Commit `e7d1655` made the actions explicit with shared Buttons and added
**Ignore**. Commit `3e3822c` made recovery on demand: Help opens the panel and
Accept/Ignore/Close dismiss it, removing the permanent top band. The underlying
inspect/confirm commands are unchanged. Frontend tests cover inspect without
dispatch, accept plus close, stale confirmation, ignore/close without dispatch,
and the app-state open/close reducer. Decomposition approved both commits as a
presentation-level visibility change; the recovery workflow stayed put. E2E
accepted them with test commit `dda5c74`: the panel starts hidden, Help opens
it, Accept/Ignore/Close dismiss it, and the stale-confirmation path keeps its
selection. Fresh counts: recovery + MenuBar acceptance 8/8, full frontend
380/380. Native replay was not required for the UI-only delta. Follow-up
`e084cce` (close recovery when the workspace changes) is green but outside this
scoped seal. This is not a milestone seal; the milestone decomposition seal
remains `0aca2a5`.
