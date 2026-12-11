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
- Frontend suite: 367/367 across 69 files at `0ecaafa`.

## Status (2026-12-05)

Commit `0ecaafa` establishes the shared control typography. The decomposition
reviewer approved it at observed HEAD `8183876` as the right primitive-level
owner. Its enforcement observation is closed by naming the two compact-chrome
exceptions above; the app-wide blast radius and derived-class tests are recorded
as non-blocking.

E2E accepted it with test commit `44c5c05`: `default`/`sm`/`lg` all carry
`text-sm` and never `text-xs`, heights and padding hierarchy are unchanged, the
Cover variable labels use the shared Label with intact `for`/`id`, and no
Translation button overrides back to `text-xs`. Fresh counts: Button acceptance
+ CoverVariables acceptance 9/9, full frontend 373/373. jsdom cannot compute
`var()` font sizes or overflow, so the proof is class + built-CSS based; native
replay was waived for this UI-only delta. This is a scoped acceptance, not a
milestone seal; the milestone decomposition seal remains `4db873c`.
