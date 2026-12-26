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
  return (
    <Select
      aria-label={label}
      title={label}
      data-testid="review-connection-select"
      className="h-8 w-auto max-w-[13rem] py-0 text-xs"
      disabled={busy || view === null || empty}
      value={current}
      onChange={event => {
        const connection = event.target.value;
        if (connection) onSelect(connection);
      }}
    >
      {view === null ? (
        <option value="">{t("editor.workflow.reviewConnectionLoading")}</option>
      ) : empty ? (
        <option value="">{t("editor.workflow.reviewConnectionEmpty")}</option>
      ) : (
        <>
          {!current && (
            <option value="" disabled>{t("editor.workflow.reviewConnectionPlaceholder")}</option>
          )}
          {connections.map(connection => (
            <option key={connection.id} value={connection.id}>{connection.name}</option>
          ))}
        </>
      )}
    </Select>
  );
}
