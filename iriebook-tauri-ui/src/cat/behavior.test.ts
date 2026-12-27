import { describe, expect, it } from "vitest";
import {
  CAT_BASELINE_PX,
  CAT_DISPLAY_CELL,
  CAT_HOP_LAND_FRACTION,
  CAT_HOP_LAUNCH_FRACTION,
  chooseHomePerch,
  chooseWalkTarget,
  clampAnchor,
  perchAnchor,
  perchIsPettable,
  pickBubble,
  planAmbient,
  planPet,
  planReaction,
  hopDuration,
  positionAlongMove,
  validPerches,
  walkDuration,
  type CatMove,
  type CatPerch,
  type CatState,
  type CatWorld,
} from "./behavior";

function perch(overrides: Partial<CatPerch> = {}): CatPerch {
  return {
    id: "perch",
    kind: "panel",
    left: 100,
    right: 400,
    y: 300,
    interactive: false,
    activePanel: false,
    ...overrides,
  };
}

function world(overrides: Partial<CatWorld> = {}): CatWorld {
  return {
    width: 1024,
    height: 800,
    perches: [perch()],
    reducedMotion: false,
    ...overrides,
  };
}

function state(overrides: Partial<CatState> = {}): CatState {
  return {
    anchor: { x: 250, y: 300 },
    base: "idle",
    perchId: "perch",
    pinned: false,
    direction: 1,
    ...overrides,
  };
}

describe("Ducesa geometry", () => {
  it("keeps the whole sprite inside the viewport when clamping an anchor", () => {
    expect(clampAnchor({ x: -100, y: 0 }, 1024, 800)).toEqual({
      x: CAT_DISPLAY_CELL / 2,
      y: CAT_BASELINE_PX,
    });
    expect(clampAnchor({ x: 5000, y: 5000 }, 1024, 800)).toEqual({
      x: 1024 - CAT_DISPLAY_CELL / 2,
      y: 800 - (CAT_DISPLAY_CELL - CAT_BASELINE_PX),
    });
    expect(clampAnchor({ x: 512, y: 768 }, 1024, 800)).toEqual({ x: 512, y: 768 });
  });

  it("anchors a perch at its centre and rejects surfaces without headroom", () => {
    const w = world();
    expect(perchAnchor(perch(), w)).toEqual({ x: 250, y: 300 });
    expect(perchAnchor(perch({ y: 60 }), w)).toBeNull();
    expect(perchAnchor(perch({ right: 110 }), w)).toBeNull();
  });

  it("prefers the status bar as home, then a calm surface", () => {
    const w = world({
      perches: [
        perch({ id: "control", kind: "control", interactive: true, y: 320 }),
        perch({ id: "panel", kind: "panel", y: 300 }),
        perch({ id: "status", kind: "status", left: 0, right: 1024, y: 768 }),
      ],
    });
    expect(chooseHomePerch(w)?.perch.id).toBe("status");
    const withoutStatus = world({
      perches: [
        perch({ id: "control", kind: "control", interactive: true, y: 320 }),
        perch({ id: "panel", kind: "panel", y: 300 }),
      ],
    });
    expect(chooseHomePerch(withoutStatus)?.perch.id).toBe("panel");
  });

  it("only treats calm surfaces and a dragged custom spot as pettable", () => {
    const w = world({
      perches: [
        perch({ id: "calm", interactive: false }),
        perch({ id: "button", kind: "control", interactive: true }),
      ],
    });
    expect(perchIsPettable("calm", false, w)).toBe(true);
    expect(perchIsPettable("button", false, w)).toBe(false);
    expect(perchIsPettable("missing", false, w)).toBe(false);
    expect(perchIsPettable(null, true, w)).toBe(true);
  });

  it("walks within the current perch and respects a wide-enough span", () => {
    const w = world();
    const target = chooseWalkTarget(perch({ left: 100, right: 500, y: 300 }), { x: 300, y: 300 }, w, () => 0.9);
    expect(target).not.toBeNull();
    expect(target!.x).toBeGreaterThanOrEqual(100 + 18);
    expect(target!.x).toBeLessThanOrEqual(500 - 18);
    expect(target!.y).toBe(300);
    expect(Math.abs(target!.x - 300)).toBeGreaterThanOrEqual(24);
    expect(walkDuration({ x: 300, y: 300 }, target!)).toBeGreaterThanOrEqual(700);
    expect(chooseWalkTarget(perch({ left: 100, right: 150 }), { x: 125, y: 300 }, w, () => 0.5)).toBeNull();
  });

  it("walks in a straight line", () => {
    const from = { x: 100, y: 300 };
    const walk: CatMove = { to: { x: 300, y: 300 }, perchId: "perch", mode: "walk", durationMs: 800 };
    expect(positionAlongMove(from, walk, 0.5)).toEqual({ x: 200, y: 300 });
  });

  it("hops on a ballistic arc after a crouch and settles on landing", () => {
    const from = { x: 100, y: 300 };
    const to = { x: 300, y: 300 };
    const hop: CatMove = { to, perchId: "perch", mode: "hop", durationMs: hopDuration(from, to) };
    expect(positionAlongMove(from, hop, 0)).toEqual(from);
    expect(positionAlongMove(from, hop, CAT_HOP_LAUNCH_FRACTION - 0.01)).toEqual(from);
    expect(positionAlongMove(from, hop, CAT_HOP_LAND_FRACTION)).toEqual(to);
    expect(positionAlongMove(from, hop, 1)).toEqual(to);

    const atFlight = (t: number) =>
      positionAlongMove(
        from,
        hop,
        CAT_HOP_LAUNCH_FRACTION + t * (CAT_HOP_LAND_FRACTION - CAT_HOP_LAUNCH_FRACTION),
      );
    const quarter = atFlight(0.25);
    const half = atFlight(0.5);
    const threeQuarter = atFlight(0.75);
    // Constant horizontal velocity across equal time slices.
    expect(quarter.x).toBeCloseTo(150, 5);
    expect(half.x).toBeCloseTo(200, 5);
    expect(half.x - quarter.x).toBeCloseTo(threeQuarter.x - half.x, 5);
    // Symmetric parabola: equal heights either side of the apex.
    expect(quarter.y).toBeCloseTo(threeQuarter.y, 5);
    expect(quarter.y).toBeLessThan(300);
    expect(half.y).toBeLessThan(quarter.y);
  });

  it("hops higher and longer for longer jumps", () => {
    const short = hopDuration({ x: 0, y: 0 }, { x: 30, y: 0 });
    const long = hopDuration({ x: 0, y: 0 }, { x: 600, y: 0 });
    expect(short).toBeGreaterThanOrEqual(700);
    expect(long).toBeGreaterThan(short);
    expect(long).toBeLessThanOrEqual(1100);
  });
});

describe("Ducesa planning", () => {
  const roomy = world({
    perches: [
      perch({ id: "status", kind: "status", left: 0, right: 1024, y: 768 }),
      perch({ id: "panel", kind: "panel", left: 100, right: 500, y: 300 }),
      perch({ id: "control", kind: "control", left: 600, right: 700, y: 320, interactive: true }),
    ],
  });
  const onStatus = state({ anchor: { x: 512, y: 768 }, perchId: "status" });

  it("stays calm and never moves in reduced-motion mode", () => {
    const reduced = world({ ...roomy, reducedMotion: true });
    for (const value of [0, 0.1, 0.35, 0.5, 0.8, 0.99]) {
      const plan = planAmbient(reduced, onStatus, () => value);
      expect(plan.move).toBeUndefined();
      expect(["idle", "sleep", "meow"]).toContain(plan.clip);
    }
  });

  it("never wanders away from a dragged custom spot", () => {
    const pinned = state({ anchor: { x: 600, y: 500 }, perchId: null, pinned: true });
    for (const value of [0.1, 0.4, 0.6, 0.8, 0.99]) {
      const plan = planAmbient(world(), pinned, () => value);
      expect(plan.move).toBeUndefined();
      expect(plan.clip).not.toBe("walk");
      expect(plan.clip).not.toBe("hop");
    }
  });

  it("wakes a sleeping cat with a stretch or a calm sit", () => {
    const asleep = state({ ...onStatus, base: "sleep" });
    expect(planAmbient(roomy, asleep, () => 0.1).clip).toBe("stretch");
    expect(planAmbient(roomy, asleep, () => 0.8).clip).toBe("idle");
  });

  it("chooses weighted ambient activities while awake", () => {
    const sleep = planAmbient(roomy, onStatus, () => 0.1);
    expect(sleep.clip).toBe("sleep");
    expect(sleep.holdMs).toBeGreaterThanOrEqual(14000);
    expect(sleep.bubble).toBe("zzz");

    const walk = planAmbient(roomy, onStatus, () => 0.4);
    expect(walk.clip).toBe("walk");
    expect(walk.move?.mode).toBe("walk");
    expect(walk.move?.perchId).toBe("status");
    expect(walk.move?.durationMs).toBeGreaterThanOrEqual(700);

    const hop = planAmbient(roomy, onStatus, () => 0.6);
    expect(hop.clip).toBe("hop");
    expect(hop.move?.mode).toBe("hop");
    expect(hop.move?.durationMs).toBe(hopDuration(onStatus.anchor, hop.move!.to));
    expect(hop.move?.perchId).not.toBe("status");

    const meow = planAmbient(roomy, onStatus, () => 0.78);
    expect(meow.clip).toBe("meow");
    expect(["mrrp", "mew", "prrt", "mrrrow"]).toContain(meow.bubble);

    expect(planAmbient(roomy, onStatus, () => 0.87).clip).toBe("stretch");
    expect(planAmbient(roomy, onStatus, () => 0.94).clip).toBe("swat");
    expect(planAmbient(roomy, onStatus, () => 0.99).clip).toBe("idle");
  });

  it("falls back to sitting calmly when there is nowhere to walk or hop", () => {
    const tiny = world({ perches: [perch({ id: "only", left: 100, right: 180, y: 300 })] });
    const plan = planAmbient(tiny, state({ anchor: { x: 140, y: 300 }, perchId: "only" }), () => 0.4);
    expect(plan.clip).toBe("idle");
    expect(plan.move).toBeUndefined();
  });

  it("hops to the active tab panel on tab changes", () => {
    const tabWorld = world({
      perches: [
        perch({ id: "status", kind: "status", left: 0, right: 1024, y: 768 }),
        perch({ id: "active", kind: "panel", left: 100, right: 900, y: 320, activePanel: true }),
      ],
    });
    const plan = planReaction({ type: "tab-change" }, tabWorld, onStatus, () => 0.1);
    expect(plan?.clip).toBe("hop");
    expect(plan?.move?.mode).toBe("hop");
    expect(plan?.move?.perchId).toBe("active");
    expect(plan?.move?.to).toEqual({ x: 500, y: 320 });

    const repeated = planReaction(
      { type: "tab-change" },
      tabWorld,
      state({ anchor: { x: 500, y: 320 }, perchId: "active" }),
      () => 0.1,
    );
    expect(repeated?.move).toBeUndefined();
    expect(repeated?.clip).toBe("hop");

    const noPanelWorld = world({
      perches: [perch({ id: "status", kind: "status", left: 0, right: 1024, y: 768 })],
    });
    const returnHome = planReaction(
      { type: "tab-change" },
      noPanelWorld,
      state({ anchor: { x: 300, y: 300 }, perchId: "vanished-panel" }),
      () => 0.1,
    );
    expect(returnHome?.move?.perchId).toBe("status");
    expect(returnHome?.move?.mode).toBe("hop");
  });

  it("keeps tab reactions still when calm or pinned", () => {
    const tabWorld = world({ perches: [perch({ id: "active", activePanel: true })], reducedMotion: true });
    expect(planReaction({ type: "tab-change" }, tabWorld, state(), () => 0.5)).toBeNull();
    expect(
      planReaction({ type: "tab-change" }, roomy, state({ pinned: true }), () => 0.5),
    ).toBeNull();
    expect(planReaction({ type: "tab-change" }, world(), state(), () => 0.5)).toBeNull();
  });

  it("reacts to app moments with bubbles and a happy hop", () => {
    const happy = planReaction({ type: "happy" }, roomy, onStatus, () => 0.1);
    expect(happy?.clip).toBe("hop");
    expect(["happy", "mrrp", "mew"]).toContain(happy?.bubble);

    const calmHappy = planReaction(
      { type: "happy" },
      world({ reducedMotion: true }),
      onStatus,
      () => 0.1,
    );
    expect(calmHappy?.clip).toBe("idle");
    expect(calmHappy?.move).toBeUndefined();

    const concern = planReaction({ type: "concern" }, roomy, onStatus, () => 0.1);
    expect(concern?.clip).toBe("idle");
    expect(["concern", "prrt"]).toContain(concern?.bubble);
  });

  it("purrs and shows hearts when petted, with a calm fallback", () => {
    expect(planPet(false)).toEqual({
      clip: "purr",
      holdMs: 1800,
      bubble: "purr",
      hearts: true,
    });
    expect(planPet(true)).toEqual({ clip: "idle", holdMs: 1400, bubble: "purr" });
  });

  it("picks localized bubble keys within each mood's set", () => {
    expect(pickBubble("sleep", () => 0.9)).toBe("zzz");
    expect(["mrrp", "mew", "prrt", "mrrrow"]).toContain(pickBubble("meow", () => 0.99));
    expect(["concern", "prrt"]).toContain(pickBubble("concern", () => 0.99));
  });

  it("lists only usable perches for movement", () => {
    const w = world({
      perches: [
        perch({ id: "good", y: 300 }),
        perch({ id: "low", y: 40 }),
        perch({ id: "narrow", left: 0, right: 10, y: 300 }),
      ],
    });
    expect(validPerches(w).map((item) => item.perch.id)).toEqual(["good"]);
  });
});
