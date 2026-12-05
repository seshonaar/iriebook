# UI control typography

Buttons and field labels share one typography across the app. Workspace surfaces
do not override these control sizes; dense workspaces adjust spacing and layout
instead. Compact application chrome has a small, explicit exception list.

## Buttons

Every `Button` size uses `text-sm`. The `default`, `sm`, and `lg` variants differ
only in height and padding:

- `sm`: compact height and padding, same `text-sm` text.
- `default`: standard height and padding.
- `lg`: taller primary action.

Icon-only buttons have no visible text but keep the shared icon sizing.

## Field labels

Field labels use the shared `Label` component (`text-sm font-medium`).
Secondary hints and status captions may remain `text-xs`, but they are not
control labels. New editors should use `Label` with `htmlFor`/`id` rather than
local `text-xs` spans.

## Surfaces

The Cover workspace and the Translation workspace both consume these primitives,
so their buttons and field labels match the main UI. This closes the earlier
Cover/Translation size gap without adding per-surface CSS.

## Compact chrome exceptions

Two application-chrome actions intentionally keep `text-xs` at `h-6` density
and are the only current exceptions:

- `StatusBar.tsx`: the **Show log** button.
- `GitHistoryPanel.tsx`: the hover **View changes** action per commit.

These are chrome, not workspace controls; new exceptions need the same
justification and should not leak into Cover, Translation, Metadata, or dialogs.

## Verification

- `components/ui/button.test.tsx` pins `text-sm` for `default`, `sm`, and `lg`
  and rejects the old `text-xs` small size.
- `CoverVariablesSection.test.tsx` pins the shared `text-sm font-medium` labels.
- Frontend suite: 367/367 across 69 files at `ea7c32e`.

## Status (2026-12-05)

Commit `ea7c32e` establishes the shared control typography. The decomposition
reviewer approved it at observed HEAD `a6c8d68` as the right primitive-level
owner. Its enforcement observation is closed by naming the two compact-chrome
exceptions above; the app-wide blast radius and derived-class tests are recorded
as non-blocking. Native acceptance is still pending. This is not a milestone
seal; the milestone decomposition seal remains `0aca2a5`.
