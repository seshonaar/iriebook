import { useTranslation } from "react-i18next";
import { useAppContext } from "../contexts/AppContext";
import { setViewedBook } from "../contexts/actions";
import { EditionEditor } from "./editor/EditionEditor";
import { useEffect, useState } from "react";

export function TranslationsPanel() {
  const { t } = useTranslation();
  const { state, dispatch } = useAppContext();
  const active = state.viewedBookIndex === null ? null : state.books[state.viewedBookIndex];
  const [visited, setVisited] = useState<string[]>([]);
  const editionPath = active?.identity?.type === "translation" ? active.path : null;
  useEffect(() => {
    if (editionPath) setVisited(paths => paths.includes(editionPath) ? paths : [...paths, editionPath]);
  }, [editionPath]);
  return (
    <div className="flex flex-col gap-4">
      <label className="flex items-center gap-3">{t("editor.activeBook")}
        <select aria-label={t("editor.activeBook")} value={state.viewedBookIndex ?? ""}
          onChange={event => dispatch(setViewedBook(event.target.value === "" ? null : Number(event.target.value)))}>
          <option value="">{t("editor.chooseBook")}</option>
          {state.books.map((book, index) => <option key={book.path} value={index}>{book.display_name}</option>)}
        </select>
      </label>
      {active?.identity?.type !== "translation" && <p>{t("editor.chooseEdition")}</p>}
      {/* Keep visited widget input/history alive across book and tab switches. */}
      {visited.map(path => (
        <div key={path} hidden={editionPath !== path}>
          <EditionEditor bookPath={path} active={editionPath === path && state.activeTab === "translations"} />
        </div>
      ))}
    </div>
  );
}
