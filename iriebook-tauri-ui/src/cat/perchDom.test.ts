import { afterEach, describe, expect, it } from "vitest";
import { readPerches } from "./perchDom";

function rect(left: number, top: number, width: number, height: number): DOMRect {
  return {
    x: left,
    y: top,
    left,
    top,
    width,
    height,
    right: left + width,
    bottom: top + height,
    toJSON: () => ({}),
  } as DOMRect;
}

function setRect(el: Element, r: DOMRect) {
  el.getBoundingClientRect = () => r;
}

describe("Ducesa perch measurement", () => {
  afterEach(() => {
    document.body.innerHTML = "";
    Object.defineProperty(window, "innerWidth", { value: 1024, configurable: true });
    Object.defineProperty(window, "innerHeight", { value: 800, configurable: true });
  });

  it("reads visible perches and flags controls and active tab panels", () => {
    Object.defineProperty(window, "innerWidth", { value: 1024, configurable: true });
    Object.defineProperty(window, "innerHeight", { value: 800, configurable: true });

    const status = document.createElement("div");
    status.dataset.catPerch = "status";
    setRect(status, rect(0, 768, 1024, 32));
    document.body.appendChild(status);

    const panel = document.createElement("div");
    panel.setAttribute("role", "tabpanel");
    panel.dataset.state = "active";
    const card = document.createElement("div");
    card.dataset.catPerch = "panel";
    setRect(card, rect(40, 300, 400, 200));
    panel.appendChild(card);
    document.body.appendChild(panel);

    const control = document.createElement("button");
    control.dataset.catPerch = "control";
    setRect(control, rect(500, 320, 100, 40));
    document.body.appendChild(control);

    const hidden = document.createElement("div");
    hidden.dataset.catPerch = "panel";
    hidden.style.display = "none";
    setRect(hidden, rect(0, 400, 300, 100));
    document.body.appendChild(hidden);

    const unmeasured = document.createElement("div");
    unmeasured.dataset.catPerch = "panel";
    document.body.appendChild(unmeasured);

    const { width, height, perches } = readPerches(document);
    expect(width).toBe(1024);
    expect(height).toBe(800);
    expect(perches).toHaveLength(3);

    const statusPerch = perches.find((p) => p.kind === "status")!;
    expect(statusPerch).toMatchObject({
      left: 0,
      right: 1024,
      y: 768,
      interactive: false,
      activePanel: false,
    });

    const cardPerch = perches.find((p) => p.kind === "panel")!;
    expect(cardPerch).toMatchObject({ left: 40, right: 440, y: 300, activePanel: true });

    const controlPerch = perches.find((p) => p.kind === "control")!;
    expect(controlPerch).toMatchObject({ interactive: true });

    // Perch ids stay stable between measurements of the same element.
    expect(readPerches(document).perches.find((p) => p.kind === "status")?.id).toBe(statusPerch.id);
  });
});
