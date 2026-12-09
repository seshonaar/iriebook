import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { AppProvider, useAppContext } from "../contexts/AppContext";
import { commands } from "../bindings";
import { PdfProfileSelector } from "./PdfProfileSelector";

const mockedCommands = vi.mocked(commands);

function ProfileProbe() {
  const { state } = useAppContext();
  return (
    <span data-testid="active-profile">
      {state.publicationOptions.pdf_profile ?? ""}
    </span>
  );
}

describe("PdfProfileSelector", () => {
  beforeEach(() => {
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
          identifier_display: "simple",
        },
      ],
    });
    mockedCommands.setPdfProfile.mockResolvedValue({
      status: "ok",
      data: null,
    });
  });

  afterEach(cleanup);

  it("shows the shared profile and persists a change", async () => {
    const user = userEvent.setup();
    render(
      <AppProvider>
        <PdfProfileSelector />
        <ProfileProbe />
      </AppProvider>
    );

    expect(await screen.findByText(/Draft2Digital/)).toBeInTheDocument();
    expect(screen.getByTestId("active-profile")).toHaveTextContent(
      "draft_2_digital"
    );

    await user.click(screen.getByTestId("pdf-profile-selector-trigger"));
    await user.click(await screen.findByText(/Bookbite/));

    await waitFor(() => {
      expect(screen.getByTestId("active-profile")).toHaveTextContent("bookbite");
    });
    expect(mockedCommands.setPdfProfile).toHaveBeenCalledWith("bookbite");
  });

  it("renders without a crash before the profile list arrives", () => {
    mockedCommands.getPdfPageProfiles.mockReturnValueOnce(undefined as any);

    render(
      <AppProvider>
        <PdfProfileSelector />
      </AppProvider>
    );

    expect(screen.getByTestId("pdf-profile-selector-trigger")).toHaveTextContent(
      "draft_2_digital"
    );
  });
});
