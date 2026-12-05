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
- **Ignore** clears the inspected status or error and leaves the display
  untouched. No confirmation, switch, or dispatch occurs.

Recovery never saves, settles input, switches libraries, opens checkpoints, or
clears an editor's reconnect/recovery gates.

## Placement

The component renders whenever a workspace is selected because there is no
"uncertain reply" flag to condition on. It therefore appears as a small band at
the top of the main window. Moving it under **Help** or showing it only after an
uncertain switch are future placement options; neither changes the recovery
contract.

## Status (2026-12-05)

Commit `e7d1655` makes the actions explicit with the shared Button components
and adds **Ignore**; the underlying inspect/confirm commands are unchanged.
Frontend tests cover inspect without dispatch, accept, stale confirmation, and
ignore without dispatch. Decomposition review and native acceptance are
pending. This is not a milestone seal; the milestone decomposition seal remains
`0aca2a5`.
