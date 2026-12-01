import { screen } from "@testing-library/react";
import type { UserEvent } from "@testing-library/user-event";

/**
 * Editor recovery actions live behind the overflow menu so they stay reachable
 * without reserving a permanent row of vertical space.
 */
export async function chooseEditorDiagnostic(user: UserEvent, name: string): Promise<void> {
  await user.click(screen.getByTestId("editor-diagnostics-menu"));
  await user.click(await screen.findByRole("menuitem", { name }));
}
