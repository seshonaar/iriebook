# Selection controls

Choice fields use the shared `Select` control instead of a native `<select>`. Its menu is rendered
outside dialog and pane scroll containers, stays within the viewport, and scrolls internally so
every option remains reachable regardless of list length. Keyboard navigation, typeahead,
disabling, labels and empty-value options follow the same behavior everywhere the control is used.

Discovered AI models use the shared searchable `Combobox`. Filtering and selection happen in one
control: typing narrows the discovered models in place, and the list scrolls within the viewport
while showing each model identity and optional context window.

The transparent overlay selector in the Markdown editor toolbar remains a native `<select>`: it is
an invisible hit area over a custom label, kept for its contracted keyboard and driver behavior.
