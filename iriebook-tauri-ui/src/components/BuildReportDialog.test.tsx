import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import { BuildReportDialog } from "./BuildReportDialog";
import type { BuildFindingView, BuildReportView } from "../bindings";

function report(overrides: Partial<BuildReportView>): BuildReportView {
  return {
    book_path: "/books/example-book.md",
    book_name: "Example Book",
    source: "local",
    requested: { embed_cover: true, epub: true, pdf: false, azw3: false },
    produced: [],
    outcome: { status: "built" },
    message: "Processed",
    word_stats: null,
    output_path: null,
    ...overrides,
  };
}

function finding(overrides: Partial<BuildFindingView>): BuildFindingView {
  return {
    kind: "unmatched_double_quote",
    role: "opening",
    line: 42,
    column: 12,
    context: 'She turned and said, "Wait for me.',
    context_mark_offset: 21,
    mark: '"',
    ...overrides,
  };
}

describe("BuildReportDialog", () => {
  afterEach(cleanup);

  it("shows the download step and lists every blocked finding", () => {
    render(
      <BuildReportDialog
        onClose={vi.fn()}
        report={report({
          source: "google_docs",
          outcome: {
            status: "blocked",
            findings: [
              finding({}),
              finding({
                kind: "unmatched_single_quote",
                role: "closing",
                line: 88,
                context: "and then she left.'",
                context_mark_offset: 18,
                mark: "'",
              }),
            ],
          },
          message: "Ebook not generated",
        })}
      />
    );

    expect(screen.getByTestId("build-report-dialog")).toBeInTheDocument();
    expect(screen.getByTestId("build-report-title")).toHaveTextContent(
      "build.dialog.title.blocked"
    );
    // The manuscript genuinely arrived; the build is the part that did not finish.
    expect(screen.getByTestId("build-report-downloaded")).toBeInTheDocument();
    expect(screen.getByTestId("build-report-status")).toHaveTextContent(
      "build.dialog.steps.blocked"
    );
    expect(screen.getAllByTestId("build-finding")).toHaveLength(2);
    expect(screen.getAllByTestId("build-finding-mark")[0]).toHaveTextContent('"');
    expect(screen.getAllByTestId("build-finding-mark")[1]).toHaveTextContent("'");
    // Line numbers are labelled as manuscript lines, not Google Doc positions.
    expect(screen.getByText("build.dialog.findings.lineHint")).toBeInTheDocument();
  });

  it("shows a failed pipeline message without claiming a download", () => {
    render(
      <BuildReportDialog
        onClose={vi.fn()}
        report={report({
          outcome: { status: "failed", message: "pandoc is not installed" },
          message: "pandoc is not installed",
        })}
      />
    );

    expect(screen.getByTestId("build-report-title")).toHaveTextContent(
      "build.dialog.title.failed"
    );
    expect(screen.queryByTestId("build-report-downloaded")).not.toBeInTheDocument();
    expect(screen.getByTestId("build-report-failure")).toHaveTextContent(
      "pandoc is not installed"
    );
  });

  it("names the formats a successful build produced", () => {
    render(
      <BuildReportDialog
        onClose={vi.fn()}
        report={report({
          outcome: { status: "built" },
          produced: ["epub", "pdf", "azw3"],
          message: "Processed",
        })}
      />
    );

    expect(screen.getByTestId("build-report-title")).toHaveTextContent(
      "build.dialog.title.built"
    );
    const produced = screen.getByTestId("build-report-produced");
    expect(produced).toHaveTextContent("build.dialog.formats.label");
    expect(produced).toHaveTextContent("build.dialog.formats.epub");
    expect(produced).toHaveTextContent("build.dialog.formats.pdf");
    expect(produced).toHaveTextContent("build.dialog.formats.azw3");
  });

  it("keeps the offending mark visible inside its excerpt", () => {
    render(
      <BuildReportDialog
        onClose={vi.fn()}
        report={report({
          outcome: { status: "blocked", findings: [finding({})] },
        })}
      />
    );

    const mark = screen.getByTestId("build-finding-mark");
    expect(mark).toHaveTextContent('"');
    const row = screen.getByTestId("build-finding");
    expect(row.textContent).toContain("She turned and said,");
    expect(row.textContent).toContain("Wait for me.");
  });
});
