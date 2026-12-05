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

## Status (2026-12-05)

Commit `f13cad6` changed the non-translation branch from `p-6 lg:p-10` to the
values above. The decomposition reviewer confirmed it as presentation-only and
the shell as the right owner. Native visual acceptance is pending. This is not a
milestone seal; the milestone decomposition seal remains `0aca2a5`.
