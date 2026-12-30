import { AlertTriangle, CircleHelp } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { BookOutputLink, PublicationOutputStaleReason } from "../bindings";
import { Button } from "./ui/button";

interface BookOutputLinksProps {
  outputs: BookOutputLink[];
  onOpenOutput: (path: string) => void;
}

const statusClasses: Record<BookOutputLink["status"]["state"], string> = {
  fresh: "text-sky-300 hover:text-sky-200",
  outdated: "text-amber-300 hover:text-amber-200",
  unknown: "text-muted-foreground hover:text-foreground",
};

function formatBuiltAt(value: string): string {
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? value : date.toLocaleString();
}

function reasonKey(reason: PublicationOutputStaleReason): string {
  return `metadata.outputs.reasons.${reason}`;
}

function outputTitle(
  output: BookOutputLink,
  t: (key: string, options?: Record<string, string>) => string
): string {
  const { status } = output;
  if (status.state === "unknown") {
    return t("metadata.outputs.unknown");
  }

  const lines: string[] = [];
  if (status.state === "fresh") {
    lines.push(t("metadata.outputs.fresh"));
  } else {
    lines.push(t("metadata.outputs.outdated"));
    for (const reason of status.reasons) {
      lines.push(`• ${t(reasonKey(reason))}`);
    }
  }
  lines.push(
    t("metadata.outputs.builtAt", {
      time: formatBuiltAt(status.built_at),
    })
  );
  return lines.join("\n");
}

export function BookOutputLinks({ outputs, onOpenOutput }: BookOutputLinksProps) {
  const { t } = useTranslation();

  if (outputs.length === 0) {
    return null;
  }

  return (
    <div className="flex items-center gap-2 text-base">
      {outputs.map((output) => (
        <Button
          key={output.path}
          type="button"
          variant="link"
          className={`h-auto gap-1 px-0 text-base lowercase ${statusClasses[output.status.state]}`}
          onClick={() => onOpenOutput(output.path)}
          title={outputTitle(output, t)}
          data-output-status={output.status.state}
        >
          {output.status.state === "outdated" && (
            <AlertTriangle
              aria-hidden="true"
              className="h-3.5 w-3.5 shrink-0"
              data-testid="book-output-outdated-icon"
            />
          )}
          {output.status.state === "unknown" && (
            <CircleHelp
              aria-hidden="true"
              className="h-3.5 w-3.5 shrink-0"
              data-testid="book-output-unknown-icon"
            />
          )}
          {output.display_name}
        </Button>
      ))}
    </div>
  );
}
