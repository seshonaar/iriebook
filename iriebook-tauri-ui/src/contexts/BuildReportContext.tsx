import { createContext, useCallback, useContext, useState, type ReactNode } from "react";
import type { BuildReportView } from "../bindings";
import { BuildReportDialog } from "../components/BuildReportDialog";

interface BuildReportContextValue {
  /** Queue a report; only results that need attention are shown by callers. */
  showBuildReport: (report: BuildReportView) => void;
}

const BuildReportContext = createContext<BuildReportContextValue | undefined>(
  undefined
);

/**
 * Hosts the shared build result dialog above every surface that can start a build.
 * Batch runs queue their reports so no blocked book is lost behind another.
 */
export function BuildReportProvider({ children }: { children: ReactNode }) {
  const [queue, setQueue] = useState<BuildReportView[]>([]);

  const showBuildReport = useCallback((report: BuildReportView) => {
    setQueue((current) => [...current, report]);
  }, []);

  const closeCurrent = useCallback(() => {
    setQueue((current) => current.slice(1));
  }, []);

  return (
    <BuildReportContext.Provider value={{ showBuildReport }}>
      {children}
      <BuildReportDialog report={queue[0] ?? null} onClose={closeCurrent} />
    </BuildReportContext.Provider>
  );
}

export function useBuildReport() {
  const context = useContext(BuildReportContext);
  if (!context) {
    throw new Error("useBuildReport must be used within BuildReportProvider");
  }
  return context;
}
