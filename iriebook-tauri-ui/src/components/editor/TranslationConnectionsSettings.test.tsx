import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { commands, type ConnectionSettingsView } from "../../bindings";
import { TranslationConnectionsSettings } from "./TranslationConnectionsSettings";

const mocked = vi.mocked(commands);

function settings(overrides: Partial<ConnectionSettingsView> = {}): ConnectionSettingsView {
  return {
    revision: "revision-1",
    connections: [
      {
        id: "connection-1",
        name: "Primary",
        kind: "open_router",
        base_url: "https://openrouter.ai/api/v1",
        model: "anthropic/claude",
        capabilities: { model_discovery: true, structured_output: true, cancellation: true, usage_reporting: true },
        context_window: 128000,
        reasoning_effort: "none",
        credential: "present",
      },
    ],
    roles: { translator: "connection-1", assessor: null, knowledge: null },
    ...overrides,
  };
}

describe("TranslationConnectionsSettings", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mocked.translationConnectionsView.mockResolvedValue({ status: "ok", data: settings() });
    mocked.translationConnectionsDiscoverModels.mockResolvedValue({
      status: "ok",
      data: [],
    });
  });

  afterEach(() => {
    cleanup();
  });

  it("shows the stored credential state without ever rendering the secret", async () => {
    render(<TranslationConnectionsSettings />);
    expect(await screen.findByText("Primary", { selector: "strong" })).toBeInTheDocument();
    expect(screen.getByTestId("credential-connection-1")).toHaveTextContent(
      "translation.connections.credential.present",
    );
    expect(screen.queryByText("revision-1")).not.toBeInTheDocument();
    const inputs = screen.getAllByRole("textbox") as HTMLInputElement[];
    expect(inputs.every(input => input.value === "" || input.value === "https://openrouter.ai/api/v1")).toBe(true);
  });

  it("saves against the revision it read and adopts the view the backend returns", async () => {
    mocked.translationConnectionsUpsert.mockResolvedValue({
      status: "ok",
      data: settings({
        revision: "revision-2",
        connections: [{ ...settings().connections[0], model: "anthropic/claude-2" }],
      }),
    });
    const user = userEvent.setup();
    render(<TranslationConnectionsSettings />);
    await screen.findByText("Primary", { selector: "strong" });

    await user.click(screen.getByRole("button", { name: "translation.connections.menuFor" }));
    await user.click(await screen.findByRole("menuitem", { name: "translation.connections.edit" }));
    const model = screen.getByLabelText("translation.connections.model");
    await user.clear(model);
    await user.type(model, "anthropic/claude-2");
    await user.click(screen.getByRole("button", { name: "translation.connections.save" }));

    await waitFor(() => expect(mocked.translationConnectionsUpsert).toHaveBeenCalled());
    const [draft, revision] = mocked.translationConnectionsUpsert.mock.calls[0];
    expect(revision).toBe("revision-1");
    expect(draft.model).toBe("anthropic/claude-2");
    // An untouched declaration travels with the edit instead of being dropped.
    expect(draft.context_window).toBe(128000);
    expect(draft.reasoning_effort).toBe("none");
    expect(await screen.findByText("anthropic/claude-2")).toBeInTheDocument();
  });

  it("duplicates a connection from its row menu and renders the copy the backend returns", async () => {
    const source = settings().connections[0];
    mocked.translationConnectionsDuplicate.mockResolvedValue({
      status: "ok",
      data: settings({
        revision: "revision-2",
        connections: [source, { ...source, id: "connection-2", name: "Primary (copy)" }],
      }),
    });
    const user = userEvent.setup();
    render(<TranslationConnectionsSettings />);
    await screen.findByText("Primary", { selector: "strong" });

    await user.click(screen.getByRole("button", { name: "translation.connections.menuFor" }));
    await user.click(await screen.findByRole("menuitem", { name: "translation.connections.duplicate" }));

    await waitFor(() =>
      expect(mocked.translationConnectionsDuplicate).toHaveBeenCalledWith("connection-1", "revision-1"),
    );
    expect(await screen.findByText("Primary (copy)", { selector: "strong" })).toBeInTheDocument();
    // The copy carries the original's declared settings and credential state as the backend
    // reported them; the row does not invent a local draft for it.
    expect(screen.getByTestId("credential-connection-2")).toHaveTextContent(
      "translation.connections.credential.present",
    );
    expect(screen.getByLabelText("translation.connections.name")).toHaveValue("");
  });

  it("refuses a stale revision and leaves the rendered view exactly as it was", async () => {
    mocked.translationConnectionsUpsert.mockResolvedValue({
      status: "error",
      error: "Connection settings changed since this view was loaded; reload before saving",
    });
    const user = userEvent.setup();
    render(<TranslationConnectionsSettings />);
    await screen.findByText("Primary", { selector: "strong" });

    await user.click(screen.getByRole("button", { name: "translation.connections.menuFor" }));
    await user.click(await screen.findByRole("menuitem", { name: "translation.connections.edit" }));
    await user.type(screen.getByLabelText("translation.connections.model"), "-stale");
    await user.click(screen.getByRole("button", { name: "translation.connections.save" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("reload before saving");
    expect(screen.getByText("anthropic/claude")).toBeInTheDocument();
  });

  it("sends a typed credential once and clears it afterwards", async () => {
    mocked.translationConnectionsStoreSecret.mockResolvedValue({
      status: "ok",
      data: settings({
        revision: "revision-2",
        connections: [{ ...settings().connections[0], credential: "present" }],
      }),
    });
    const user = userEvent.setup();
    render(<TranslationConnectionsSettings />);
    await screen.findByText("Primary", { selector: "strong" });

    await user.click(screen.getByRole("button", { name: "translation.connections.menuFor" }));
    await user.click(await screen.findByRole("menuitem", { name: "translation.connections.storeSecret" }));
    const secret = await screen.findByLabelText("translation.connections.secretFor");
    await user.type(secret, "sk-live-secret");
    await user.click(screen.getByRole("button", { name: "translation.connections.storeSecret" }));

    await waitFor(() => expect(mocked.translationConnectionsStoreSecret).toHaveBeenCalledWith("connection-1", "sk-live-secret"));
    await waitFor(() => expect(screen.queryByLabelText("translation.connections.secretFor")).not.toBeInTheDocument());
    expect(screen.queryByDisplayValue("sk-live-secret")).toBeNull();
  });

  it("keeps every connection action in one row menu", async () => {
    mocked.translationConnectionsRemove.mockResolvedValue({
      status: "ok",
      data: settings({ connections: [], roles: { translator: null, assessor: null, knowledge: null } }),
    });
    const user = userEvent.setup();
    render(<TranslationConnectionsSettings />);
    await screen.findByText("Primary", { selector: "strong" });

    await user.click(screen.getByRole("button", { name: "translation.connections.menuFor" }));
    for (const action of ["edit", "duplicate", "storeSecret", "clearSecret", "remove"]) {
      expect(await screen.findByRole("menuitem", { name: `translation.connections.${action}` })).toBeInTheDocument();
    }
    await user.click(screen.getByRole("menuitem", { name: "translation.connections.remove" }));
    await waitFor(() => expect(mocked.translationConnectionsRemove).toHaveBeenCalledWith("connection-1", "revision-1"));
  });
});

describe("TranslationConnectionsSettings — a first connection stays simple", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mocked.translationConnectionsView.mockResolvedValue({ status: "ok", data: settings({ connections: [], roles: { translator: null, assessor: null, knowledge: null } }) });
    mocked.translationConnectionsDiscoverModels.mockResolvedValue({
      status: "ok",
      data: [],
    });
  });

  afterEach(() => cleanup());

  it("shows provider, model and name, and keeps the tuning collapsed", async () => {
    render(<TranslationConnectionsSettings />);
    expect(await screen.findByLabelText("translation.connections.name")).toBeVisible();
    expect(screen.getByLabelText("translation.connections.kindLabel")).toBeVisible();
    expect(screen.getByLabelText("translation.connections.model")).toBeVisible();

    const advanced = screen.getByTestId("advanced-settings");
    expect(advanced).not.toHaveAttribute("open");
    expect(advanced).toHaveTextContent("translation.connections.advanced");
  });

  it("loads OpenCode Go models from a typed key and fills the chosen model", async () => {
    mocked.translationConnectionsDiscoverModels.mockResolvedValueOnce({
      status: "ok",
      data: [
        {
          id: "deepseek-v4.1-flash",
          context_window: 1000000,
          supports_structured_output: true,
        },
        {
          id: "glm-5.3",
          context_window: 1000000,
          supports_structured_output: true,
        },
      ],
    });
    mocked.translationConnectionsUpsert.mockResolvedValue({
      status: "ok",
      data: settings({
        revision: "revision-2",
        connections: [
          {
            id: "connection-2",
            name: "Go",
            kind: "open_code_go",
            base_url: "https://opencode.ai/inference/go/openai/v1",
            model: "deepseek-v4.1-flash",
            capabilities: { model_discovery: true, structured_output: true, cancellation: true, usage_reporting: true },
            context_window: 1000000,
            reasoning_effort: "none",
            credential: "present",
          },
        ],
        roles: { translator: null, assessor: null, knowledge: null },
      }),
    });
    const user = userEvent.setup();
    render(<TranslationConnectionsSettings />);
    await screen.findByLabelText("translation.connections.name");

    await user.selectOptions(screen.getByLabelText("translation.connections.kindLabel"), "open_code_go");
    await user.type(screen.getByLabelText("translation.connections.name"), "Go");
    const apiKey = screen.getByLabelText("translation.connections.apiKey");
    expect(apiKey).toHaveAttribute("type", "password");
    await user.type(apiKey, "sk-go-test-key");
    await user.click(screen.getByRole("button", { name: "translation.connections.loadModels" }));

    await waitFor(() =>
      expect(mocked.translationConnectionsDiscoverModels).toHaveBeenCalledWith(
        expect.objectContaining({
          kind: "open_code_go",
          api_key: "sk-go-test-key",
          base_url: "",
        }),
      ),
    );
    await user.type(
      screen.getByLabelText("translation.connections.filterModels"),
      "glm",
    );
    const modelOptions = screen
      .getByLabelText("translation.connections.availableModels")
      .querySelectorAll("option");
    expect(Array.from(modelOptions).some(option => option.value === "glm-5.3")).toBe(true);
    expect(Array.from(modelOptions).some(option => option.value === "deepseek-v4.1-flash")).toBe(false);

    await user.selectOptions(
      screen.getByLabelText("translation.connections.availableModels"),
      "glm-5.3",
    );
    expect(screen.getByLabelText("translation.connections.model")).toHaveValue("glm-5.3");
    expect(screen.getByLabelText("translation.connections.contextWindow")).toHaveValue(1000000);

    await user.click(screen.getByRole("button", { name: "translation.connections.save" }));
    await waitFor(() => expect(mocked.translationConnectionsUpsert).toHaveBeenCalled());
    const [draft] = mocked.translationConnectionsUpsert.mock.calls[0];
    expect(draft).toEqual(
      expect.objectContaining({
        kind: "open_code_go",
        name: "Go",
        model: "glm-5.3",
        context_window: 1000000,
        api_key: "sk-go-test-key",
      }),
    );
    expect(screen.queryByDisplayValue("sk-go-test-key")).toBeNull();
  });
});
