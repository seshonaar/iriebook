import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { AppProvider, useAppContext } from "../contexts/AppContext";
import { commands } from "../bindings";
import { PublicationSettings } from "./PublicationSettings";

const mockedCommands = vi.mocked(commands);

function OptionsProbe() {
  const { state } = useAppContext();
  return (
    <span data-testid="publication-options">
      {JSON.stringify(state.publicationOptions)}
    </span>
  );
}

function options(): Record<string, unknown> {
  return JSON.parse(screen.getByTestId("publication-options").textContent ?? "{}");
}

describe("PublicationSettings", () => {
  beforeEach(() => {
    mockedCommands.setPublicationOptions.mockResolvedValue({
      status: "ok",
      data: null,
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
      ],
    });
  });

  afterEach(cleanup);

  it("lists the ebook formats, embed cover and the shared PDF profile", () => {
    render(
      <AppProvider>
        <PublicationSettings />
      </AppProvider>
    );

    expect(screen.getByLabelText("EPUB")).toBeInTheDocument();
    expect(screen.getByLabelText("PDF")).toBeInTheDocument();
    expect(screen.getByLabelText("AZW3")).toBeInTheDocument();
    expect(screen.getByLabelText("processing.panel.options.embedCover")).toBeInTheDocument();
    expect(screen.getByTestId("pdf-profile-selector")).toBeInTheDocument();
  });

  it("persists a format change through the backend", async () => {
    const user = userEvent.setup();
    render(
      <AppProvider>
        <PublicationSettings />
        <OptionsProbe />
      </AppProvider>
    );

    await user.click(screen.getByLabelText("PDF"));

    await waitFor(() => expect(options().pdf).toBe(false));
    expect(mockedCommands.setPublicationOptions).toHaveBeenCalledWith(
      expect.objectContaining({ pdf: false })
    );
  });

  it("keeps EPUB on when AZW3 is enabled", async () => {
    const user = userEvent.setup();
    mockedCommands.setPublicationOptions.mockClear();
    render(
      <AppProvider>
        <PublicationSettings />
        <OptionsProbe />
      </AppProvider>
    );

    // EPUB is locked while AZW3 is on, so release it first.
    await user.click(screen.getByLabelText("AZW3"));
    await waitFor(() => expect(options().azw3).toBe(false));

    await user.click(screen.getByLabelText("EPUB"));
    await waitFor(() => expect(options().epub).toBe(false));

    await user.click(screen.getByLabelText("AZW3"));
    await waitFor(() => {
      const current = options();
      expect(current.azw3).toBe(true);
      expect(current.epub).toBe(true);
    });
    expect(mockedCommands.setPublicationOptions).toHaveBeenLastCalledWith(
      expect.objectContaining({ azw3: true, epub: true })
    );
  });

  it("persists the embed cover choice", async () => {
    const user = userEvent.setup();
    render(
      <AppProvider>
        <PublicationSettings />
        <OptionsProbe />
      </AppProvider>
    );

    await user.click(screen.getByLabelText("processing.panel.options.embedCover"));

    await waitFor(() => expect(options().embed_cover).toBe(false));
    expect(mockedCommands.setPublicationOptions).toHaveBeenCalledWith(
      expect.objectContaining({ embed_cover: false })
    );
  });
});
