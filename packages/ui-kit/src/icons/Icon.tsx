import type { IconProps } from "./core.tsx";
import { ICON_NAMES, ICONS, type IconName } from "./registry.ts";

export { ICON_GROUPS, ICON_NAMES, ICONS, type IconName } from "./registry.ts";

export function Icon({ name, ...props }: IconProps & { name: IconName }) {
  const Glyph = ICONS[name];
  return <Glyph {...props} />;
}

/** Type guard for strings coming from layout files or command metadata. */
export function isIconName(value: string): value is IconName {
  return (ICON_NAMES as readonly string[]).includes(value);
}
