import { useTranslation } from "react-i18next";
import type { ConnectionSettingsView } from "../../bindings";
import { Select } from "../ui/select";

/**
 * Compact header selector for the machine-local assessor connection used by Review with AI.
 * It renders the backend view and reports the chosen identity; the connection hook owns the
 * revision-checked write and never patches the view optimistically.
 */
export function ReviewConnectionSelector({
  view,
  busy,
  onSelect,
}: {
  view: ConnectionSettingsView | null;
  busy: boolean;
  onSelect: (connectionId: string) => void;
}) {
  const { t } = useTranslation();
  const connections = view?.connections ?? [];
  const current = view?.roles.assessor ?? "";
  const empty = view !== null && connections.length === 0;
  const label = t("editor.workflow.reviewConnection");
  const options = view === null
    ? [{ value: "", label: t("editor.workflow.reviewConnectionLoading") }]
    : empty
      ? [{ value: "", label: t("editor.workflow.reviewConnectionEmpty") }]
      : [
          ...(!current
            ? [{ value: "", label: t("editor.workflow.reviewConnectionPlaceholder"), disabled: true }]
            : []),
          ...connections.map(connection => ({ value: connection.id, label: connection.name })),
        ];
  return (
    <Select
      aria-label={label}
      title={label}
      data-testid="review-connection-select"
      className="h-8 w-auto max-w-[13rem] py-0 text-xs"
      disabled={busy || view === null || empty}
      value={current}
      options={options}
      onChange={connection => {
        if (connection) onSelect(connection);
      }}
    />
  );
}
