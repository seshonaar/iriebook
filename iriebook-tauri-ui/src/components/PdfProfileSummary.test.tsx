import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { PdfProfileState } from "../bindings";
import { PdfProfileSummary } from "./PdfProfileSummary";

const profile: PdfProfileState = {
  active_profile: "bookbite",
  active_label: "Bookbite",
  width: "148mm",
  height: "210mm",
  identifier_display: "biblioteca_nationala_romaniei",
  profile_path: "/library/book/profiles/pdf/bookbite/profile.json",
};

describe("PdfProfileSummary", () => {
  afterEach(cleanup);

  it("shows the inherited profile and one way to edit it", async () => {
    const user = userEvent.setup();
    const onEdit = vi.fn();
    render(<PdfProfileSummary profile={profile} onEdit={onEdit} />);

    expect(screen.getByTestId("pdf-profile-summary")).toHaveTextContent("Bookbite");
    expect(screen.getByTestId("pdf-profile-summary")).toHaveTextContent("148mm × 210mm");
    expect(screen.getByTestId("pdf-profile-summary")).toHaveTextContent(
      "pdfProfile.book.globalProfile"
    );

    await user.click(screen.getByTestId("pdf-profile-edit-open"));
    expect(onEdit).toHaveBeenCalled();
  });

  it("stays out of the way while a run is in progress", () => {
    render(<PdfProfileSummary profile={profile} onEdit={vi.fn()} disabled />);

    expect(screen.getByTestId("pdf-profile-edit-open")).toBeDisabled();
  });

  it("does not offer editing before the profile is known", () => {
    render(<PdfProfileSummary profile={null} onEdit={vi.fn()} />);

    expect(screen.getByTestId("pdf-profile-edit-open")).toBeDisabled();
  });
});
