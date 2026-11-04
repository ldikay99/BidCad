import type { ConsoleMessage } from "@playwright/test";

/**
 * Console messages a browser prints about the page's own valid markup, not about a fault. WebKit does not know
 * the viewport key `interactive-widget` (which Chromium and Firefox on phones use to resize the layout when the
 * on-screen keyboard opens) and logs that it ignored it.
 */
const BENIGN = [/^Viewport argument key "interactive-widget" not recognized and ignored\.$/];

/** True when a console message is an error the app is responsible for. */
export function isConsoleError(message: ConsoleMessage): boolean {
  return message.type() === "error" && !BENIGN.some((pattern) => pattern.test(message.text()));
}
