import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { BookOutputLink } from "../bindings";
import en from "../i18n/locales/en";
import { BookOutputLinks } from "./BookOutputLinks";

function output(overrides: Partial<BookOutputLink>): BookOutputLink {
  return {
    format: "epub",
    path: "/tmp/book.epub",
    display_name: "epub",
    status: { state: "fresh", built_at: "2026-12-30T10:00:00Z" },
    ...overrides,
  };
}

describe("BookOutputLinks", () => {
  afterEach(cleanup);

  it("keeps fresh links in the normal link color without a warning icon", () => {
    render(<BookOutputLinks outputs={[output({})]} onOpenOutput={vi.fn()} />);

    const link = screen.getByRole("button", { name: "epub" });
    expect(link).toHaveClass("text-sky-300", "hover:text-sky-200");
    expect(link).toHaveAttribute("data-output-status", "fresh");
    expect(screen.queryByTestId("book-output-outdated-icon")).not.toBeInTheDocument();
    expect(screen.queryByTestId("book-output-unknown-icon")).not.toBeInTheDocument();
  });

  it("colors outdated links amber and lists each stale reason in the tooltip", () => {
    render(
      <BookOutputLinks
        outputs={[
          output({
            status: {
              state: "outdated",
              built_at: "2026-12-30T10:00:00Z",
              reasons: ["manuscript_changed", "cover_changed"],
            },
          }),
        ]}
        onOpenOutput={vi.fn()}
      />
    );

    const link = screen.getByRole("button", { name: "epub" });
    expect(link).toHaveClass("text-amber-300", "hover:text-amber-200");
    expect(link).toHaveAttribute("data-output-status", "outdated");
    expect(screen.getByTestId("book-output-outdated-icon")).toBeInTheDocument();
    expect(link.getAttribute("title")).toContain("metadata.outputs.outdated");
    expect(link.getAttribute("title")).toContain(
      "metadata.outputs.reasons.manuscript_changed"
    );
    expect(link.getAttribute("title")).toContain("metadata.outputs.reasons.cover_changed");
    expect(link.getAttribute("title")).toContain("metadata.outputs.builtAt");
  });

  it("shows legacy builds as muted unknown with an unknown indicator", () => {
    render(
      <BookOutputLinks
        outputs={[output({ display_name: "pdf", format: "pdf", status: { state: "unknown" } })]}
        onOpenOutput={vi.fn()}
      />
    );

    const link = screen.getByRole("button", { name: "pdf" });
    expect(link).toHaveClass("text-muted-foreground", "hover:text-foreground");
    expect(link).toHaveAttribute("data-output-status", "unknown");
    expect(screen.getByTestId("book-output-unknown-icon")).toBeInTheDocument();
    expect(link.getAttribute("title")).toContain("metadata.outputs.unknown");
  });

  it("defines every output tooltip key under the metadata namespace", () => {
    const outputs = en.metadata.outputs;
    expect(outputs.fresh).toBeTruthy();
    expect(outputs.outdated).toBeTruthy();
    expect(outputs.unknown).toBeTruthy();
    expect(outputs.builtAt).toContain("{{time}}");
    for (const reason of [
      "manuscript_changed",
      "metadata_changed",
      "cover_changed",
      "cover_embedding_changed",
      "content_images_changed",
      "book_config_changed",
      "copyright_changed",
      "pdf_profile_changed",
      "generator_changed",
      "output_changed",
    ] as const) {
      expect(outputs.reasons[reason]).toBeTruthy();
    }
    expect("outputs" in en.metadata.display).toBe(false);
  });

  it("opens the selected output and renders nothing when empty", async () => {
    const user = userEvent.setup();
    const onOpenOutput = vi.fn();
    const { container } = render(
      <BookOutputLinks outputs={[output({})]} onOpenOutput={onOpenOutput} />
    );

    await user.click(screen.getByRole("button", { name: "epub" }));
    expect(onOpenOutput).toHaveBeenCalledWith("/tmp/book.epub");

    cleanup();
    const empty = render(<BookOutputLinks outputs={[]} onOpenOutput={onOpenOutput} />);
    expect(empty.container).toBeEmptyDOMElement();
    expect(container).toBeDefined();
  });
});
