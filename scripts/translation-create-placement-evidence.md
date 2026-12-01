# Native evidence — creation placement and automatic edition folders

Scope: test-only native scripts for moving **Create translation edition** to Translations and
removing the Edition folder input.

- Test-only commit: this commit (parent `c67684b`)
- Production at run time: shared working tree, uncommitted
- Native driver: `tauri-driver` + WebKitWebDriver

## Results

- `e2e-translation-acceptance-test.js`: **6/6 PASS**
  - Books has no visible edition creation control.
  - Translations opens the form with the source manuscript preselected.
  - Creation opens the new edition on Translations.
  - Hidden Books filter does not replace normal Books/Translations navigation.
  - Original processing checkbox, current book, refresh, metadata, and deletion checks pass.
- `e2e-translation-test.js`: **PASS**
  - First same-language creation allocated `translations/en`.
  - Second same-language creation allocated `translations/en-2`.
  - The first edition's manuscript bytes were unchanged by the second creation.
  - All three Books rows survived Books/Translations navigation.

Fixture retained at `/tmp/opencode/translation-e2e-Q8bwyO` during the run.

## Not run

The full native suite and full frontend/Rust suites were intentionally not rerun for this
scoped test-script change.
