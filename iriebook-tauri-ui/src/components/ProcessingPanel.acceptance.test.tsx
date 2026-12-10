import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { AppProvider } from "../contexts/AppContext";
import { BuildReportProvider } from "../contexts/BuildReportContext";
import { ProcessingPanel } from "./ProcessingPanel";

describe("ProcessingPanel publication settings", () => {
  afterEach(cleanup);

  it("opens the publication settings from the gear beside Generate ebook", async () => {
    const user = userEvent.setup();
    render(
      <AppProvider>
        <BuildReportProvider>
          <ProcessingPanel />
        </BuildReportProvider>
      </AppProvider>
    );

    expect(screen.queryByTestId("publication-settings")).not.toBeInTheDocument();

    await user.click(screen.getByTestId("publication-settings-open"));

    const panel = await screen.findByTestId("publication-settings");
    expect(panel).toBeInTheDocument();
    expect(screen.getByLabelText("EPUB")).toBeInTheDocument();
  });
});
