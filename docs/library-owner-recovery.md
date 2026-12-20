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
