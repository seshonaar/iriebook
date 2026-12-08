import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { BuildReportProvider, useBuildReport } from "./BuildReportContext";
import type { BuildReportView } from "../bindings";

function report(bookName: string): BuildReportView {
  return {
    book_path: `/books/${bookName}.md`,
    book_name: bookName,
    source: "google_docs",
    requested: { embed_cover: true, epub: true, pdf: false, azw3: false },
    produced: [],
    outcome: { status: "blocked", findings: [] },
    message: "Ebook not generated",
    word_stats: null,
    output_path: null,
  };
}

function Harness() {
  const { showBuildReport } = useBuildReport();
  return (
    <button onClick={() => {
      showBuildReport(report("First"));
      showBuildReport(report("Second"));
    }}>
      queue
    </button>
  );
}

describe("BuildReportProvider", () => {
  afterEach(cleanup);

  it("keeps every queued report so a batch cannot hide a blocked book", async () => {
    const user = userEvent.setup();
    render(
      <BuildReportProvider>
        <Harness />
      </BuildReportProvider>
    );

    await user.click(screen.getByText("queue"));

    expect(screen.getByText(/First/)).toBeInTheDocument();
    expect(screen.queryByText(/Second/)).not.toBeInTheDocument();

    await user.click(screen.getByTestId("build-report-close"));

    expect(screen.getByText(/Second/)).toBeInTheDocument();
  });
});
