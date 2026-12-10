import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { AppProvider } from "../contexts/AppContext";
import { PublicationSettingsDialog } from "./PublicationSettingsDialog";

describe("PublicationSettingsDialog", () => {
  afterEach(cleanup);

  it("does not render the publication settings until opened", () => {
    render(
      <AppProvider>
        <PublicationSettingsDialog open={false} onOpenChange={() => {}} />
      </AppProvider>
    );

    expect(screen.queryByLabelText("EPUB")).not.toBeInTheDocument();
  });

  it("shows the publication settings in a titled dialog when opened", () => {
    render(
      <AppProvider>
        <PublicationSettingsDialog open onOpenChange={() => {}} />
      </AppProvider>
    );

    expect(screen.getByText("processing.settings.title")).toBeInTheDocument();
    expect(screen.getByLabelText("EPUB")).toBeInTheDocument();
    expect(screen.getByTestId("pdf-profile-selector")).toBeInTheDocument();
  });

  it("closes when the dialog dismiss control is used", async () => {
    const user = userEvent.setup();
    let open = true;
    render(
      <AppProvider>
        <PublicationSettingsDialog
          open={open}
          onOpenChange={(next) => {
            open = next;
          }}
        />
      </AppProvider>
    );

    await user.click(screen.getByRole("button", { name: /close/i }));
    expect(open).toBe(false);
  });
});
