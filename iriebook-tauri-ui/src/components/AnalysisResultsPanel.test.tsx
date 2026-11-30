import { useEffect } from "react";
import { render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { commands, type BookInfo } from "../bindings";
import { AppProvider, useAppContext } from "../contexts/AppContext";
import { setBooks, setFolder } from "../contexts/actions";
import { AnalysisResultsPanel } from "./AnalysisResultsPanel";

const book: BookInfo = {
  path: "/library/book.md",
  display_name: "Book",
  selected: false,
  cover_image_path: null,
  metadata: null,
  google_docs_sync_info: null,
  git_changed_files: [],
};

function Harness() {
  const { dispatch } = useAppContext();
  useEffect(() => {
    dispatch(setFolder("/library"));
    dispatch(setBooks([book]));
  }, [dispatch]);
  return <AnalysisResultsPanel />;
}

function response(defaults: string) {
  return {
    status: "ok" as const,
    data: {
      stats: { total_words: 3, unique_words: 2, excluded_count: 1, top_words: [["care", 1] as [string, number]] },
      was_cached: false,
      cache_timestamp: 123,
      language: "ro",
      selection: "metadata" as const,
      defaults,
      defaults_policy_version: 1,
    },
  };
}

beforeEach(() => {
  vi.clearAllMocks();
});

it("renders Romanian defaults from the typed response and passes the library root", async () => {
  vi.mocked(commands.getBookAnalysis).mockResolvedValue(response("romanian"));
  render(<AppProvider><Harness /></AppProvider>);

  expect(await screen.findByTestId("analysis-language-defaults")).toHaveTextContent(
    "analysis.languageDefaults.label: analysis.languageDefaults.romanian"
  );
  expect(commands.getBookAnalysis).toHaveBeenCalledWith("/library/book.md", "/library", false);
});

it("renders the explicit no-defaults disclosure for generic languages", async () => {
  vi.mocked(commands.getBookAnalysis).mockResolvedValue(response("none"));
  render(<AppProvider><Harness /></AppProvider>);

  expect(await screen.findByTestId("analysis-language-defaults")).toHaveTextContent(
    "analysis.languageDefaults.label: analysis.languageDefaults.none"
  );
});
