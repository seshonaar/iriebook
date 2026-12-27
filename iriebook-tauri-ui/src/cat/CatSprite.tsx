import { useEffect, useState } from "react";
import { CAT_CLIPS } from "./atlas.generated";
import { CAT_DISPLAY_CELL, type CatClip } from "./behavior";

interface CatSpriteProps {
  clip: CatClip;
  direction?: 1 | -1;
  animate?: boolean;
  /** Optional per-frame duration override (used to sync a hop move to its flight). */
  frameMs?: number | null;
}

/** Renders one frame of Ducesa's AniCraft-exported sprite sheet. */
export function CatSprite({ clip, direction = 1, animate = true, frameMs = null }: CatSpriteProps) {
  const asset = CAT_CLIPS[clip];
  const [frame, setFrame] = useState(0);

  useEffect(() => {
    setFrame(0);
    if (!animate || asset.frames <= 1) return;
    const baseInterval = Math.max(16, Math.round(1000 / asset.fps));
    const interval = frameMs && Number.isFinite(frameMs) && frameMs > 0
      ? Math.max(16, Math.round(frameMs))
      : baseInterval;
    const id = window.setInterval(() => {
      setFrame((previous) => {
        const next = previous + 1;
        if (next < asset.frames) return next;
        return asset.loop ? 0 : previous;
      });
    }, interval);
    return () => window.clearInterval(id);
  }, [clip, animate, frameMs, asset.frames, asset.fps, asset.loop]);

  const safeFrame = Math.min(frame, Math.max(0, asset.frames - 1));
  const column = safeFrame % asset.columns;
  const row = Math.floor(safeFrame / asset.columns);

  return (
    <div
      data-testid="ducesa-sprite"
      data-clip={clip}
      data-frame={safeFrame}
      aria-hidden="true"
      className="pointer-events-none select-none bg-no-repeat"
      style={{
        width: CAT_DISPLAY_CELL,
        height: CAT_DISPLAY_CELL,
        backgroundImage: `url(${asset.sheet})`,
        backgroundSize: `${asset.columns * CAT_DISPLAY_CELL}px ${asset.rows * CAT_DISPLAY_CELL}px`,
        backgroundPosition: `${-column * CAT_DISPLAY_CELL}px ${-row * CAT_DISPLAY_CELL}px`,
        transform: direction === -1 ? "scaleX(-1)" : undefined,
      }}
    />
  );
}
