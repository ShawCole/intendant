// The published keymap. The specification fixes the go-to set
// (eleven destinations, reached by pressing g then one letter)
// and the inbox bindings (E done, J/K next/previous), and
// establishes that the keymap is fixed — there is no remapping.
// The letter assignments below are this build's choice, recorded
// in the divergence ledger as invented, and published here and
// in the in-app reference (g then ?).
//
// Routing order, per the pass: overlays/modals first; then text
// entry (shell sequences never fire while typing, except Escape
// and the command summons); then the focused surface's bindings;
// then shell-global bindings. Escape unwinds sequence, overlay,
// modal, selection, in that order.

export interface GoToDestination {
  letter: string;
  label: string;
  surface: string;
  /** Optional surface argument (e.g. the inbox view to open). */
  arg?: string;
}

export const GO_TO: GoToDestination[] = [
  { letter: "h", label: "Home", surface: "inbox", arg: "default" },
  { letter: "n", label: "Notifications", surface: "inbox", arg: "default" },
  { letter: "a", label: "Agents", surface: "agents" },
  { letter: "e", label: "Email (Signal)", surface: "inbox", arg: "signal" },
  { letter: "s", label: "Sent", surface: "sent" },
  { letter: "f", label: "Files", surface: "files" },
  { letter: "d", label: "Documents", surface: "documents" },
  { letter: "t", label: "Tasks", surface: "tasks" },
  { letter: "c", label: "Calendar", surface: "calendar" },
  { letter: "l", label: "Channels", surface: "channels" },
  { letter: "u", label: "Customers", surface: "customers" },
];

export function goToFor(letter: string): GoToDestination | undefined {
  return GO_TO.find((d) => d.letter === letter);
}

/** How long a g sequence waits for its letter, in milliseconds
 * (recorded shell value). */
export const GO_SEQUENCE_WINDOW_MS = 1000;

export const SHELL_BINDINGS: { keys: string; action: string }[] = [
  { keys: "g then ?", action: "This keymap reference" },
  { keys: "Ctrl/Cmd + K", action: "Command menu" },
  { keys: "Ctrl/Cmd + \\", action: "Split: add a pane" },
  { keys: "Ctrl/Cmd + Shift + W", action: "Close the focused pane" },
  { keys: "Alt + ArrowLeft / ArrowRight", action: "Move pane focus" },
  { keys: "Escape", action: "Unwind: sequence, overlay, modal, selection" },
];

export const INBOX_BINDINGS: { keys: string; action: string }[] = [
  { keys: "j / k", action: "Next / previous entry" },
  { keys: "e", action: "Mark done" },
  { keys: "s", action: "Snooze until tomorrow" },
  { keys: "Enter", action: "Open the entry's item" },
];

/** True when the event target is a text-entry context, where
 * shell sequences must not fire. */
export function isTypingTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  const tag = target.tagName;
  return (
    tag === "INPUT" ||
    tag === "TEXTAREA" ||
    tag === "SELECT" ||
    target.isContentEditable
  );
}
