import type { CatPerch } from "./behavior";

const perchIds = new WeakMap<Element, string>();
let nextPerchId = 1;

const INTERACTIVE_SELECTOR =
  'button, a, input, select, textarea, [role="button"], [role="tab"], [role="checkbox"], [role="switch"]';

function perchIdFor(el: Element): string {
  const existing = perchIds.get(el);
  if (existing) return existing;
  const id = `cat-perch-${nextPerchId}`;
  nextPerchId += 1;
  perchIds.set(el, id);
  return id;
}

export function isInteractivePerchElement(el: Element): boolean {
  return el.matches(INTERACTIVE_SELECTOR);
}

export interface MeasuredPerches {
  width: number;
  height: number;
  perches: CatPerch[];
}

/**
 * Read the current window size and every visible `[data-cat-perch]` surface.
 * An element can opt in with `data-cat-perch="status" | "panel" | "control"`.
 */
export function readPerches(doc: Document = document): MeasuredPerches {
  const width =
    (typeof window !== "undefined" && window.innerWidth) ||
    doc.documentElement?.clientWidth ||
    1024;
  const height =
    (typeof window !== "undefined" && window.innerHeight) ||
    doc.documentElement?.clientHeight ||
    768;

  const perches: CatPerch[] = [];
  doc.querySelectorAll<HTMLElement>("[data-cat-perch]").forEach((el) => {
    if (el.hidden || el.closest("[hidden]")) return;
    if (typeof window !== "undefined" && typeof window.getComputedStyle === "function") {
      const style = window.getComputedStyle(el);
      if (style.display === "none" || style.visibility === "hidden") return;
    }
    const rect = el.getBoundingClientRect();
    if (rect.width < 24 || rect.height < 1) return;
    if (rect.bottom < 0 || rect.top > height) return;
    const panel = el.closest('[role="tabpanel"]');
    const activePanel = panel?.getAttribute("data-state") === "active";
    perches.push({
      id: perchIdFor(el),
      kind: el.dataset.catPerch || "panel",
      left: rect.left,
      right: rect.right,
      y: rect.top,
      interactive: isInteractivePerchElement(el),
      activePanel,
    });
  });

  return { width, height, perches };
}
