# Native evidence — guided chapter workflow and Manuscript / Chapter tools split

Test-only evidence for the guided Accept -> knowledge -> next-chapter journey.

- Parent production revision: shared working tree (uncommitted at run time)
- Native driver: `tauri-driver` + WebKitWebDriver
- Deterministic model fixture: `fake-knowledge-api.js`
- Final shared working-tree frontend build: **PASS** (`npm run build`)

## Results

- `e2e-guided-workflow-test.js`: **PASS**
  - accepted chapter one through the guided header action;
  - opened inline **Knowledge suggestions** with the existing `knowledge-revision` test id;
  - explicitly returned with **Back to translation**;
  - reopened with **Review knowledge suggestions**;
  - entered fullscreen before generating knowledge; inline review, return, and decisions
    all ran in fullscreen;
  - made one **Keep** and one **Dismiss** decision and saved them;
  - asserted durable `knowledge.json` contains the kept `ferryman` terminology entry and
    excludes the dismissed world fact;
  - used guided **Next chapter** to select Chapter Two while remaining in **Chapter view**.
- `e2e-translation-test.js`: **PASS**
  - Draft workflow shortcut focuses the header **Draft with AI** action;
  - Review & edit shortcut focuses the Manuscript translation;
  - assessment remains under **Chapter tools -> Review & assess**;
  - same-language folders `translations/en` and `translations/en-2` remain correct.

Final strengthened rerun against the shared working-tree build passed with fixtures at
`/home/andrei/.cache/opencode/translation-guided-e2e-ujK7Ad`.

A zero-suggestion guided review (Next chapter persisting `no_change` through `apply([])`) is
covered by widget tests and was not expanded into native scope.
