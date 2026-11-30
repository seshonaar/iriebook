import { useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../ui/button";
import type {
  ConnectionCapabilitiesView,
  ConnectionDraft,
  ConnectionModelView,
} from "../../bindings";
import { useTranslationConnections } from "../../hooks/useTranslationConnections";

const KINDS = ["open_router", "open_code_go", "open_ai_compatible", "deterministic"] as const;
const EFFORTS = ["none", "minimal", "low", "medium", "high"] as const;

const DECLARED: ConnectionCapabilitiesView = {
  model_discovery: true,
  structured_output: true,
  cancellation: true,
  usage_reporting: true,
};

function emptyDraft(): ConnectionDraft {
  return {
    id: null,
    name: "",
    kind: "open_router",
    base_url: "",
    model: "",
    capabilities: DECLARED,
    context_window: null,
    // A declared effort rather than the endpoint's default: measured on a real endpoint, the
    // default spent the whole output reservation on reasoning and returned almost no text.
    // Raising it is a deliberate quality choice that also shrinks the safe batch size.
    reasoning_effort: "none",
    api_key: null,
  };
}

/** Machine-local connection editor. It renders what the backend last said and nothing else. */
export function TranslationConnectionsSettings() {
  const { t } = useTranslation();
  const connections = useTranslationConnections();
  const [draft, setDraft] = useState<ConnectionDraft>(emptyDraft);
  const [models, setModels] = useState<ConnectionModelView[]>([]);
  const [modelFilter, setModelFilter] = useState("");
  const modelsRequest = useRef(0);
  const filteredModels = useMemo(() => {
    const query = modelFilter.trim().toLowerCase();
    return query
      ? models.filter(model => model.id.toLowerCase().includes(query))
      : models;
  }, [modelFilter, models]);
  const [secret, setSecret] = useState("");
  // Which connection the typed secret belongs to. The secret itself never leaves this input
  // and is never rendered back from the stored view.
  const [secretFor, setSecretFor] = useState<string | null>(null);

  const loadModels = async (candidate: ConnectionDraft) => {
    const request = ++modelsRequest.current;
    const discovered = await connections.discoverModels(candidate);
    if (request === modelsRequest.current && discovered) {
      setModels(discovered);
      setModelFilter("");
    }
  };

  const edit = (id: string) => {
    const connection = connections.view?.connections.find(item => item.id === id);
    if (!connection) return;
    const next: ConnectionDraft = {
      id: connection.id,
      name: connection.name,
      kind: connection.kind,
      base_url: connection.base_url,
      model: connection.model,
      capabilities: connection.capabilities,
      context_window: connection.context_window,
      reasoning_effort: connection.reasoning_effort,
      api_key: null,
    };
    modelsRequest.current += 1;
    setDraft(next);
    setModels([]);
    setModelFilter("");
    setSecret("");
    setSecretFor(null);
    // Existing connections can discover models without retyping a stored key. New
    // connections wait for the key field or the explicit button.
    if (connection.credential === "present" && connection.capabilities.model_discovery) {
      void loadModels(next);
    }
  };

  const save = async () => {
    const applied = await connections.upsert(draft);
    if (applied) {
      modelsRequest.current += 1;
      setDraft(emptyDraft());
      setModels([]);
      setModelFilter("");
    }
  };

  const chooseModel = (modelId: string) => {
    if (!modelId) return;
    const discovered = models.find(model => model.id === modelId);
    setDraft({
      ...draft,
      model: modelId,
      context_window: discovered?.context_window ?? draft.context_window,
    });
  };

  const saveSecret = async (id: string) => {
    if (await connections.storeSecret(id, secret)) {
      setSecret("");
      setSecretFor(null);
    }
  };

  return (
    <section aria-label={t("translation.connections.title")} data-testid="connections-section" className="flex flex-col gap-3">
      <div className="flex items-center gap-3">
        <h3>{t("translation.connections.title")}</h3>
        <button type="button" disabled={connections.busy} onClick={() => void connections.reload()}>
          {t("translation.connections.reload")}
        </button>
      </div>
      <p>{t("translation.connections.machineLocal")}</p>
      {connections.error && <p role="alert" className="text-destructive">{connections.error}</p>}
      <ul aria-label={t("translation.connections.list")} className="flex flex-col gap-2">
        {connections.view?.connections.map(connection => (
          <li key={connection.id} data-testid={`connection-${connection.id}`} className="flex flex-wrap items-center gap-2 border-b py-1">
            <strong>{connection.name}</strong>
            <span>{t(`translation.connections.kind.${connection.kind}`)}</span>
            <code>{connection.model}</code>
            {connection.context_window !== null && (
              <span>{t("translation.connections.windowShort", { tokens: connection.context_window })}</span>
            )}
            {connection.reasoning_effort !== null && (
              <span>{t(`translation.connections.effort.${connection.reasoning_effort}`)}</span>
            )}
            <span data-testid={`credential-${connection.id}`}>
              {t(`translation.connections.credential.${connection.credential}`)}
            </span>
            <button type="button" disabled={connections.busy} onClick={() => edit(connection.id)}>
              {t("translation.connections.edit")}
            </button>
            <button type="button" disabled={connections.busy} onClick={() => void connections.remove(connection.id)}>
              {t("translation.connections.remove")}
            </button>
            <label className="flex items-center gap-1">
              {t("translation.connections.secret")}
              <input
                type="password"
                aria-label={t("translation.connections.secretFor", { name: connection.name })}
                autoComplete="off"
                value={secretFor === connection.id ? secret : ""}
                onChange={event => {
                  setSecretFor(connection.id);
                  setSecret(event.target.value);
                }}
              />
            </label>
            <Button
              type="button"
              disabled={connections.busy || secretFor !== connection.id || secret.trim() === ""}
              onClick={() => void saveSecret(connection.id)}
            >
              {t("translation.connections.storeSecret")}
            </Button>
            <button type="button" disabled={connections.busy} onClick={() => void connections.clearSecret(connection.id)}>
              {t("translation.connections.clearSecret")}
            </button>
          </li>
        ))}
        {connections.view && connections.view.connections.length === 0 && (
          <li>{t("translation.connections.empty")}</li>
        )}
      </ul>

      <fieldset className="flex flex-col gap-2">
        <legend>{draft.id ? t("translation.connections.editing") : t("translation.connections.add")}</legend>
        <label>{t("translation.connections.name")}
          <input aria-label={t("translation.connections.name")} value={draft.name}
            onChange={event => setDraft({ ...draft, name: event.target.value })} />
        </label>
        <label>{t("translation.connections.kindLabel")}
          <select aria-label={t("translation.connections.kindLabel")} value={draft.kind}
            onChange={event => {
              modelsRequest.current += 1;
              setModels([]);
              setModelFilter("");
              setDraft({
                ...draft,
                kind: event.target.value,
                base_url: "",
                model: "",
                context_window: null,
                api_key: null,
              });
            }}>
            {KINDS.map(kind => <option key={kind} value={kind}>{t(`translation.connections.kind.${kind}`)}</option>)}
          </select>
        </label>
        {draft.kind !== "deterministic" && (
          <label>{t("translation.connections.apiKey")}
            <input
              aria-label={t("translation.connections.apiKey")}
              type="password"
              autoComplete="off"
              value={draft.api_key ?? ""}
              placeholder={t("translation.connections.apiKeyHint")}
              onChange={event => setDraft({ ...draft, api_key: event.target.value })}
            />
          </label>
        )}
        <label>{t("translation.connections.model")}
          <div className="flex items-center gap-2">
            <input aria-label={t("translation.connections.model")} value={draft.model}
              placeholder={t("translation.connections.modelHint")}
              onChange={event => setDraft({ ...draft, model: event.target.value })} />
            <button
              type="button"
              disabled={connections.busy || draft.kind === "deterministic" || !draft.capabilities.model_discovery}
              onClick={() => void loadModels(draft)}
            >
              {t("translation.connections.loadModels")}
            </button>
          </div>
        </label>
        {models.length > 0 && (
          <div className="flex flex-col gap-2">
            <label>{t("translation.connections.filterModels")}
              <input
                aria-label={t("translation.connections.filterModels")}
                type="search"
                value={modelFilter}
                placeholder={t("translation.connections.filterModelsHint", { count: models.length })}
                onChange={event => setModelFilter(event.target.value)}
              />
            </label>
            <label>{t("translation.connections.availableModels")}
              <select
                aria-label={t("translation.connections.availableModels")}
                value=""
                disabled={filteredModels.length === 0}
                onChange={event => chooseModel(event.target.value)}
              >
                <option value="">{filteredModels.length > 0
                  ? t("translation.connections.chooseModel", { count: filteredModels.length })
                  : t("translation.connections.noModelsMatch")}</option>
                {filteredModels.map(model => (
                  <option key={model.id} value={model.id}>
                    {model.id}{model.context_window ? ` — ${model.context_window.toLocaleString()} tokens` : ""}
                  </option>
                ))}
              </select>
            </label>
            <p className="text-sm">
              {t("translation.connections.modelsShown", {
                shown: filteredModels.length,
                total: models.length,
              })}
            </p>
          </div>
        )}
        {/* Everything below is tuning. A first connection only needs a provider and a model. */}
        <details data-testid="advanced-settings">
          <summary>{t("translation.connections.advanced")}</summary>
          <div className="flex flex-col gap-2 pt-2">
            <label>{t("translation.connections.endpoint")}
              <input aria-label={t("translation.connections.endpoint")} value={draft.base_url}
                placeholder={t("translation.connections.endpointHint")}
                onChange={event => setDraft({ ...draft, base_url: event.target.value })} />
            </label>
            <label>{t("translation.connections.contextWindow")}
              <input aria-label={t("translation.connections.contextWindow")} type="number" min={1}
                placeholder={t("translation.connections.contextWindowHint")}
                value={draft.context_window ?? ""}
                onChange={event => setDraft({
                  ...draft,
                  context_window: event.target.value.trim() === "" ? null : Number(event.target.value),
                })} />
            </label>
            <label>{t("translation.connections.reasoningEffort")}
              <select aria-label={t("translation.connections.reasoningEffort")}
                value={draft.reasoning_effort ?? ""}
                onChange={event => setDraft({ ...draft, reasoning_effort: event.target.value || null })}>
                <option value="">{t("translation.connections.effort.endpointDefault")}</option>
                {EFFORTS.map(effort => (
                  <option key={effort} value={effort}>{t(`translation.connections.effort.${effort}`)}</option>
                ))}
              </select>
            </label>
          </div>
        </details>
        <Button type="button" disabled={connections.busy || !connections.view} onClick={() => void save()}>
          {t("translation.connections.save")}
        </Button>
        {connections.view?.revision && (
          <p className="text-sm">{t("translation.connections.revision")}: <code>{connections.view.revision}</code></p>
        )}
      </fieldset>

      <fieldset className="flex flex-col gap-2">
        <legend>{t("translation.connections.roles")}</legend>
        {(["translator", "assessor", "knowledge"] as const).map(role => (
          <label key={role}>{t(`translation.connections.role.${role}`)}
            <select
              aria-label={t(`translation.connections.role.${role}`)}
              disabled={connections.busy}
              value={connections.view?.roles[role] ?? ""}
              onChange={event => void connections.setRole(role, event.target.value || null)}
            >
              <option value="">{t("translation.connections.noRole")}</option>
              {connections.view?.connections.map(connection => (
                <option key={connection.id} value={connection.id}>{connection.name}</option>
              ))}
            </select>
          </label>
        ))}
      </fieldset>
    </section>
  );
}
