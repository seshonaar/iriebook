# Publication readiness panel

Status: dormant since 2026-12-05.

The translation publication-readiness surface is
`iriebook-tauri-ui/src/components/editor/PublicationPanel.tsx`. Commit
`2385d29` removed its only mount point, the **Publication readiness** details
box in the book viewer. The component, its rules, and its
`translation.publication.*` strings remain together.

## Ownership

The translation publication workflow owns the panel. It is not cover-owned and
does not share state with the DesignCraft cover panel. No backend, command, or
publication API changed when the mount was removed.

## Re-mount condition

Re-mount the panel when readiness is deliberately surfaced again, either in the
book viewer or in a dedicated publication view. Do not reimplement the readiness
rules in another component; mount this owner instead.

## Tests

The panel's tests stay active (`PublicationPanel.test.tsx`), so its behavior
remains pinned while dormant. `BookViewer.acceptance.test.tsx` pins the current
absence of the book-viewer box. If the panel is deleted in a future cleanup,
remove both together rather than leaving an untested component.
