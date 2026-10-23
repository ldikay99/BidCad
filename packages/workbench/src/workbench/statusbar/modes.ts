import type { DraftingSettings, JsonValue } from "@bidcad/engine-client";

/** The status bar's drafting modes (their names are not translated). */
export type ModeName = "SNAP" | "GRID" | "ORTHO" | "POLAR" | "OSNAP" | "OTRACK" | "DYN" | "LWT" | "QP";

/** OSMODE bit that turns running object snaps off while keeping the chosen modes. */
export const OSNAP_OFF = 16384;

export interface ModeSpec {
  mode: ModeName;
  /** Function key, when the mode has one. */
  key: string | null;
  isOn(d: DraftingSettings): boolean;
  /** The `settings.set` values that flip the mode. */
  toggle(d: DraftingSettings): Record<string, JsonValue>;
}

export const MODES: readonly ModeSpec[] = [
  { mode: "SNAP", key: "F9", isOn: (d) => d.snapmode, toggle: (d) => ({ snapmode: !d.snapmode }) },
  { mode: "GRID", key: "F7", isOn: (d) => d.gridmode, toggle: (d) => ({ gridmode: !d.gridmode }) },
  { mode: "ORTHO", key: "F8", isOn: (d) => d.orthomode, toggle: (d) => ({ orthomode: !d.orthomode }) },
  { mode: "POLAR", key: "F10", isOn: (d) => d.polarmode, toggle: (d) => ({ polarmode: !d.polarmode }) },
  {
    mode: "OSNAP",
    key: "F3",
    isOn: (d) => (d.osmode & OSNAP_OFF) === 0,
    toggle: (d) => ({ osmode: d.osmode ^ OSNAP_OFF }),
  },
  { mode: "OTRACK", key: "F11", isOn: (d) => d.otrack, toggle: (d) => ({ otrack: !d.otrack }) },
  { mode: "DYN", key: "F12", isOn: (d) => d.dynmode, toggle: (d) => ({ dynmode: !d.dynmode }) },
  { mode: "LWT", key: null, isOn: (d) => d.lwdisplay, toggle: (d) => ({ lwdisplay: !d.lwdisplay }) },
  { mode: "QP", key: null, isOn: (d) => d.qpmode, toggle: (d) => ({ qpmode: !d.qpmode }) },
];

export function modeSpec(mode: ModeName): ModeSpec {
  const spec = MODES.find((m) => m.mode === mode);
  if (spec === undefined) throw new Error(`unknown mode ${mode}`);
  return spec;
}
