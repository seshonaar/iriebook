//! Acceptance for the Cover panel's wrap-measurement sidecar link.
//!
//! Verifies the link appears beside the exported wrap only when the core
//! supplies an existing sidecar path, opens that exact text file, stays
//! available for healthy legacy/profile/stale exports, and disappears when
//! the sidecar or the exported PDF is missing.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { CoverPanel } from "./CoverPanel";
import coverCopy from "../i18n/locales/en/cover.json";
import {
  commands,
  type CoverFieldFormattingChoice,
  type CoverLastExportView,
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

function lastExport(
  path: string,
  measurementsPath: string | null
): CoverLastExportView {
  return {
    path,
    measurements_path: measurementsPath,
    exported_at: "2026-12-26T12:00:00Z",
    pdf_standard: "pdf_x_1a",
    page_count: 320,
    binding: "perfect_bound",
    printer: "Synthetic Printer",
    interior_paper: "Cream 80gsm",
    cover_stock: "Matte 300gsm",
    cover_finish: "Matte",
    trim_width_mm: 152.4,
    trim_height_mm: 228.6,
    spine_mode: "given",
    spine_width_mm: 19.05,
    design_sha256: "a".repeat(64),
    metadata_title: "Synthetic Title",
    metadata_author: "Synthetic Author",
  };
}

function panelState(
  overrides: Partial<CoverPanelState> = {}
): CoverPanelState {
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
    wrap_preview_path: null,
    wrap_preview_revision: null,
    wrap_edges_preview_path: null,
    printed_edges_state: "never_exported",
    printed_edges_path: null,
    ...overrides,
  };
}

function arrangePanel(state: CoverPanelState) {
  mockedCommands.coverPanelState.mockResolvedValue({ status: "ok", data: state });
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
          thumbnail_path:
            "/tmp/work/.iriebook/design-thumbnails/canonical.png",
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
  mockedCommands.openFile.mockResolvedValue({ status: "ok", data: null });
});

afterEach(cleanup);

describe("CoverPanel wrap measurements acceptance", () => {
  it("shows Open measurements beside Open exported wrap and opens the legacy sidecar", async () => {
    expect(coverCopy.output.openMeasurements).toBe("Open measurements");
    const user = userEvent.setup();
    const sidecar =
      "/tmp/book/.iriebook/covers/exports/wrap-measurements.txt";
    const exported = "/tmp/book/.iriebook/covers/exports/wrap.pdf";
    arrangePanel(
      panelState({
        export_state: "current",
        last_export: lastExport(exported, sidecar),
      })
    );

    render(<CoverPanel bookPath="/tmp/book.md" />);

    const openExport = await screen.findByTestId("cover-open-export");
    const openMeasurements = screen.getByTestId("cover-open-measurements");
    expect(openExport).toHaveTextContent("cover.output.openExport");
    expect(openMeasurements).toHaveTextContent(
      "cover.output.openMeasurements"
    );
    expect(openExport.compareDocumentPosition(openMeasurements) &
      Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();

    await user.click(openMeasurements);
    await waitFor(() =>
      expect(mockedCommands.openFile).toHaveBeenCalledTimes(1)
    );
    expect(mockedCommands.openFile).toHaveBeenCalledWith(sidecar);
    expect(mockedCommands.openFile).not.toHaveBeenCalledWith(exported);
  });

  it("opens the profile-specific sidecar path", async () => {
    const user = userEvent.setup();
    const sidecar =
      "/tmp/book/.iriebook/covers/exports/bookbite/wrap-measurements.txt";
    arrangePanel(
      panelState({
        export_state: "current",
        last_export: lastExport(
          "/tmp/book/.iriebook/covers/exports/bookbite/wrap.pdf",
          sidecar
        ),
      })
    );

    render(<CoverPanel bookPath="/tmp/book.md" />);
    await user.click(await screen.findByTestId("cover-open-measurements"));

    expect(mockedCommands.openFile).toHaveBeenCalledWith(sidecar);
  });

  it("does not link a missing sidecar while keeping the exported wrap link", async () => {
    const exported = "/tmp/book/.iriebook/covers/exports/wrap.pdf";
    arrangePanel(
      panelState({
        export_state: "current",
        last_export: lastExport(exported, null),
      })
    );

    render(<CoverPanel bookPath="/tmp/book.md" />);

    expect(await screen.findByTestId("cover-open-export")).toBeInTheDocument();
    expect(
      screen.queryByTestId("cover-open-measurements")
    ).not.toBeInTheDocument();
    expect(screen.queryByText("cover.output.openMeasurements")).not.toBeInTheDocument();
  });

  it("hides both open links when the exported PDF is missing", async () => {
    arrangePanel(
      panelState({
        export_state: "missing",
        last_export: lastExport(
          "/tmp/book/.iriebook/covers/exports/wrap.pdf",
          "/tmp/book/.iriebook/covers/exports/wrap-measurements.txt"
        ),
      })
    );

    render(<CoverPanel bookPath="/tmp/book.md" />);
    await screen.findByTestId("cover-export-state");

    expect(
      screen.queryByTestId("cover-open-export")
    ).not.toBeInTheDocument();
    expect(
      screen.queryByTestId("cover-open-measurements")
    ).not.toBeInTheDocument();
  });

  it("keeps the sidecar link for an out-of-date export whose old PDF and sidecar remain", async () => {
    const user = userEvent.setup();
    const sidecar =
      "/tmp/book/.iriebook/covers/exports/wrap-measurements.txt";
    arrangePanel(
      panelState({
        export_state: "out_of_date",
        last_export: lastExport(
          "/tmp/book/.iriebook/covers/exports/wrap.pdf",
          sidecar
        ),
      })
    );

    render(<CoverPanel bookPath="/tmp/book.md" />);
    const openMeasurements = await screen.findByTestId(
      "cover-open-measurements"
    );
    expect(screen.getByTestId("cover-open-export")).toBeInTheDocument();

    await user.click(openMeasurements);
    expect(mockedCommands.openFile).toHaveBeenCalledWith(sidecar);
  });
});
