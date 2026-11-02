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

    await user.click(screen.getByRole("button", { name: "translation.connections.edit" }));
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
    expect(await screen.findByText("revision-2")).toBeInTheDocument();
  });

  it("refuses a stale revision and leaves the rendered view exactly as it was", async () => {
    mocked.translationConnectionsUpsert.mockResolvedValue({
      status: "error",
      error: "Connection settings changed since this view was loaded; reload before saving",
    });
    const user = userEvent.setup();
    render(<TranslationConnectionsSettings />);
    await screen.findByText("Primary", { selector: "strong" });

    await user.click(screen.getByRole("button", { name: "translation.connections.edit" }));
    await user.type(screen.getByLabelText("translation.connections.model"), "-stale");
    await user.click(screen.getByRole("button", { name: "translation.connections.save" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("reload before saving");
    expect(screen.getByText("revision-1")).toBeInTheDocument();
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

    const secret = screen.getByLabelText("translation.connections.secretFor");
    await user.type(secret, "sk-live-secret");
    await user.click(screen.getByRole("button", { name: "translation.connections.storeSecret" }));

    await waitFor(() => expect(mocked.translationConnectionsStoreSecret).toHaveBeenCalledWith("connection-1", "sk-live-secret"));
    await waitFor(() => expect((screen.getByLabelText("translation.connections.secretFor") as HTMLInputElement).value).toBe(""));
    expect(screen.queryByDisplayValue("sk-live-secret")).toBeNull();
  });
});

describe("TranslationConnectionsSettings — a first connection stays simple", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mocked.translationConnectionsView.mockResolvedValue({ status: "ok", data: settings({ connections: [], roles: { translator: null, assessor: null, knowledge: null } }) });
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
});
