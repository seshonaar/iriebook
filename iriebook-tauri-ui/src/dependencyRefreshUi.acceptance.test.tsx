import { beforeEach, describe, expect, it, vi } from "vitest";

import { commands } from "./bindings";
import { getLatestEditorial, saveEditorialGit } from "./editorialGitTransport";
import { render } from "./pdfProfileForm";

const mockedCommands = vi.mocked(commands);

describe("dependency refresh optional/null handling", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("resolves an omitted or null PDF render line_spacing to the default", () => {
    const omitted = render({
      id: "draft_2_digital",
      label: "Default",
      page: { width: "6in", height: "9in" },
      render: { enabled: true },
      identifier_display: "simple",
      readonly: false,
    });
    expect(omitted.line_spacing).toBe(1.2);
    expect(omitted.enabled).toBe(true);

    const explicitNull = render({
      id: "draft_2_digital",
      label: "Default",
      page: { width: "6in", height: "9in" },
      render: { enabled: true, line_spacing: null },
      identifier_display: "simple",
      readonly: false,
    });
    expect(explicitNull.line_spacing).toBe(1.2);

    const explicitValue = render({
      id: "draft_2_digital",
      label: "Default",
      page: { width: "6in", height: "9in" },
      render: { line_spacing: 1.6 },
      identifier_display: "simple",
      readonly: false,
    });
    expect(explicitValue.line_spacing).toBe(1.6);
  });

  it("keeps Save and Get Latest conflict/message handling stable when serde omits optional fields", async () => {
    mockedCommands.editorialGitSave.mockResolvedValueOnce({
      status: "ok",
      data: { settlements: [], error: null },
    } as never);
    const saved = await saveEditorialGit("/synthetic/library", "Save synthetic work");
    expect(mockedCommands.editorialGitSave).toHaveBeenCalledWith({
      workspace_path: "/synthetic/library",
      message: "Save synthetic work",
      editors: [],
    });
    expect(saved).toEqual({ message: "", conflict: null });

    mockedCommands.editorialGetLatest.mockResolvedValueOnce({
      status: "ok",
      data: {
        settlements: [],
        error: null,
        message: "Already current",
        conflict: {
          paths: ["manuscript.md"],
          operation: "rebase",
        },
      },
    } as never);
    const latest = await getLatestEditorial("/synthetic/library");
    expect(mockedCommands.editorialGetLatest).toHaveBeenCalledWith({
      workspace_path: "/synthetic/library",
      editors: [],
    });
    expect(latest.message).toBe("Already current");
    expect(latest.conflict).toEqual({
      paths: ["manuscript.md"],
      operation: "rebase",
    });

    mockedCommands.editorialGetLatest.mockResolvedValueOnce({
      status: "ok",
      data: { settlements: [], error: null },
    } as never);
    const absentConflict = await getLatestEditorial("/synthetic/library");
    expect(absentConflict).toEqual({ message: "", conflict: null });
  });
});
