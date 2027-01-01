//! Independent shell acceptance for the Content images workspace tab:
//! it sits directly after Cover designs and opens the live read-only catalog
//! using the shared active-book selection seeded through the real app provider.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import App from "./App";
import { commands } from "./bindings";

vi.mock("./hooks/useSession", async () => {
  const React = await import("react");
  const { useAppContext } = await import("./contexts/AppContext");
  const { setLibraryView } = await import("./contexts/actions");
  const books = [
    {
      path: "/library/alpha/manuscript.md",
      display_name: "Alpha",
      selected: false,
      cover_image_path: null,
      metadata: null,
      google_docs_sync_info: null,
      git_changed_files: [],
    },
    {
      path: "/library/beta/manuscript.md",
      display_name: "Beta",
      selected: false,
      cover_image_path: null,
      metadata: null,
      google_docs_sync_info: null,
      git_changed_files: [],
    },
  ];
  return {
    SESSION_SAVE_DEBOUNCE_MS: 500,
    useSession: () => {
      const { dispatch } = useAppContext();
      const seeded = React.useRef(false);
      React.useEffect(() => {
        if (seeded.current) return;
        seeded.current = true;
        void dispatch(setLibraryView("/library", books, 0));
      }, [dispatch]);
    },
  };
});

vi.mock("./hooks/useProcessingEvents", () => ({
  useProcessingEvents: () => undefined,
}));

vi.mock("./hooks/useFolderSelection", () => ({
  useFolderSelection: () => async () => undefined,
}));

vi.mock("./components/MenuBar", () => ({ MenuBar: () => null }));
vi.mock("./components/LibraryOwnerRecovery", () => ({ LibraryOwnerRecovery: () => null }));
vi.mock("./components/BookList", () => ({ BookList: () => null }));
vi.mock("./components/ProcessingPanel", () => ({ ProcessingPanel: () => null }));
vi.mock("./components/StatusBar", () => ({ StatusBar: () => null }));
vi.mock("./components/BookViewer", () => ({ BookViewer: () => null }));
vi.mock("./components/GitSyncPanel", () => ({ GitSyncPanel: () => null }));
vi.mock("./components/GitHistoryPanel", () => ({ GitHistoryPanel: () => null }));
vi.mock("./components/DiffViewer", () => ({ DiffViewer: () => null }));
vi.mock("./components/AnalysisResultsPanel", () => ({ AnalysisResultsPanel: () => null }));
vi.mock("./components/TranslationsPanel", () => ({ TranslationsPanel: () => null }));
vi.mock("./components/CoverDesignsTab", () => ({ CoverDesignsTab: () => null }));
vi.mock("@/components/ui/sonner", () => ({ Toaster: () => null }));

const mockedCommands = vi.mocked(commands);

describe("App Content images tab acceptance", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockedCommands.contentImagesState.mockReset();
    mockedCommands.contentImagesState.mockResolvedValue({
      status: "ok",
      data: {
        images: [
          {
            relative_path: "images/map.png",
            path: "/library/alpha/images/map.png",
            width_px: 32,
            height_px: 16,
            byte_size: 128,
            revision: "11",
            used: true,
            layout: {
              description: null,
              width: null,
              height: null,
              anchor: null,
              page_break: false,
              page_container: "full-page" as const,
              page_fill: null,
              placement: null,
            },
            syntax: "[IMAGE: images/map.png]",
          },
        ],
        chapters: [],
        has_dedication: false,
      },
    });
  });

  afterEach(cleanup);

  it("sits directly after Cover designs and opens the catalog for the seeded active book", async () => {
    const user = userEvent.setup();
    render(<App />);

    const tabs = await screen.findAllByRole("tab");
    const labels = tabs.map((tab) => tab.textContent);
    expect(labels.slice(0, 4)).toEqual([
      "common.navigation.books",
      "cover.designs.tab",
      "contentImages.tab",
      "editor.tab",
    ]);
    expect(labels.indexOf("contentImages.tab")).toBe(
      labels.indexOf("cover.designs.tab") + 1
    );

    await user.click(screen.getByRole("tab", { name: "contentImages.tab" }));
    expect(
      await screen.findByTestId("content-images-list")
    ).toBeInTheDocument();
    expect(screen.getByTestId("content-image-row-images/map.png")).toHaveAttribute(
      "data-used",
      "true"
    );
    expect(screen.getByTestId("content-image-syntax-images/map.png")).toHaveTextContent(
      "[IMAGE: images/map.png]"
    );
    await waitFor(() =>
      expect(mockedCommands.contentImagesState).toHaveBeenCalledWith(
        "/library/alpha/manuscript.md"
      )
    );
    expect(
      screen.getByRole("combobox", { name: "contentImages.book.label" })
    ).toHaveTextContent("Alpha");
  });
});
