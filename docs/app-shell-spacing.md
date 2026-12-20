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
