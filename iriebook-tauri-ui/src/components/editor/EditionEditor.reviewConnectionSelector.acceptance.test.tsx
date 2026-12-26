//! Acceptance for the chapter-header Review AI connection selector
//! (production 77f39a4, docs/translation-editor-workflow.md and
//! docs/translation-connections.md). Presentation-only: drives the real
//! EditionEditor with mocked Tauri commands and verifies placement, immediate
//! revision-checked assessor persistence, loading/write/refusal states,
//! placeholder/empty states, Review start resolution, and load gating.

import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands, type ConnectionSettingsView, type EditorWorkspace } from "../../bindings";
import { EditionEditor } from "./EditionEditor";

function connection(id: string, name: string) {
  return {
    id,
    name,
    kind: "open_router",
    base_url: "",
    model: `model-${id}`,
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

function settings(
  assessor: string | null,
  options: {
    connections?: ReturnType<typeof connection>[];
    translator?: string | null;
    knowledge?: string | null;
    revision?: string;
  } = {},
): ConnectionSettingsView {
  return {
    revision: options.revision ?? "rev-7",
    connections: options.connections ?? [connection("primary", "Primary"), connection("second", "Second"), connection("third", "Third")],
    roles: {
      translator: options.translator !== undefined ? options.translator : "primary",
      assessor,
      knowledge: options.knowledge !== undefined ? options.knowledge : "second",
    },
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

const editorPath = "/library/edition/manuscript.md";

async function openEditor() {
  render(<EditionEditor bookPath={editorPath} libraryPath="/library" active />);
  return screen.findByRole("combobox", { name: "editor.workflow.reviewConnection" });
}

async function openReadyEditor(expectedValue = "primary") {
  const select = await openEditor();
  await waitFor(() => expect(select).toBeEnabled());
  await waitFor(() => expect(select).toHaveValue(expectedValue));
  return select;
}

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

describe("Review connection selector acceptance", () => {
  it("sits immediately after Review with AI, lists saved connections, and persists assessor revisions without touching other roles", async () => {
    vi.mocked(commands.translationConnectionsSetRole)
      .mockResolvedValueOnce({
        status: "ok",
        data: settings("second", {
          revision: "rev-8",
          translator: "primary",
          knowledge: "second",
        }),
      })
      .mockResolvedValueOnce({
        status: "ok",
        data: settings("third", {
          revision: "rev-9",
          translator: "primary",
          knowledge: "second",
        }),
      });
    const select = await openReadyEditor("primary");
    const review = screen.getByRole("button", { name: "editor.workflow.reviewWithAi" });
    expect(review.nextElementSibling?.querySelector("select")).toBe(select);
    expect(select).toHaveAccessibleName("editor.workflow.reviewConnection");
    expect(select).toHaveAttribute("title", "editor.workflow.reviewConnection");
    expect(select).toHaveValue("primary");
    const options = within(select).getAllByRole("option");
    expect(options.map(option => option.textContent)).toEqual(["Primary", "Second", "Third"]);
    expect(options.map(option => option.getAttribute("value"))).toEqual(["primary", "second", "third"]);

    fireEvent.change(select, { target: { value: "second" } });
    await waitFor(() => expect(commands.translationConnectionsSetRole).toHaveBeenCalledWith(
      "assessor", "second", "rev-7",
    ));
    await waitFor(() => expect(select).toHaveValue("second"));

    // The next write uses the revision returned by the backend, not a stale view.
    fireEvent.change(select, { target: { value: "third" } });
    await waitFor(() => expect(commands.translationConnectionsSetRole).toHaveBeenLastCalledWith(
      "assessor", "third", "rev-8",
    ));
    await waitFor(() => expect(select).toHaveValue("third"));
    expect(commands.translationConnectionsSetRole).toHaveBeenCalledTimes(2);
    for (const [role] of vi.mocked(commands.translationConnectionsSetRole).mock.calls) {
      expect(role).toBe("assessor");
    }
  });

  it("shows a disabled Choose connection placeholder when assessor is unset and persists the first choice", async () => {
    vi.mocked(commands.translationConnectionsView).mockResolvedValue({
      status: "ok",
      data: settings(null, { connections: [connection("primary", "Primary"), connection("second", "Second")] }),
    });
    vi.mocked(commands.translationConnectionsSetRole).mockResolvedValue({
      status: "ok",
      data: settings("primary", { revision: "rev-8" }),
    });
    const select = await openEditor();
    await waitFor(() => expect(select).toHaveDisplayValue("editor.workflow.reviewConnectionPlaceholder"));

    expect(select).toBeEnabled();
    expect(select).toHaveValue("");
    const placeholder = within(select).getByRole("option", {
      name: "editor.workflow.reviewConnectionPlaceholder",
    });
    expect(placeholder).toBeDisabled();

    fireEvent.change(select, { target: { value: "primary" } });
    await waitFor(() => expect(commands.translationConnectionsSetRole).toHaveBeenCalledWith(
      "assessor", "primary", "rev-7",
    ));
    await waitFor(() => expect(select).toHaveValue("primary"));
    expect(select).toHaveDisplayValue("Primary");
  });

  it("renders a disabled empty state when no connections are saved", async () => {
    vi.mocked(commands.translationConnectionsView).mockResolvedValue({
      status: "ok",
      data: settings(null, { connections: [], translator: null, knowledge: null }),
    });
    const select = await openEditor();
    await waitFor(() => expect(select).toHaveDisplayValue("editor.workflow.reviewConnectionEmpty"));

    expect(select).toBeDisabled();
    fireEvent.change(select, { target: { value: "primary" } });
    expect(commands.translationConnectionsSetRole).not.toHaveBeenCalled();
  });

  it("disables the selector while the view loads and while a role write is pending, keeping the previous value until backend success", async () => {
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

    let resolveWrite!: (value: { status: "ok"; data: ConnectionSettingsView }) => void;
    vi.mocked(commands.translationConnectionsSetRole).mockImplementationOnce(
      () => new Promise(resolve => { resolveWrite = resolve; }),
    );
    fireEvent.change(select, { target: { value: "second" } });
    await waitFor(() => expect(select).toBeDisabled());
    expect(select).toHaveValue("primary");
    expect(commands.translationConnectionsSetRole).toHaveBeenCalledWith("assessor", "second", "rev-7");

    act(() => resolveWrite({ status: "ok", data: settings("second", { revision: "rev-8" }) }));
    await waitFor(() => expect(select).toHaveValue("second"));
    expect(select).toBeEnabled();
  });

  it("keeps the previous selection and error on a refused write, then retries with the same revision and clears the error", async () => {
    vi.mocked(commands.translationConnectionsSetRole)
      .mockResolvedValueOnce({
        status: "error",
        error: "Connection settings changed since this view was loaded; reload before saving",
      })
      .mockResolvedValueOnce({
        status: "ok",
        data: settings("second", { revision: "rev-8" }),
      });
    const select = await openReadyEditor("primary");

    fireEvent.change(select, { target: { value: "second" } });
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Connection settings changed since this view was loaded; reload before saving",
    );
    expect(select).toHaveValue("primary");
    await waitFor(() => expect(select).toBeEnabled());

    fireEvent.change(select, { target: { value: "second" } });
    await waitFor(() => expect(commands.translationConnectionsSetRole).toHaveBeenCalledTimes(2));
    expect(vi.mocked(commands.translationConnectionsSetRole).mock.calls).toEqual([
      ["assessor", "second", "rev-7"],
      ["assessor", "second", "rev-7"],
    ]);
    await waitFor(() => expect(select).toHaveValue("second"));
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("lets Review with AI start with connection:null after saving a new assessor", async () => {
    vi.mocked(commands.translationConnectionsSetRole).mockResolvedValue({
      status: "ok",
      data: settings("second", { revision: "rev-8" }),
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
    const select = await openReadyEditor("primary");
    fireEvent.change(select, { target: { value: "second" } });
    await waitFor(() => expect(select).toHaveValue("second"));

    fireEvent.click(screen.getByRole("button", { name: "editor.workflow.reviewWithAi" }));
    await waitFor(() => expect(commands.translationAssessmentStart).toHaveBeenCalledWith(
      editorPath,
      { chapter: "c0", connection: null, library_path: "/library" },
    ));
  });

  it("refreshes the saved selector when settingsRevision changes", async () => {
    vi.mocked(commands.translationConnectionsView)
      .mockResolvedValueOnce({ status: "ok", data: settings("primary", { revision: "rev-7" }) })
      .mockResolvedValueOnce({ status: "ok", data: settings("second", { revision: "rev-8" }) });
    const { rerender } = render(
      <EditionEditor bookPath={editorPath} libraryPath="/library" active settingsRevision={0} />,
    );
    const select = await screen.findByRole("combobox", { name: "editor.workflow.reviewConnection" });
    await waitFor(() => expect(select).toHaveValue("primary"));

    rerender(
      <EditionEditor bookPath={editorPath} libraryPath="/library" active settingsRevision={1} />,
    );
    await waitFor(() => expect(commands.translationConnectionsView).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(select).toHaveValue("second"));
  });

  it("keeps the selector unavailable when Review with AI is not offered and loads only when the tools tab needs roles", async () => {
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
    vi.mocked(commands.translationConnectionsView).mockResolvedValue({
      status: "ok",
      data: settings("primary", { translator: null, knowledge: "second" }),
    });
    render(
      <EditionEditor bookPath={editorPath} libraryPath="/library" active
        onOpenTranslationSettings={() => {}} />,
    );
    await screen.findByRole("textbox", { name: "editor.translation" });
    expect(screen.queryByRole("button", { name: "editor.workflow.reviewWithAi" })).not.toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "editor.workflow.reviewConnection" })).not.toBeInTheDocument();
    expect(commands.translationConnectionsView).not.toHaveBeenCalled();

    fireEvent.mouseDown(screen.getByRole("tab", { name: "editor.chapterTools" }), { button: 0 });
    await waitFor(() => expect(commands.translationConnectionsView).toHaveBeenCalled());
    expect(await screen.findByTestId("translation-settings-hint")).toHaveTextContent(
      "translation.settings.missing.translate",
    );
    expect(screen.queryByRole("combobox", { name: "editor.workflow.reviewConnection" })).not.toBeInTheDocument();
  });

  it("keeps hidden visited editions from loading connections until activated", async () => {
    const { rerender } = render(
      <EditionEditor bookPath={editorPath} libraryPath="/library" active={false}
        onOpenTranslationSettings={() => {}} />,
    );
    await act(async () => {});
    expect(commands.translationConnectionsView).not.toHaveBeenCalled();
    expect(screen.queryByRole("combobox", { name: "editor.workflow.reviewConnection" })).not.toBeInTheDocument();

    rerender(
      <EditionEditor bookPath={editorPath} libraryPath="/library" active
        onOpenTranslationSettings={() => {}} />,
    );
    const select = await screen.findByRole("combobox", { name: "editor.workflow.reviewConnection" });
    await waitFor(() => expect(select).toHaveValue("primary"));
    expect(commands.translationConnectionsView).toHaveBeenCalled();
  });
});
