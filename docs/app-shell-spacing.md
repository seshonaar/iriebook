# App shell spacing

The top-level content wrapper owns the spacing between the menu bar and the
main view. Surface components should not add another top band.

## Non-translation views

Books, Cover designs, History, and Analysis share:

```
px-6 pb-6 pt-3 lg:px-10 lg:pb-10 lg:pt-4
```

The tab row therefore sits 12 px below the menu bar on small screens and 16 px
on desktop. Horizontal and bottom padding stay at the established 24/40 px
values.

## Translation view

The Translation workspace keeps its own denser layout:

```
p-3 sm:p-4
```

It is unchanged by the shell rule and manages its internal panes.

## Ownership

This is one shell decision, not a per-surface tweak. New non-translation views
inherit it automatically. If a view genuinely needs different density, change
the shell branch deliberately rather than adding nested top padding.

## Scroll ownership

The document itself never scrolls. `html`, `body`, and `#root` are pinned to
100% height with document overflow hidden, so the menu bar and status bar stay
in the viewport. Content scrolls only inside explicit panes (`overflow-auto`,
`min-h-0`); a new view must bring its own scroll container rather than relying
on document scrolling.

## Status (2026-12-05)

Commit `aa3bdbd` changed the non-translation branch from `p-6 lg:p-10` to the
values above. The decomposition reviewer confirmed it as presentation-only and
the shell as the right owner. E2E accepted it with test commit `d8e6707`:
non-translation uses `pt-3`/`lg:pt-4` with unchanged horizontal/bottom padding,
translation keeps `p-3 sm:p-4`, and Books/Cover designs/Changes/Analysis share
the wrapper. The initial `4ccf701` test read the shell with `node:fs`, which
broke `tsc`; `d8e6707` switched to the Vite `?raw` import and re-ran the checks.
Fresh counts: spacing acceptance 2/2, full frontend 387/387, `tsc --noEmit`
clean, and `npm run build` green.
jsdom cannot produce layout pixels, so the acceptance pins the class contract
and Tailwind scale rather than screenshots; a native screenshot pass remains
available if pixel-level proof is required. This is a scoped acceptance, not a
milestone seal; the milestone decomposition seal remains `4db873c`.

## Status (2026-12-06)

Commit `8c54bf2` pinned the document to the viewport (`html`, `body`, `#root`
at 100% height with document overflow hidden) after a WebKitGTK bug let wheel
gestures over the menu bar, page padding, or status bar scroll the shell past
the status bar into empty space. The decomposition reviewer approved it as
presentation-only at the shell owner; `99c3b9b` records the scroll contract
above. E2E accepted it with test commit `adf7bc6`: wheel over a tall Books pane
scrolls the pane, wheel over the menu bar, padding, or Show Log bar leaves
`window.scrollY` at 0 with the status bar visible, and the translation editor
still scrolls. At parent `cd9607b`, a menu-bar wheel moved `scrollY` to 100 and
shifted the status bar up by 100 px. This is a scoped acceptance, not a
milestone seal; the milestone decomposition seal remains `4db873c`.
