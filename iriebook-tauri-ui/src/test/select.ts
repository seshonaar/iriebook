import userEvent, { type UserEvent } from "@testing-library/user-event";
import { screen } from "@testing-library/react";

async function openOption(trigger: HTMLElement, user?: UserEvent) {
  if (user) await user.click(trigger);
  else await userEvent.click(trigger);
}

async function clickOption(option: HTMLElement, user?: UserEvent) {
  if (user) await user.click(option);
  else await userEvent.click(option);
}

/** Open a Radix Select trigger and choose an option by its accessible name. */
export async function chooseOption(
  trigger: HTMLElement,
  option: string | RegExp,
  user?: UserEvent,
): Promise<void> {
  await openOption(trigger, user);
  await clickOption(await screen.findByRole("option", { name: option }), user);
}

/** Open a Radix Select trigger and choose an option by its position in the list. */
export async function chooseOptionAt(
  trigger: HTMLElement,
  index: number,
  user?: UserEvent,
): Promise<void> {
  await openOption(trigger, user);
  const options = await screen.findAllByRole("option");
  await clickOption(options[index], user);
}
