import type { I18n } from "@bidcad/i18n";

/** What doors, windows and holes of a wall are called. */
export function openingNames(t: I18n["t"]): Readonly<Record<string, string>> {
  return {
    hole: t("Opening"),
    door: t("Door"),
    doubleDoor: t("Double door"),
    swingDoor: t("Swing door"),
    slidingDoor: t("Sliding door"),
    wallSlidingDoor: t("Door that slides on the wall"),
    bypassDoor: t("Bypass door"),
    foldingDoor: t("Folding door"),
    accordionDoor: t("Accordion door"),
    pivotDoor: t("Pivot door"),
    glassSlider: t("Glass sliding door"),
    garageDoor: t("Garage door"),
    rollerDoor: t("Roller door"),
    gate: t("Gate"),
    window: t("Window"),
    slidingWindow: t("Sliding window"),
    awningWindow: t("Awning window"),
    hopperWindow: t("Hopper window"),
    tiltTurnWindow: t("Tilt and turn window"),
    hungWindow: t("Hung window"),
    louvreWindow: t("Louvre window"),
    fixedWindow: t("Fixed window"),
  };
}

/** The parts that open, by the names the engine has for them; a number after it stays. */
export function partName(t: I18n["t"], name: string): string {
  const names: Record<string, string> = {
    leaf: t("Leaf"),
    "active leaf": t("First leaf"),
    "second leaf": t("Second leaf"),
    pane: t("Pane"),
    sash: t("Sash"),
    "lower sash": t("Lower sash"),
    "upper sash": t("Upper sash"),
    blades: t("Blades"),
    door: t("Door"),
    "left door": t("Left door"),
    "right door": t("Right door"),
    drawer: t("Drawer"),
    "lower drawer": t("Lower drawer"),
    "upper drawer": t("Upper drawer"),
    "lower rack": t("Lower rack"),
    "upper rack": t("Upper rack"),
    lid: t("Lid"),
    seat: t("Seat"),
    curtain: t("Curtains"),
    blind: t("Blind"),
    light: t("Lamp"),
    television: t("Television"),
    screen: t("Screen"),
  };
  const [, word = name, number = ""] = /^(.*?)( \d+)?$/.exec(name) ?? [];
  return `${names[word] ?? word}${number}`;
}
