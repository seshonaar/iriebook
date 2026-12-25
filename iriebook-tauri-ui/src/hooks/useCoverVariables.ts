import { useCallback, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import {
  commands,
  type CoverPanelFailure,
  type CoverPanelState,
} from "../bindings";
import type { CoverFieldRow } from "../components/CoverVariablesSection";

interface UseCoverVariablesOptions {
  bookPath: string;
  onFailure: (failure: CoverPanelFailure) => void;
  onSaved: (state: CoverPanelState) => void;
}

function rowsFromState(state: CoverPanelState): {
  fields: CoverFieldRow[];
  customCount: number;
} {
  let customCount = 0;
  const fields = state.fields.map((field) => {
    if (field.kind === "standard") {
      return {
        id: `standard-${field.name}`,
        name: field.name,
        kind: field.kind,
        value: field.value,
        defaultValue: field.default_value,
      };
    }
    customCount += 1;
    return {
      id: `custom-${customCount}`,
      name: field.name,
      kind: field.kind,
      value: field.value,
      defaultValue: field.default_value,
    };
  });
  return { fields, customCount };
}

export function useCoverVariables({
  bookPath,
  onFailure,
  onSaved,
}: UseCoverVariablesOptions) {
  const { t } = useTranslation();
  const [fields, setFields] = useState<CoverFieldRow[]>([]);
  const [dirty, setDirty] = useState(false);
  const [saving, setSaving] = useState(false);
  const nextId = useRef(1);
  const loaded = useRef(false);
  const dirtyRef = useRef(false);

  const apply = useCallback((state: CoverPanelState) => {
    const next = rowsFromState(state);
    setFields(next.fields);
    nextId.current = next.customCount + 1;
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
    setFields((previous) => [
      ...previous,
      {
        id: `custom-${nextId.current++}`,
        name: "",
        kind: "custom",
        value: "",
        defaultValue: "",
      },
    ]);
    markDirty();
  }, [markDirty]);

  const updateValue = useCallback(
    (id: string, value: string) => {
      setFields((previous) =>
        previous.map((field) =>
          field.id === id ? { ...field, value } : field
        )
      );
      markDirty();
    },
    [markDirty]
  );

  const updateName = useCallback(
    (id: string, name: string) => {
      setFields((previous) =>
        previous.map((field) =>
          field.id === id && field.kind === "custom"
            ? { ...field, name }
            : field
        )
      );
      markDirty();
    },
    [markDirty]
  );

  const remove = useCallback(
    (id: string) => {
      setFields((previous) =>
        previous.filter((field) => field.id !== id || field.kind !== "custom")
      );
      markDirty();
    },
    [markDirty]
  );

  const save = useCallback(async () => {
    setSaving(true);
    const result = await commands.coverSaveFields(
      bookPath,
      fields.map(({ name, kind, value }) => ({ name, kind, value }))
    );
    setSaving(false);
    if (result.status === "error") {
      onFailure(result.error);
      return;
    }
    apply(result.data);
    onSaved(result.data);
    toast.success(t("cover.variables.saved"));
  }, [apply, bookPath, fields, onFailure, onSaved, t]);

  return {
    fields,
    dirty,
    saving,
    sync,
    add,
    updateValue,
    updateName,
    remove,
    save,
  };
}
