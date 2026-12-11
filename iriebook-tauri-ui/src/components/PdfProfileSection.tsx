import type { LucideIcon } from "lucide-react";

interface PdfProfileSectionProps {
  icon: LucideIcon;
  title: string;
  description?: string;
  testId: string;
  children: React.ReactNode;
}

/** One calm card per concern inside the PDF profile editor. */
export function PdfProfileSection({
  icon: Icon,
  title,
  description,
  testId,
  children,
}: PdfProfileSectionProps) {
  return (
    <section
      data-testid={testId}
      className="rounded-xl border border-border/70 bg-card/40 p-4 shadow-sm"
    >
      <header className="mb-4 flex items-start gap-3">
        <span className="mt-0.5 flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-muted text-muted-foreground">
          <Icon className="h-4 w-4" />
        </span>
        <div className="space-y-0.5">
          <h3 className="text-sm font-semibold leading-tight">{title}</h3>
          {description && (
            <p className="text-xs text-muted-foreground">{description}</p>
          )}
        </div>
      </header>
      {children}
    </section>
  );
}
