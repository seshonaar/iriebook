// Ducesa's behaviour engine. Pure TypeScript, no React or DOM access here so the
// office-cat loop can be exercised with a seeded random source and fake timers.

export type CatClip =
  | "idle"
  | "sleep"
  | "walk"
  | "hop"
  | "meow"
  | "stretch"
  | "purr"
  | "swat";

export type CatBubbleKey =
  | "mrrp"
  | "mew"
  | "prrt"
  | "mrrrow"
  | "purr"
  | "zzz"
  | "happy"
  | "concern";

export type CatSignal =
  | { type: "tab-change" }
  | { type: "happy" }
  | { type: "concern" };

export type CatBase = "idle" | "sleep";
export type CatRandom = () => number;

export interface CatPoint {
  x: number;
  y: number;
}

export interface CatPerch {
  id: string;
  kind: string;
  left: number;
  right: number;
  /** Screen y of the surface top; the cat's paws rest on this line. */
  y: number;
  /** Perches on real controls stay click-through and cannot be petted. */
  interactive: boolean;
  /** True when the perch lives inside the active tab panel. */
  activePanel: boolean;
}

export interface CatWorld {
  width: number;
  height: number;
  perches: CatPerch[];
  reducedMotion: boolean;
}

export interface CatState {
  anchor: CatPoint;
  base: CatBase;
  perchId: string | null;
  pinned: boolean;
  direction: 1 | -1;
}

export interface CatMove {
  to: CatPoint;
  perchId: string | null;
  mode: "walk" | "hop";
  durationMs: number;
}

export interface CatPlan {
  clip: CatClip;
  /** Time from starting the plan until the next ambient decision. */
  holdMs: number;
  move?: CatMove;
  bubble?: CatBubbleKey;
  hearts?: boolean;
}

export const CAT_DISPLAY_CELL = 96;
/** Where the paws/ground line sit inside the 160-unit stage art. */
export const CAT_BASELINE_RATIO = 148 / 160;
export const CAT_BASELINE_PX = CAT_DISPLAY_CELL * CAT_BASELINE_RATIO;
export const CAT_HOP_LAUNCH_FRACTION = 0.25;
export const CAT_HOP_LAND_FRACTION = 0.75;
export const CAT_BUBBLE_HOLD_MS = 1800;
export const CAT_PET_HOLD_MS = 1800;

const WALK_SPEED_PX_PER_MS = 0.07;
const CAT_TOP_MARGIN = 2;

const MEOW_BUBBLES: CatBubbleKey[] = ["mrrp", "mew", "prrt", "mrrrow"];
const HAPPY_BUBBLES: CatBubbleKey[] = ["happy", "mrrp", "mew"];
const CONCERN_BUBBLES: CatBubbleKey[] = ["concern", "prrt"];

function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

function indexPick<T>(items: readonly T[], random: CatRandom): T {
  const i = Math.min(items.length - 1, Math.max(0, Math.floor(random() * items.length)));
  return items[i];
}

export function pickBubble(
  kind: "meow" | "happy" | "concern" | "sleep",
  random: CatRandom,
): CatBubbleKey {
  switch (kind) {
    case "happy":
      return indexPick(HAPPY_BUBBLES, random);
    case "concern":
      return indexPick(CONCERN_BUBBLES, random);
    case "sleep":
      return "zzz";
    default:
      return indexPick(MEOW_BUBBLES, random);
  }
}

export function clampAnchor(point: CatPoint, width: number, height: number): CatPoint {
  const half = CAT_DISPLAY_CELL / 2;
  const below = CAT_DISPLAY_CELL - CAT_BASELINE_PX;
  const minX = Math.min(half, width / 2);
  const maxX = Math.max(width - half, width / 2);
  const minY = Math.min(CAT_BASELINE_PX, height / 2);
  const maxY = Math.max(height - below, height / 2);
  return {
    x: clamp(point.x, minX, maxX),
    y: clamp(point.y, minY, maxY),
  };
}

export function defaultAnchor(world: CatWorld): CatPoint {
  return clampAnchor(
    { x: world.width - 140, y: world.height - 32 },
    world.width,
    world.height,
  );
}

/**
 * Turn a measured perch into the cat's anchor point, or null when there is not
 * enough headroom above that surface for the cat to sit on it.
 */
export function perchAnchor(perch: CatPerch, world: CatWorld): CatPoint | null {
  if (perch.right - perch.left < 24) return null;
  if (perch.y - CAT_BASELINE_PX < CAT_TOP_MARGIN) return null;
  const anchor = clampAnchor(
    { x: (perch.left + perch.right) / 2, y: perch.y },
    world.width,
    world.height,
  );
  if (Math.abs(anchor.y - perch.y) > 6) return null;
  return anchor;
}

export interface ValidPerch {
  perch: CatPerch;
  anchor: CatPoint;
}

export function validPerches(world: CatWorld): ValidPerch[] {
  const result: ValidPerch[] = [];
  for (const perch of world.perches) {
    const anchor = perchAnchor(perch, world);
    if (anchor) result.push({ perch, anchor });
  }
  return result;
}

export function chooseHomePerch(world: CatWorld): ValidPerch | null {
  const candidates = validPerches(world);
  if (candidates.length === 0) return null;
  const status = candidates.find((item) => item.perch.kind === "status");
  if (status) return status;
  const calm = candidates.find((item) => !item.perch.interactive);
  if (calm) return calm;
  return candidates[0];
}

export function chooseWalkTarget(
  perch: CatPerch,
  current: CatPoint,
  world: CatWorld,
  random: CatRandom,
): CatPoint | null {
  const base = perchAnchor(perch, world);
  if (!base) return null;
  const spanHalf = (perch.right - perch.left) / 2 - 18;
  if (spanHalf < 28) return null;
  const minX = clamp(base.x - spanHalf, CAT_DISPLAY_CELL / 2, world.width - CAT_DISPLAY_CELL / 2);
  const maxX = clamp(base.x + spanHalf, CAT_DISPLAY_CELL / 2, world.width - CAT_DISPLAY_CELL / 2);
  if (maxX - minX < 44) return null;
  const reach = Math.min(160, maxX - minX);
  const low = Math.max(minX, current.x - reach);
  const high = Math.min(maxX, current.x + reach);
  if (high - low < 40) return null;
  let target = low + random() * (high - low);
  if (Math.abs(target - current.x) < 34) {
    target = current.x + (target >= current.x ? 58 : -58);
    target = clamp(target, low, high);
  }
  if (Math.abs(target - current.x) < 24) return null;
  return { x: target, y: base.y };
}

export function walkDuration(from: CatPoint, to: CatPoint): number {
  const distance = Math.hypot(to.x - from.x, to.y - from.y);
  return Math.round(clamp(distance / WALK_SPEED_PX_PER_MS, 700, 3400));
}

export function hopDuration(from: CatPoint, to: CatPoint): number {
  const distance = Math.hypot(to.x - from.x, to.y - from.y);
  return Math.round(clamp(620 + distance * 0.4, 700, 1100));
}

export function arcHeight(from: CatPoint, to: CatPoint): number {
  const distance = Math.hypot(to.x - from.x, to.y - from.y);
  return 28 + Math.min(42, distance * 0.14);
}

export function positionAlongMove(from: CatPoint, move: CatMove, progress: number): CatPoint {
  const p = clamp(progress, 0, 1);
  if (move.mode === "hop") {
    // Crouch at the takeoff spot for the first quarter, launch on a ballistic
    // parabola (constant horizontal speed, gravity on the vertical axis) for
    // the middle half, then settle at the landing spot during recovery.
    if (p <= CAT_HOP_LAUNCH_FRACTION) return { ...from };
    if (p >= CAT_HOP_LAND_FRACTION) return { ...move.to };
    const flight =
      (p - CAT_HOP_LAUNCH_FRACTION) / (CAT_HOP_LAND_FRACTION - CAT_HOP_LAUNCH_FRACTION);
    const lift = arcHeight(from, move.to) * 4 * flight * (1 - flight);
    return {
      x: from.x + (move.to.x - from.x) * flight,
      y: from.y + (move.to.y - from.y) * flight - lift,
    };
  }
  return {
    x: from.x + (move.to.x - from.x) * p,
    y: from.y + (move.to.y - from.y) * p,
  };
}

function chooseOtherPerch(
  world: CatWorld,
  state: CatState,
  random: CatRandom,
): ValidPerch | null {
  const candidates = validPerches(world).filter(
    (item) =>
      item.perch.id !== state.perchId &&
      Math.abs(item.anchor.x - state.anchor.x) + Math.abs(item.anchor.y - state.anchor.y) > 24,
  );
  if (candidates.length === 0) return null;
  // Calm surfaces are the favourite; real controls are an occasional treat.
  const calm = candidates.filter((item) => !item.perch.interactive);
  const pool = calm.length > 0 && random() < 0.72 ? calm : candidates;
  return indexPick(pool, random);
}

function chooseActivePanelPerch(world: CatWorld): ValidPerch | null {
  const candidates = validPerches(world).filter((item) => item.perch.activePanel);
  if (candidates.length === 0) return null;
  return candidates.find((item) => !item.perch.interactive) ?? candidates[0];
}

function fallbackIdle(random: CatRandom): CatPlan {
  return { clip: "idle", holdMs: 2800 + random() * 2600 };
}

export function planAmbient(world: CatWorld, state: CatState, random: CatRandom): CatPlan {
  if (world.reducedMotion) {
    if (state.base === "sleep") {
      return { clip: "idle", holdMs: 7000 + random() * 4000 };
    }
    const roll = random();
    if (roll < 0.4) return { clip: "sleep", holdMs: 16000 + random() * 8000 };
    if (roll < 0.55) {
      return { clip: "meow", holdMs: 1200, bubble: pickBubble("meow", random) };
    }
    return { clip: "idle", holdMs: 5000 + random() * 4000 };
  }

  if (state.pinned) {
    if (state.base === "sleep") {
      return { clip: "idle", holdMs: 5000 + random() * 3000 };
    }
    const roll = random();
    if (roll < 0.35) return { clip: "sleep", holdMs: 15000 + random() * 10000 };
    if (roll < 0.55) {
      return { clip: "meow", holdMs: 1300, bubble: pickBubble("meow", random) };
    }
    return { clip: "idle", holdMs: 3600 + random() * 3000 };
  }

  if (state.base === "sleep") {
    if (random() < 0.35) return { clip: "stretch", holdMs: 1400 };
    return {
      clip: "idle",
      holdMs: 4800 + random() * 3600,
      bubble: random() < 0.3 ? pickBubble("meow", random) : undefined,
    };
  }

  const roll = random();
  if (roll < 0.3) {
    return {
      clip: "sleep",
      holdMs: 14000 + random() * 14000,
      bubble: random() < 0.25 ? "zzz" : undefined,
    };
  }
  if (roll < 0.52) {
    const current = validPerches(world).find((item) => item.perch.id === state.perchId);
    if (current) {
      const to = chooseWalkTarget(current.perch, state.anchor, world, random);
      if (to) {
        return {
          clip: "walk",
          holdMs: 500 + random() * 800,
          move: {
            to,
            perchId: current.perch.id,
            mode: "walk",
            durationMs: walkDuration(state.anchor, to),
          },
        };
      }
    }
    return fallbackIdle(random);
  }
  if (roll < 0.7) {
    const target = chooseOtherPerch(world, state, random);
    if (target) {
      return {
        clip: "hop",
        holdMs: 900 + random() * 700,
        move: {
          to: target.anchor,
          perchId: target.perch.id,
          mode: "hop",
          durationMs: hopDuration(state.anchor, target.anchor),
        },
        bubble: random() < 0.25 ? pickBubble("meow", random) : undefined,
      };
    }
    return fallbackIdle(random);
  }
  if (roll < 0.83) {
    return { clip: "meow", holdMs: 1300, bubble: pickBubble("meow", random) };
  }
  if (roll < 0.91) return { clip: "stretch", holdMs: 1400 };
  if (roll < 0.96) return { clip: "swat", holdMs: 950 };
  return fallbackIdle(random);
}

export function planReaction(
  signal: CatSignal,
  world: CatWorld,
  state: CatState,
  random: CatRandom,
): CatPlan | null {
  switch (signal.type) {
    case "tab-change": {
      if (world.reducedMotion || state.pinned) return null;
      const target = chooseActivePanelPerch(world);
      if (target) {
        const sameSpot =
          state.perchId === target.perch.id &&
          Math.abs(state.anchor.x - target.anchor.x) < 18 &&
          Math.abs(state.anchor.y - target.anchor.y) < 4;
        if (sameSpot) {
          return {
            clip: "hop",
            holdMs: 1000,
            bubble: random() < 0.35 ? pickBubble("meow", random) : undefined,
          };
        }
        return {
          clip: "hop",
          holdMs: 1000,
          move: {
            to: target.anchor,
            perchId: target.perch.id,
            mode: "hop",
            durationMs: hopDuration(state.anchor, target.anchor),
          },
          bubble: random() < 0.35 ? pickBubble("meow", random) : undefined,
        };
      }
      // The current perch vanished with the tab switch: return to the nearest home surface.
      if (state.perchId && !validPerchById(world, state.perchId)) {
        const home = chooseHomePerch(world);
        if (home) {
          return {
            clip: "hop",
            holdMs: 900,
            move: {
              to: home.anchor,
              perchId: home.perch.id,
              mode: "hop",
              durationMs: hopDuration(state.anchor, home.anchor),
            },
          };
        }
      }
      return null;
    }
    case "happy": {
      if (world.reducedMotion) {
        return { clip: "idle", holdMs: 1600, bubble: pickBubble("happy", random) };
      }
      return { clip: "hop", holdMs: 1000, bubble: pickBubble("happy", random) };
    }
    case "concern":
      return { clip: "idle", holdMs: 1600, bubble: pickBubble("concern", random) };
    default:
      return null;
  }
}

export function planPet(reducedMotion: boolean): CatPlan {
  if (reducedMotion) {
    return { clip: "idle", holdMs: 1400, bubble: "purr" };
  }
  return { clip: "purr", holdMs: CAT_PET_HOLD_MS, bubble: "purr", hearts: true };
}

export function perchIsPettable(
  perchId: string | null,
  pinned: boolean,
  world: CatWorld,
): boolean {
  if (pinned) return true;
  if (!perchId) return false;
  const perch = world.perches.find((item) => item.id === perchId);
  return !!perch && !perch.interactive;
}

export function perchById(world: CatWorld, perchId: string | null): CatPerch | null {
  if (!perchId) return null;
  return world.perches.find((item) => item.id === perchId) ?? null;
}

export function validPerchById(world: CatWorld, perchId: string | null): ValidPerch | null {
  return validPerches(world).find((item) => item.perch.id === perchId) ?? null;
}
