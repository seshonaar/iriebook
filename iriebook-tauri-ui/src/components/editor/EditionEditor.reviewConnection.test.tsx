import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands, type ConnectionSettingsView, type EditorWorkspace } from "../../bindings";
import { EditionEditor } from "./EditionEditor";

function connection(id: string, name: string) {
  return {
    id,
    name,
    kind: "open_router",
    base_url: "",
    model: "model",
    capabilities: {
      model_discovery: true,
      structured_output: true,
      cancellation: true,
      usage_reporting: true,
    },
    context_window: null,
    reasoning_effort: null,
    credential: "present",
  };
}

function settings(assessor: string | null, connections = [connection("primary", "Primary"), connection("second", "Second")]): ConnectionSettingsView {
  return {
    revision: "rev-7",
    connections,
    roles: { translator: null, assessor, knowledge: null },
  };
}

function workspace(overrides: Partial<EditorWorkspace["chapters"][number]> = {}): EditorWorkspace {
  return {
    requires_reconnect: false,
    edition_id: "edition",
    checkpoint_id: "checkpoint",
    revision: "r1",
    saved_revision: "r1",
    dirty: false,
    review: null,
    source_matches_at_last_refresh: false,
    chapters: [{
      id: "c0",
      heading: "One",
      kind: "chapter",
      source: "Source text.",
      text: "Draft translation.",
      saved_text: "Draft translation.",
      saved: true,
      accepted: false,
      edited_since_acceptance: false,
      retained: false,
      retired: false,
      observed_source_differs: false,
      acceptances: [],
      ...overrides,
    }],
  };
}

async function openEditor() {
  render(<EditionEditor bookPath="/library/edition/manuscript.md" libraryPath="/library" active />);
  return screen.findByRole("combobox", { name: "editor.workflow.reviewConnection" });
}

describe("review AI connection selector", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({
      status: "ok",
      data: { type: "opened", workspace: workspace() },
    });
    vi.mocked(commands.translationConnectionsView).mockResolvedValue({
      status: "ok",
      data: settings("primary"),
    });
  });

  it("sits immediately after Review with AI, shows the saved assessor connection, and updates the role immediately", async () => {
    vi.mocked(commands.translationConnectionsSetRole).mockResolvedValue({
      status: "ok",
      data: settings("second"),
    });
    const select = await openEditor();
    const review = screen.getByRole("button", { name: "editor.workflow.reviewWithAi" });
    expect(select).toHaveValue("primary");
    expect(review.nextElementSibling?.querySelector("select")).toBe(select);

    fireEvent.change(select, { target: { value: "second" } });

    await waitFor(() => expect(commands.translationConnectionsSetRole).toHaveBeenCalledWith(
      "assessor", "second", "rev-7",
    ));
    await waitFor(() => expect(select).toHaveValue("second"));
  });

  it("keeps the previous selection and surfaces the backend error when the role write is refused", async () => {
    vi.mocked(commands.translationConnectionsSetRole).mockResolvedValue({
      status: "error",
      error: "Connection settings changed since this view was loaded; reload before saving",
    });
    const select = await openEditor();

    fireEvent.change(select, { target: { value: "second" } });

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Connection settings changed since this view was loaded; reload before saving",
    );
    expect(select).toHaveValue("primary");
  });

  it("disables the selector while the connection view loads and while a role write is in flight", async () => {
    let resolveView!: (value: { status: "ok"; data: ConnectionSettingsView }) => void;
    vi.mocked(commands.translationConnectionsView).mockImplementationOnce(
      () => new Promise(resolve => { resolveView = resolve; }),
    );
    const select = await openEditor();
    expect(select).toBeDisabled();
    expect(select).toHaveDisplayValue("editor.workflow.reviewConnectionLoading");

    act(() => resolveView({ status: "ok", data: settings("primary") }));
    await waitFor(() => expect(select).toHaveValue("primary"));
    expect(select).toBeEnabled();

    let resolveRole!: (value: { status: "ok"; data: ConnectionSettingsView }) => void;
    vi.mocked(commands.translationConnectionsSetRole).mockImplementationOnce(
      () => new Promise(resolve => { resolveRole = resolve; }),
    );
    fireEvent.change(select, { target: { value: "second" } });
    await waitFor(() => expect(select).toBeDisabled());
    expect(commands.translationConnectionsSetRole).toHaveBeenCalledWith("assessor", "second", "rev-7");

    act(() => resolveRole({ status: "ok", data: settings("second") }));
    await waitFor(() => expect(select).toHaveValue("second"));
    expect(select).toBeEnabled();
  });

  it("renders a disabled empty state when no connections are saved", async () => {
    vi.mocked(commands.translationConnectionsView).mockResolvedValue({
      status: "ok",
      data: settings(null, []),
    });
    const select = await openEditor();

    expect(select).toBeDisabled();
    expect(select).toHaveDisplayValue("editor.workflow.reviewConnectionEmpty");
  });

  it("stays unavailable whenever Review with AI is not offered", async () => {
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({
      status: "ok",
      data: {
        type: "opened",
        workspace: workspace({
          accepted: true,
          acceptances: [{ id: "a1", accepted_at: "", source_manuscript: "", source: "", translation: "" }],
        }),
      },
    });
    render(<EditionEditor bookPath="/library/edition/manuscript.md" libraryPath="/library" active />);
    await screen.findByRole("textbox", { name: "editor.translation" });

    expect(screen.queryByRole("button", { name: "editor.workflow.reviewWithAi" })).not.toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "editor.workflow.reviewConnection" })).not.toBeInTheDocument();
  });

  it("refreshes the selected connection after settings change", async () => {
    vi.mocked(commands.translationConnectionsView)
      .mockResolvedValueOnce({ status: "ok", data: settings("primary") })
      .mockResolvedValueOnce({ status: "ok", data: settings("second") });
    const { rerender } = render(
      <EditionEditor bookPath="/library/edition/manuscript.md" libraryPath="/library" active settingsRevision={0} />,
    );
    const select = await screen.findByRole("combobox", { name: "editor.workflow.reviewConnection" });
    expect(select).toHaveValue("primary");

    rerender(
      <EditionEditor bookPath="/library/edition/manuscript.md" libraryPath="/library" active settingsRevision={1} />,
    );

    await waitFor(() => expect(select).toHaveValue("second"));
  });

  it("lets Review with AI resolve the newly saved assessor role at start", async () => {
    vi.mocked(commands.translationConnectionsSetRole).mockResolvedValue({
      status: "ok",
      data: settings("second"),
    });
    vi.mocked(commands.translationAssessmentStart).mockResolvedValue({
      status: "ok",
      data: {
        state: "existing",
        operation: null,
        message: null,
        reason: null,
        source_passages: null,
        translation_passages: null,
        alignment_location: null,
      },
    });
    const select = await openEditor();
    fireEvent.change(select, { target: { value: "second" } });
    await waitFor(() => expect(select).toHaveValue("second"));

    fireEvent.click(screen.getByRole("button", { name: "editor.workflow.reviewWithAi" }));

    await waitFor(() => expect(commands.translationAssessmentStart).toHaveBeenCalledWith(
      "/library/edition/manuscript.md",
      { chapter: "c0", connection: null, library_path: "/library" },
    ));
  });
});
