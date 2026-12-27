import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { CAT_CLIPS } from "./atlas.generated";
import {
  CAT_BASELINE_PX,
  CAT_BUBBLE_HOLD_MS,
  CAT_DISPLAY_CELL,
  chooseHomePerch,
  hopDuration,
  clampAnchor,
  defaultAnchor,
  perchIsPettable,
  pickBubble,
  planAmbient,
  planPet,
  planReaction,
  positionAlongMove,
  validPerchById,
  type CatBubbleKey,
  type CatClip,
  type CatMove,
  type CatPlan,
  type CatPoint,
  type CatSignal,
  type CatState,
  type CatWorld,
} from "./behavior";
import { subscribeCatSignals } from "./catEvents";
import {
  setCatPosition,
  useCatEnabled,
  useCatPosition,
} from "./catPreferences";
import { readPerches } from "./perchDom";
import { usePrefersReducedMotion } from "./usePrefersReducedMotion";
import { CatSprite } from "./CatSprite";

interface BubbleState {
  key: CatBubbleKey;
  nonce: number;
}

interface HeartState {
  id: number;
  dx: number;
  delayMs: number;
}

interface ViewState {
  anchor: CatPoint;
  clip: CatClip;
  clipFrameMs: number | null;
  direction: 1 | -1;
  bubble: BubbleState | null;
  hearts: HeartState[];
  dragging: boolean;
  pettable: boolean;
  ready: boolean;
}

interface PointerState {
  pointerId: number;
  startX: number;
  startY: number;
  anchor: CatPoint;
  dragging: boolean;
}

const INITIAL_VIEW: ViewState = {
  anchor: { x: 0, y: 0 },
  clip: "idle",
  clipFrameMs: null,
  direction: 1,
  bubble: null,
  hearts: [],
  dragging: false,
  pettable: false,
  ready: false,
};

const random = Math.random;
// Radix TabsContent mounts the newly active panel one render after the tab
// switch, so a tab-change signal can arrive before the destination perch is
// in the DOM. Re-measure over a short window before giving up.
const SIGNAL_RETRY_DELAYS = [30, 80, 160, 300, 500];

function nowMs(): number {
  return typeof performance !== "undefined" && typeof performance.now === "function"
    ? performance.now()
    : Date.now();
}

/**
 * Ducesa lives in a transparent, click-through layer over the app. The layer
 * never blocks the UI: only her own sprite accepts pointer events, and only
 * while she rests on a calm (non-interactive) surface or a spot chosen by drag.
 */
export function CatOverlay() {
  const { t } = useTranslation();
  const enabled = useCatEnabled();
  const storedPosition = useCatPosition();
  const reducedMotion = usePrefersReducedMotion();

  const [view, setView] = useState<ViewState>(INITIAL_VIEW);
  const viewRef = useRef<ViewState>(INITIAL_VIEW);
  const enabledRef = useRef(enabled);
  const reducedRef = useRef(reducedMotion);
  const storedRef = useRef(storedPosition);
  const previousStoredRef = useRef(storedPosition);
  enabledRef.current = enabled;
  reducedRef.current = reducedMotion;
  storedRef.current = storedPosition;

  const mountedRef = useRef(false);
  const baseRef = useRef<"idle" | "sleep">("idle");
  const perchIdRef = useRef<string | null>(null);
  const pinnedRef = useRef(false);
  const movingRef = useRef(false);
  const rafRef = useRef<number | null>(null);
  const timerIdsRef = useRef<Set<number>>(new Set());
  const bubbleTimerRef = useRef<number | null>(null);
  const signalRetryRef = useRef<number | null>(null);
  const bubbleNonceRef = useRef(0);
  const heartTimersRef = useRef<Set<number>>(new Set());
  const heartIdRef = useRef(0);
  const pointerRef = useRef<PointerState | null>(null);
  const suppressClickRef = useRef(false);

  const patchView = (patch: Partial<ViewState>) => {
    const next = { ...viewRef.current, ...patch };
    viewRef.current = next;
    setView(next);
  };

  const measureWorld = (): CatWorld => ({
    ...readPerches(),
    reducedMotion: reducedRef.current,
  });

  const snapshot = (): CatState => ({
    anchor: viewRef.current.anchor,
    base: baseRef.current,
    perchId: perchIdRef.current,
    pinned: pinnedRef.current,
    direction: viewRef.current.direction,
  });

  const schedule = (ms: number, fn: () => void) => {
    const id = window.setTimeout(() => {
      timerIdsRef.current.delete(id);
      if (mountedRef.current) fn();
    }, Math.max(0, ms));
    timerIdsRef.current.add(id);
    return id;
  };

  const cancelFrame = (id: number) => {
    if (typeof window.cancelAnimationFrame === "function") {
      window.cancelAnimationFrame(id);
    } else {
      window.clearTimeout(id);
    }
  };

  const requestFrame = (callback: (now: number) => void) => {
    if (typeof window.requestAnimationFrame === "function") {
      return window.requestAnimationFrame(callback);
    }
    return window.setTimeout(() => callback(nowMs()), 16);
  };

  const clearTimers = () => {
    timerIdsRef.current.forEach((id) => window.clearTimeout(id));
    timerIdsRef.current.clear();
    if (rafRef.current !== null) {
      cancelFrame(rafRef.current);
      rafRef.current = null;
    }
    movingRef.current = false;
  };

  const showBubble = (key: CatBubbleKey | undefined) => {
    if (!key) return;
    if (bubbleTimerRef.current !== null) {
      window.clearTimeout(bubbleTimerRef.current);
      bubbleTimerRef.current = null;
    }
    const nonce = bubbleNonceRef.current + 1;
    bubbleNonceRef.current = nonce;
    patchView({ bubble: { key, nonce } });
    bubbleTimerRef.current = window.setTimeout(() => {
      bubbleTimerRef.current = null;
      if (!mountedRef.current) return;
      if (viewRef.current.bubble?.nonce === nonce) {
        patchView({ bubble: null });
      }
    }, CAT_BUBBLE_HOLD_MS);
  };

  const spawnHearts = (count: number, calm: boolean) => {
    if (calm) return;
    const fresh: HeartState[] = [];
    for (let index = 0; index < count; index += 1) {
      fresh.push({
        id: heartIdRef.current + 1,
        dx: (random() * 2 - 1) * 16,
        delayMs: index * 110,
      });
      heartIdRef.current += 1;
    }
    patchView({ hearts: [...viewRef.current.hearts, ...fresh] });
    fresh.forEach((heart) => {
      const id = window.setTimeout(() => {
        heartTimersRef.current.delete(id);
        if (!mountedRef.current) return;
        patchView({
          hearts: viewRef.current.hearts.filter((item) => item.id !== heart.id),
        });
      }, 1350 + heart.delayMs);
      heartTimersRef.current.add(id);
    });
  };

  const decideAmbient = () => {
    if (!mountedRef.current || !enabledRef.current) return;
    const world = measureWorld();
    if (!pinnedRef.current) {
      const current = validPerchById(world, perchIdRef.current);
      if (!current) {
        const home = chooseHomePerch(world);
        if (home) {
          const move: CatMove = {
            to: home.anchor,
            perchId: home.perch.id,
            mode: "hop",
            durationMs: hopDuration(viewRef.current.anchor, home.anchor),
          };
          playPlan({ clip: "hop", holdMs: 900, move });
          return;
        }
      }
    }
    const plan = planAmbient(world, snapshot(), random);
    playPlan(plan);
  };

  const playPlan = (plan: CatPlan) => {
    clearTimers();
    const world = measureWorld();
    baseRef.current = plan.clip === "sleep" ? "sleep" : "idle";
    if (plan.bubble) showBubble(plan.bubble);
    if (plan.hearts) spawnHearts(3, reducedRef.current);

    if (plan.move) {
      const move = plan.move;
      const from = viewRef.current.anchor;
      const direction: 1 | -1 =
        move.to.x < from.x - 1 ? -1 : move.to.x > from.x + 1 ? 1 : viewRef.current.direction;
      movingRef.current = true;
      const clipFrameMs = move.mode === "hop"
        ? move.durationMs / CAT_CLIPS.hop.frames
        : null;
      patchView({
        clip: move.mode,
        clipFrameMs,
        direction,
        pettable: false,
        dragging: false,
      });
      const startedAt = nowMs();
      const step = (frameNow: number) => {
        if (!mountedRef.current) return;
        const currentNow = Number.isFinite(frameNow) && frameNow > 0 ? frameNow : nowMs();
        const progress = Math.min(1, Math.max(0, (currentNow - startedAt) / Math.max(1, move.durationMs)));
        patchView({ anchor: positionAlongMove(from, move, progress) });
        if (progress < 1) {
          rafRef.current = requestFrame(step);
          return;
        }
        rafRef.current = null;
        movingRef.current = false;
        perchIdRef.current = move.perchId;
        pinnedRef.current = false;
        const fresh = measureWorld();
        patchView({
          anchor: move.to,
          clip: baseRef.current,
          clipFrameMs: null,
          pettable: perchIsPettable(move.perchId, false, fresh),
        });
        schedule(plan.holdMs, decideAmbient);
      };
      rafRef.current = requestFrame(step);
      return;
    }

    const asset = CAT_CLIPS[plan.clip];
    patchView({
      clip: plan.clip,
      clipFrameMs: null,
      dragging: false,
      pettable: perchIsPettable(perchIdRef.current, pinnedRef.current, world),
    });
    if (!asset.loop) {
      const clipMs = Math.max(1, Math.round((asset.frames / asset.fps) * 1000));
      schedule(clipMs, () => {
        patchView({ clip: baseRef.current, clipFrameMs: null });
      });
    }
    schedule(plan.holdMs, decideAmbient);
  };

  const placeAtHome = (withSchedule: boolean) => {
    const world = measureWorld();
    const stored = storedRef.current;
    if (stored) {
      const anchor = clampAnchor(stored, world.width, world.height);
      pinnedRef.current = true;
      perchIdRef.current = null;
      baseRef.current = "idle";
      patchView({
        anchor,
        clip: "idle",
        clipFrameMs: null,
        direction: 1,
        bubble: null,
        hearts: [],
        dragging: false,
        pettable: true,
        ready: true,
      });
      if (withSchedule) schedule(2200 + random() * 1800, decideAmbient);
      return;
    }
    pinnedRef.current = false;
    const home = chooseHomePerch(world);
    const anchor = home ? home.anchor : defaultAnchor(world);
    perchIdRef.current = home ? home.perch.id : null;
    baseRef.current = "idle";
    patchView({
      anchor,
      clip: "idle",
      clipFrameMs: null,
      direction: 1,
      bubble: null,
      hearts: [],
      dragging: false,
      pettable: perchIsPettable(perchIdRef.current, false, world),
      ready: true,
    });
    if (withSchedule) schedule(2400 + random() * 1800, decideAmbient);
  };

  const handleLayout = () => {
    if (!mountedRef.current || !enabledRef.current || movingRef.current) return;
    const world = measureWorld();
    const currentView = viewRef.current;
    if (pinnedRef.current) {
      const anchor = clampAnchor(currentView.anchor, world.width, world.height);
      patchView({ anchor, pettable: true });
      return;
    }
    const current = validPerchById(world, perchIdRef.current);
    if (current) {
      const minX = current.perch.left + 10;
      const maxX = current.perch.right - 10;
      const x = maxX > minX ? Math.min(maxX, Math.max(minX, currentView.anchor.x)) : current.anchor.x;
      const anchor = clampAnchor({ x, y: current.anchor.y }, world.width, world.height);
      patchView({
        anchor,
        pettable: perchIsPettable(current.perch.id, false, world),
      });
      return;
    }
    clearTimers();
    const home = chooseHomePerch(world);
    if (home) {
      perchIdRef.current = home.perch.id;
      patchView({
        anchor: home.anchor,
        pettable: perchIsPettable(home.perch.id, false, world),
        clip: "idle",
        clipFrameMs: null,
      });
    } else {
      const anchor = clampAnchor(currentView.anchor, world.width, world.height);
      patchView({ anchor, pettable: false, clip: "idle", clipFrameMs: null });
    }
    schedule(1600, decideAmbient);
  };

  const handlePointerDown = (event: React.PointerEvent<HTMLButtonElement>) => {
    if (!enabledRef.current || !viewRef.current.pettable) return;
    if (typeof event.button === "number" && event.button !== 0) return;
    suppressClickRef.current = false;
    const pointerId = event.pointerId ?? 0;
    try {
      event.currentTarget.setPointerCapture?.(pointerId);
    } catch {
      // Pointer capture is a progressive enhancement; tests and older engines may lack it.
    }
    pointerRef.current = {
      pointerId,
      startX: event.clientX,
      startY: event.clientY,
      anchor: viewRef.current.anchor,
      dragging: false,
    };
  };

  const handlePointerMove = (event: React.PointerEvent<HTMLButtonElement>) => {
    const pointer = pointerRef.current;
    if (!pointer || pointer.pointerId !== (event.pointerId ?? 0)) return;
    const dx = event.clientX - pointer.startX;
    const dy = event.clientY - pointer.startY;
    if (!Number.isFinite(dx) || !Number.isFinite(dy)) return;
    if (!pointer.dragging) {
      if (Math.hypot(dx, dy) < 6) return;
      pointer.dragging = true;
      clearTimers();
      patchView({ dragging: true, clip: "idle", clipFrameMs: null, bubble: null });
    }
    const world = measureWorld();
    patchView({
      anchor: clampAnchor(
        { x: pointer.anchor.x + dx, y: pointer.anchor.y + dy },
        world.width,
        world.height,
      ),
    });
  };

  const finishPointer = (event: React.PointerEvent<HTMLButtonElement>, cancelled: boolean) => {
    const pointer = pointerRef.current;
    if (!pointer || pointer.pointerId !== (event.pointerId ?? 0)) return;
    pointerRef.current = null;
    try {
      event.currentTarget.releasePointerCapture?.(pointer.pointerId ?? 0);
    } catch {
      // Ignore missing pointer capture.
    }
    if (!pointer.dragging) return;
    if (cancelled) {
      patchView({ anchor: pointer.anchor, dragging: false, clip: "idle", clipFrameMs: null });
      schedule(1400 + random() * 1000, decideAmbient);
      return;
    }
    suppressClickRef.current = true;
    window.setTimeout(() => {
      suppressClickRef.current = false;
    }, 0);
    const world = measureWorld();
    const anchor = clampAnchor(viewRef.current.anchor, world.width, world.height);
    perchIdRef.current = null;
    pinnedRef.current = true;
    baseRef.current = "idle";
    patchView({ anchor, dragging: false, pettable: true, clip: "idle", clipFrameMs: null });
    setCatPosition(anchor);
    schedule(2000 + random() * 1500, decideAmbient);
  };

  const handleClick = () => {
    if (suppressClickRef.current) {
      suppressClickRef.current = false;
      return;
    }
    if (!enabledRef.current || !viewRef.current.pettable) return;
    playPlan(planPet(reducedRef.current));
  };

  const cancelSignalRetry = () => {
    if (signalRetryRef.current !== null) {
      window.clearTimeout(signalRetryRef.current);
      signalRetryRef.current = null;
    }
  };

  const reactToSignal = (signal: CatSignal, attempt = 0) => {
    if (!enabledRef.current || !mountedRef.current) return;
    if (pointerRef.current?.dragging || viewRef.current.dragging) return;
    const world = measureWorld();
    if (signal.type === "tab-change") {
      if (world.reducedMotion || pinnedRef.current) return;
      const hasActivePanelPerch = world.perches.some((item) => item.activePanel);
      if (!hasActivePanelPerch && attempt < SIGNAL_RETRY_DELAYS.length) {
        signalRetryRef.current = window.setTimeout(() => {
          signalRetryRef.current = null;
          reactToSignal(signal, attempt + 1);
        }, SIGNAL_RETRY_DELAYS[attempt]);
        return;
      }
    }
    const plan = planReaction(signal, world, snapshot(), random);
    if (plan) playPlan(plan);
  };

  useEffect(() => {
    if (!enabled) {
      mountedRef.current = false;
      cancelSignalRetry();
      if (viewRef.current.ready) patchView({ ready: false });
      return;
    }
    mountedRef.current = true;
    cancelSignalRetry();
    clearTimers();
    pointerRef.current = null;
    placeAtHome(true);

    const onResize = () => handleLayout();
    const onVisibility = () => {
      if (document.hidden) {
        if (!movingRef.current) clearTimers();
      } else if (mountedRef.current) {
        schedule(1000 + random() * 800, decideAmbient);
      }
    };
    const unsubscribe = subscribeCatSignals((signal: CatSignal) => {
      if (!enabledRef.current || !mountedRef.current) return;
      if (pointerRef.current?.dragging || viewRef.current.dragging) return;
      cancelSignalRetry();
      reactToSignal(signal);
    });

    window.addEventListener("resize", onResize);
    document.addEventListener("visibilitychange", onVisibility);

    return () => {
      window.removeEventListener("resize", onResize);
      document.removeEventListener("visibilitychange", onVisibility);
      unsubscribe();
      cancelSignalRetry();
      clearTimers();
      if (bubbleTimerRef.current !== null) {
        window.clearTimeout(bubbleTimerRef.current);
        bubbleTimerRef.current = null;
      }
      heartTimersRef.current.forEach((id) => window.clearTimeout(id));
      heartTimersRef.current.clear();
      pointerRef.current = null;
      mountedRef.current = false;
    };
    // The controller reads live values through refs; only the enabled gate restarts it.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [enabled]);

  useEffect(() => {
    if (!enabled) {
      previousStoredRef.current = storedPosition;
      return;
    }
    const previous = previousStoredRef.current;
    previousStoredRef.current = storedPosition;
    if (!mountedRef.current) return;
    if (storedPosition === null && previous !== null && pinnedRef.current) {
      clearTimers();
      pinnedRef.current = false;
      perchIdRef.current = null;
      placeAtHome(true);
      return;
    }
    if (storedPosition !== null && previous === null) {
      clearTimers();
      pinnedRef.current = true;
      perchIdRef.current = null;
      baseRef.current = "idle";
      const world = measureWorld();
      const anchor = clampAnchor(storedPosition, world.width, world.height);
      patchView({ anchor, clip: "idle", clipFrameMs: null, pettable: true, dragging: false });
      schedule(2000 + random() * 1500, decideAmbient);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [storedPosition, enabled]);

  if (!enabled || !view.ready) {
    return null;
  }

  const left = view.anchor.x - CAT_DISPLAY_CELL / 2;
  const top = view.anchor.y - CAT_BASELINE_PX;
  const sprite = (
    <CatSprite
      clip={view.clip}
      direction={view.direction}
      animate={!reducedMotion}
      frameMs={view.clipFrameMs}
    />
  );

  return (
    <div
      className="pointer-events-none fixed inset-0 z-40 select-none overflow-hidden"
      data-testid="ducesa-overlay"
    >
      <div
        className="absolute"
        data-testid="ducesa-cat"
        data-clip={view.clip}
        data-pettable={view.pettable ? "true" : "false"}
        style={{
          left: 0,
          top: 0,
          width: CAT_DISPLAY_CELL,
          height: CAT_DISPLAY_CELL,
          transform: `translate3d(${left}px, ${top}px, 0)`,
        }}
      >
        {view.hearts.map((heart) => (
          <svg
            key={heart.id}
            data-testid="ducesa-heart"
            viewBox="0 0 24 24"
            aria-hidden="true"
            className="ducesa-heart pointer-events-none absolute h-4 w-4"
            style={{
              left: `calc(50% + ${heart.dx}px)`,
              top: "22%",
              animationDelay: `${heart.delayMs}ms`,
            }}
          >
            <path
              d="M12 21s-7.4-4.6-9.8-8.7C.1 8.5 2.1 4.4 6.2 4.4c2.1 0 3.6 1.1 4.6 2.6.2.3.6.3.8 0 1-1.5 2.5-2.6 4.6-2.6 4.1 0 6.1 4.1 4 7.9C19.4 16.4 12 21 12 21Z"
              fill="#e58b97"
              stroke="#b96d7a"
              strokeWidth="1"
            />
          </svg>
        ))}
        {view.pettable ? (
          <button
            type="button"
            className="pointer-events-auto absolute inset-0 block cursor-grab rounded-full border-0 bg-transparent p-0 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring active:cursor-grabbing"
            aria-label={t("cat.petLabel")}
            title={t("cat.petLabel")}
            data-dragging={view.dragging ? "true" : undefined}
            onClick={handleClick}
            onPointerDown={handlePointerDown}
            onPointerMove={handlePointerMove}
            onPointerUp={(event) => finishPointer(event, false)}
            onPointerCancel={(event) => finishPointer(event, true)}
          >
            {sprite}
          </button>
        ) : (
          <div data-testid="ducesa-cat-visual">{sprite}</div>
        )}
        {view.bubble && (
          <div
            key={view.bubble.nonce}
            aria-hidden="true"
            style={{
              position: "absolute",
              left: "50%",
              bottom: "calc(100% + 2px)",
              transform: "translateX(-50%)",
            }}
          >
            <div
              data-testid="ducesa-bubble"
              data-bubble={view.bubble.key}
              className="relative whitespace-nowrap rounded-2xl border border-border bg-popover px-2.5 py-1 text-xs font-medium text-popover-foreground shadow-md"
            >
              {t(`cat.bubbles.${view.bubble.key}`)}
              <span className="absolute left-1/2 top-full -ml-1 -mt-1 h-2 w-2 rotate-45 border-b border-r border-border bg-popover" />
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
