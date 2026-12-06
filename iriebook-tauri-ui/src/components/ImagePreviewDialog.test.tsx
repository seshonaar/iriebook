import { StrictMode } from "react";
import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { ImagePreviewDialog } from "./ImagePreviewDialog";

function renderDialog() {
  return render(
    <StrictMode>
      <ImagePreviewDialog
        open
        onOpenChange={() => {}}
        src="cover.png"
        alt="Book cover"
      />
    </StrictMode>
  );
}

function defineViewport(width: number, height: number) {
  const viewport = screen.getByTestId("image-preview-viewport");
  Object.defineProperty(viewport, "clientWidth", { value: width, configurable: true });
  Object.defineProperty(viewport, "clientHeight", { value: height, configurable: true });
  return viewport;
}

function loadImage(naturalWidth = 1200, naturalHeight = 1800) {
  const image = screen.getByRole("img", { name: "Book cover" });
  Object.defineProperty(image, "naturalWidth", { value: naturalWidth, configurable: true });
  Object.defineProperty(image, "naturalHeight", { value: naturalHeight, configurable: true });
  fireEvent.load(image);
  return image;
}

describe("ImagePreviewDialog", () => {
  it("fits the whole cover inside the preview viewport after loading", () => {
    renderDialog();
    defineViewport(400, 600);
    const image = loadImage();

    expect(image).toHaveStyle({ width: "400px", height: "600px" });
  });

  it("keeps the fitted size when the image finishes loading before mount effects", () => {
    renderDialog();
    defineViewport(400, 600);
    const image = loadImage();

    // A later render (for example from the open effect) must not drop the
    // measured size and fall back to the image's natural dimensions.
    fireEvent.click(screen.getByTestId("image-preview-reset"));
    expect(image).toHaveStyle({ width: "400px", height: "600px" });
  });

  it("scrolls on a plain wheel instead of zooming", () => {
    renderDialog();
    const viewport = defineViewport(400, 600);
    const image = loadImage();

    fireEvent.wheel(viewport, { deltaY: 240 });

    expect(image).toHaveStyle({ width: "400px", height: "600px" });
  });

  it("zooms on ctrl+wheel and returns to fit with the reset control", () => {
    renderDialog();
    const viewport = defineViewport(400, 600);
    const image = loadImage();

    fireEvent.wheel(viewport, { deltaY: -120, ctrlKey: true });
    expect(image.style.width).not.toBe("400px");

    fireEvent.click(screen.getByTestId("image-preview-reset"));
    expect(image).toHaveStyle({ width: "400px", height: "600px" });
  });

  it("keeps the zoom controls inside the dialog, above the image", () => {
    renderDialog();
    defineViewport(400, 600);
    loadImage();

    const controls = screen.getByTestId("image-preview-controls");
    expect(controls).toBeInTheDocument();
    expect(controls.className).toContain("z-20");
  });
});
