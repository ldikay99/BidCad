/** What to tell the person about a failed request: the engine's own wording, never a stack. */
export function errorText(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}
