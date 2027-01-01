//! Acceptance for direct wrap generation progress in the Cover panel
//! (production b75a440, docs/designcraft-covers.md f1d0900).
//!
//! Drives the real CoverPanel with a deferred Tauri export command to pin the
//! single Generate wrap action, pending spinner, label, aria-busy, polite status
//! line, control lockout, refresh/toast on success, and error recovery without
//! optimistic state.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { toast } from "sonner";
import { CoverPanel } from "./CoverPanel";
import { chooseOption } from "../test/select";
import coverCopy from "../i18n/locales/en/cover.json";
import {
  commands,
  type CoverFieldFormattingChoice,
  type CoverPanelState,
} from "../bindings";

const mockedCommands = vi.mocked(commands);

function formatting(choice: CoverFieldFormattingChoice) {
  return {
    choice,
    markdown: choice !== "literal",
    uppercase: choice === "uppercase",
  };
}

function panelState(overrides: Partial<CoverPanelState> = {}): CoverPanelState {
  return {
    design: {
      name: "canonical",
      sha256: "a".repeat(64),
      current_sha256: "a".repeat(64),
      stale: false,
      present: true,
      problem: null,
    },
    setup: {
      binding: "perfect_bound",
      printer: "Synthetic Printer",
      interior_paper: "Cream 80gsm",
      cover_stock: "Matte 300gsm",
      cover_finish: "Matte",
      trim_width_mm: 152.4,
      trim_height_mm: 228.6,
      bleed_mm: 3.175,
      bleed_uniform: true,
      fold_safety_mm: 5,
      minimum_spine_lettering_mm: 6.35,
      spine_mode: "given",
      spine_width_mm: 19.05,
      thickness_per_page_mm: null,
      leaf_caliper_mm: null,
      allowance_mm: null,
      page_count: 320,
      use_front_artwork_on_wrap: false,
    },
    artwork: {
      front: null,
      wrap: null,
      edge_top: null,
      edge_side: null,
      edge_bottom: null,
    },
    export_state: "never_exported",
    last_export: null,
    fields: [
      {
        name: "Title",
        kind: "standard",
        value: "",
        default_value: "Synthetic Title",
        formatting: formatting("literal"),
      },
      {
        name: "Blurb",
        kind: "standard",
        value: "",
        default_value: "",
        formatting: formatting("markdown"),
      },
    ],
    new_custom_formatting: formatting("literal"),
    custom_variables: [],
    custom_variables_error: null,
    custom_variables_path: "/tmp/book/cover.yaml",
    detected_page_count: 320,
    effective_cover: "book_root",
    effective_cover_path: "/tmp/book/cover.jpg",
    preview_path: null,
    preview_revision: null,
    preview_content_sha256: null,
    preview_stale: false,
    printed_edges_state: "never_exported",
    printed_edges_path: null,
    ...overrides,
  };
}

async function openPanelWithProfile() {
  const user = userEvent.setup();
  render(<CoverPanel bookPath="/tmp/book.md" />);
  await chooseOption(
    screen.getByRole("combobox", { name: "cover.output.label" }),
    /Draft2Digital/,
    user
  );
  await screen.findByTestId("cover-wrap-export");
  return user;
}

beforeEach(() => {
  vi.resetAllMocks();
  mockedCommands.coverPanelState.mockResolvedValue({
    status: "ok",
    data: panelState(),
  });
  mockedCommands.coverProfilePageCount.mockResolvedValue({
    status: "ok",
    data: 320,
  });
  mockedCommands.coverDesignsState.mockResolvedValue({
    status: "ok",
    data: {
      designs: [
        {
          name: "canonical",
          sha256: "a".repeat(64),
          thumbnail_path: "/tmp/work/.iriebook/design-thumbnails/canonical.png",
          used_by: ["book"],
          problem: null,
        },
      ],
    },
  });
  mockedCommands.getPdfPageProfiles.mockResolvedValue({
    status: "ok",
    data: [
      {
        profile: "draft_2_digital",
        label: "Draft2Digital",
        width: "5.5in",
        height: "8.5in",
        identifier_display: "simple",
      },
      {
        profile: "bookbite",
        label: "Bookbite",
        width: "148mm",
        height: "210mm",
        identifier_display: "biblioteca_nationala_romaniei",
      },
    ],
  });
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe("CoverPanel wrap export progress acceptance", () => {
  it("shows spinner, generating label, polite status, and disables controls while a profile export is pending", async () => {
    expect(coverCopy.wrap.generate).toBe("Generate wrap");
    expect(coverCopy.wrap.generating).toBe("Generating wrap…");
    expect("exporting" in coverCopy.wrap).toBe(false);
    expect(coverCopy.preview.wait).toBe("The renderer is working — this can take a moment.");
    expect(coverCopy.toasts.generated).toBe("Wrap generated.");
    expect(coverCopy.toasts.printedEdgesFailed).toBe(
      "Wrap generated, but the printed edges failed: {{message}}"
    );
    let resolveExport!: (value: Awaited<ReturnType<typeof commands.coverExportWrap>>) => void;
    mockedCommands.coverExportWrap.mockReturnValue(
      new Promise(resolve => { resolveExport = resolve; })
    );
    const user = await openPanelWithProfile();

    const exportButton = screen.getByTestId("cover-wrap-export");
    const saveButton = screen.getByTestId("cover-save-setup");
    expect(screen.queryByTestId("cover-wrap-preview")).not.toBeInTheDocument();
    expect(screen.queryByTestId("cover-open-wrap-preview")).not.toBeInTheDocument();
    expect(screen.queryByTestId("cover-open-printed-edges-preview")).not.toBeInTheDocument();
    expect(exportButton).toHaveAttribute("aria-busy", "false");
    expect(exportButton).toHaveTextContent("cover.wrap.generate");

    await user.click(exportButton);

    const status = await screen.findByTestId("cover-wrap-export-loading");
    expect(status).toHaveAttribute("role", "status");
    expect(status).toHaveAttribute("aria-live", "polite");
    expect(status).toHaveTextContent("cover.preview.wait");
    expect(exportButton).toHaveAttribute("aria-busy", "true");
    expect(exportButton).toHaveTextContent("cover.wrap.generating");
    expect(exportButton).toBeDisabled();
    const spinner = screen.getByTestId("cover-wrap-export-spinner");
    expect(spinner).toHaveAttribute("aria-hidden", "true");
    expect(spinner).toHaveClass("motion-safe:animate-spin");
    expect(screen.queryByTestId("cover-wrap-preview")).not.toBeInTheDocument();
    expect(saveButton).toBeDisabled();
    expect(mockedCommands.coverExportWrap).toHaveBeenCalledWith(
      "/tmp/book.md",
      320,
      "draft_2_digital"
    );
    expect(mockedCommands.coverExportWrap).toHaveBeenCalledTimes(1);

    await act(async () => {
      resolveExport({
        status: "ok",
        data: {
          panel: panelState({ export_state: "current" }),
          printed_edges_error: null,
        },
      });
    });

    await waitFor(() =>
      expect(screen.queryByTestId("cover-wrap-export-loading")).not.toBeInTheDocument()
    );
    expect(exportButton).toHaveAttribute("aria-busy", "false");
    expect(exportButton).toHaveTextContent("cover.wrap.generate");
    expect(exportButton).toBeEnabled();
    expect(screen.queryByTestId("cover-wrap-export-spinner")).not.toBeInTheDocument();
    expect(screen.queryByTestId("cover-wrap-preview")).not.toBeInTheDocument();
    expect(saveButton).toBeEnabled();
  });

  it("generates the wrap directly in one action, refreshes the panel, and warns when printed edges fail", async () => {
    const success = vi.spyOn(toast, "success").mockImplementation(() => "");
    const warning = vi.spyOn(toast, "warning").mockImplementation(() => "");
    mockedCommands.coverExportWrap.mockResolvedValue({
      status: "ok",
      data: {
        panel: panelState({ export_state: "current" }),
        printed_edges_error: "the printed edges need a full wrap picture",
      },
    });
    const user = await openPanelWithProfile();
    const exportButton = screen.getByTestId("cover-wrap-export");
    expect(exportButton).toHaveTextContent("cover.wrap.generate");

    await user.click(exportButton);

    await waitFor(() =>
      expect(mockedCommands.coverExportWrap).toHaveBeenCalledWith(
        "/tmp/book.md",
        320,
        "draft_2_digital"
      )
    );
    await waitFor(() =>
      expect(screen.getByTestId("cover-export-state")).toHaveAttribute("data-state", "current")
    );
    expect(success).toHaveBeenCalledWith("cover.toasts.generated");
    expect(warning).toHaveBeenCalledWith("cover.toasts.printedEdgesFailed");
    expect(exportButton).toHaveTextContent("cover.wrap.generate");
    expect(screen.queryByTestId("cover-wrap-preview")).not.toBeInTheDocument();
    expect(mockedCommands.openFile).not.toHaveBeenCalled();
  });

  it("clears export progress and re-enables controls while surfacing a refused worker result", async () => {
    let resolveExport!: (value: Awaited<ReturnType<typeof commands.coverExportWrap>>) => void;
    mockedCommands.coverExportWrap.mockReturnValue(
      new Promise(resolve => { resolveExport = resolve; })
    );
    await openPanelWithProfile();
    fireEvent.click(screen.getByTestId("cover-wrap-export"));
    await screen.findByTestId("cover-wrap-export-loading");

    await act(async () => {
      resolveExport({
        status: "error",
        error: {
          code: "resource_failure",
          message: "cover export worker failed",
        },
      });
    });

    await waitFor(() =>
      expect(screen.queryByTestId("cover-wrap-export-loading")).not.toBeInTheDocument()
    );
    const error = await screen.findByTestId("cover-error");
    expect(error).toHaveAttribute("role", "alert");
    expect(error).toHaveAttribute("data-error-code", "resource_failure");
    expect(error).toHaveTextContent("cover export worker failed");
    const exportButton = screen.getByTestId("cover-wrap-export");
    expect(exportButton).toHaveAttribute("aria-busy", "false");
    expect(exportButton).toHaveTextContent("cover.wrap.generate");
    expect(exportButton).toBeEnabled();
    expect(screen.queryByTestId("cover-wrap-preview")).not.toBeInTheDocument();
    expect(screen.queryByTestId("cover-wrap-export-spinner")).not.toBeInTheDocument();
  });
});
