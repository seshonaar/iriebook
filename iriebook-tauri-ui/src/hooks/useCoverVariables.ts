import { useCallback, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { commands, type CoverPanelFailure, type CoverPanelState } from "../bindings";
import type { CoverVariableRow } from "../components/CoverVariablesSection";

interface UseCoverVariablesOptions {
  bookPath: string;
  onFailure: (failure: CoverPanelFailure) => void;
  onSaved: (state: CoverPanelState) => void;
}

function rowsFromState(state: CoverPanelState): CoverVariableRow[] {
  return state.custom_variables.map((variable, index) => ({
    id: index + 1,
    ...variable,
  }));
}

export function useCoverVariables({
  bookPath,
  onFailure,
  onSaved,
}: UseCoverVariablesOptions) {
  const { t } = useTranslation();
  const [variables, setVariables] = useState<CoverVariableRow[]>([]);
  const [dirty, setDirty] = useState(false);
  const [saving, setSaving] = useState(false);
  const nextId = useRef(1);
  const loaded = useRef(false);
  const dirtyRef = useRef(false);

  const apply = useCallback((state: CoverPanelState) => {
    setVariables(rowsFromState(state));
    nextId.current = state.custom_variables.length + 1;
    setDirty(false);
    dirtyRef.current = false;
    loaded.current = true;
  }, []);

  const sync = useCallback(
    (state: CoverPanelState) => {
      if (loaded.current && dirtyRef.current) return;
      apply(state);
    },
    [apply]
  );

  const markDirty = useCallback(() => {
    dirtyRef.current = true;
    setDirty(true);
  }, []);

  const add = useCallback(() => {
    setVariables((previous) => [
      ...previous,
      { id: nextId.current++, name: "", value: "" },
    ]);
    markDirty();
  }, [markDirty]);

  const update = useCallback(
    (id: number, field: "name" | "value", value: string) => {
      setVariables((previous) =>
        previous.map((variable) =>
          variable.id === id ? { ...variable, [field]: value } : variable
        )
      );
      markDirty();
    },
    [markDirty]
  );

  const remove = useCallback(
    (id: number) => {
      setVariables((previous) => previous.filter((variable) => variable.id !== id));
      markDirty();
    },
    [markDirty]
  );

  const save = useCallback(async () => {
    setSaving(true);
    const result = await commands.coverSaveCustomVariables(
      bookPath,
      variables.map(({ name, value }) => ({ name, value }))
    );
    setSaving(false);
    if (result.status === "error") {
      onFailure(result.error);
      return;
    }
    apply(result.data);
    onSaved(result.data);
    toast.success(t("cover.variables.saved"));
  }, [apply, bookPath, onFailure, onSaved, t, variables]);

  return { variables, dirty, saving, sync, add, update, remove, save };
}
