import type { I18n } from "@bidcad/i18n";

/* The options of library components in the person's language: what the engine keeps as numbers. */

export interface ComponentOption {
  label: string;
  /** The words for 0, 1, 2…; none for a plain number. */
  words?: readonly string[];
}

/** The option `param` of the component `id`; undefined for one without a name of its own. */
export function componentOption(t: I18n["t"], id: string, param: string): ComponentOption | undefined {
  const no = [t("No"), t("Yes")];
  const options: Readonly<Record<string, ComponentOption>> = {
    build: { label: t("Build"), words: [t("Average"), t("Slim"), t("Broad")] },
    hair: { label: t("Hair"), words: [t("Short"), t("Long"), t("Tied"), t("Cap")] },
    coat: { label: t("Coat"), words: no },
    bag: { label: t("Bag"), words: [t("None"), t("Backpack"), t("Handbag")] },
    step: { label: t("Step"), words: [t("Heel down"), t("Passing"), t("Pushing off")] },
    light: {
      label: t("Light that is on"),
      words:
        id === "signal.pedestrian"
          ? [t("Off"), t("Stop"), t("Walk")]
          : [t("Off"), t("Red"), t("Amber"), t("Green")],
    },
    lights: { label: t("Lights on"), words: no },
    doors: { label: t("Doors"), words: [t("Hinged doors"), t("Sliding doors"), t("Folding doors")] },
    slats: { label: t("Slats"), words: no },
    mirror: { label: t("Mirrored"), words: no },
    sink: { label: t("Sink"), words: no },
    seats: { label: t("Seats") },
    basins: { label: t("Basins") },
    seed: { label: t("Variant") },
    power: { label: t("Power (W)") },
    white: { label: t("Whiteness (0 to 1)") },
  };
  return options[param];
}
