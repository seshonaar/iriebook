import { screen } from "@testing-library/react";
import type { UserEvent } from "@testing-library/user-event";

/**
 * Chapter and recovery actions live behind the overflow menu so they stay
 * reachable without reserving permanent rows of vertical space.
 */
export async function chooseEditorMenuAction(user: UserEvent, name: string): Promise<void> {
  await user.click(screen.getByTestId("editor-actions-menu"));
  await user.click(await screen.findByRole("menuitem", { name }));
}
