import { LoaderCircle } from "lucide-react";

export function BatchProgress({ label, completed, total, running }: {
  label: string;
  completed: number;
  total: number;
  running: boolean;
}) {
  return (
    <div className="flex items-center gap-2">
      <progress aria-label={label} value={total > 0 ? completed : undefined} max={total || undefined}
        className="h-2 w-full max-w-sm appearance-none overflow-hidden rounded-full bg-muted accent-primary [&::-moz-progress-bar]:bg-primary [&::-webkit-progress-bar]:bg-muted [&::-webkit-progress-value]:bg-primary" />
      {running && <LoaderCircle aria-hidden="true" className="size-4 shrink-0 text-primary motion-safe:animate-spin" />}
    </div>
  );
}
