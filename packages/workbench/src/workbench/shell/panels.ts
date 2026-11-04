/**
 * The shell panels that overlay the drawing on small screens (drawers and sheets), opened from the header
 * or the bottom bar. `layers` and `properties` open the same palettes panel and only name it.
 */
export type ShellPanel = "menu" | "tools" | "layers" | "properties" | null;

/** True for the two names of the palettes panel. */
export function isPalettes(panel: ShellPanel): panel is "layers" | "properties" {
  return panel === "layers" || panel === "properties";
}
