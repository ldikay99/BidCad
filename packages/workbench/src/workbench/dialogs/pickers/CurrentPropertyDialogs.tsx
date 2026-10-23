import type { ColorInfo, JsonValue } from "@bidcad/engine-client";
import { type EngineSession, useEngineSession, useEngineState } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { num } from "../common/json.ts";
import { Loaded } from "../common/Loaded.tsx";
import { useEngineLoad } from "../common/useEngineLoad.ts";
import { readVars } from "../common/vars.ts";
import { colorParam, hexFromRgb } from "./colors.ts";
import { lineweightParam } from "./lineweights.ts";
import { SelectColorDialog } from "./SelectColorDialog.tsx";
import { SelectLineweightDialog } from "./SelectLineweightDialog.tsx";

/** The colour new objects get, from CECOLOR (an ACI number, 256 ByLayer, 0 ByBlock) and CECOLOR_RGB. */
export function currentColorFromVars(vars: Readonly<Record<string, JsonValue | undefined>>): ColorInfo {
  const rgb = vars.CECOLOR_RGB;
  if (typeof rgb === "number" && rgb > 0 && rgb <= 0xffffff) {
    return { kind: "rgb", value: hexFromRgb((rgb >> 16) & 255, (rgb >> 8) & 255, rgb & 255) };
  }
  const aci = num(vars.CECOLOR, 256);
  if (aci === 0) return { kind: "byBlock" };
  if (aci >= 1 && aci <= 255) return { kind: "index", value: aci };
  return { kind: "byLayer" };
}

async function loadColor(session: EngineSession): Promise<ColorInfo> {
  return currentColorFromVars(await readVars(session, ["CECOLOR", "CECOLOR_RGB"]));
}

async function loadLineweight(session: EngineSession): Promise<number> {
  return Math.trunc(num((await readVars(session, ["CELWEIGHT"])).CELWEIGHT, -1));
}

/** Format > Color: the colour new objects get. OK sends the `color` command. */
export function CurrentColorDialog({ onClose }: { onClose: () => void }) {
  const { t } = useI18n();
  const session = useEngineSession();
  const { state } = useEngineLoad(loadColor);
  // ByLayer is the current layer's colour, exactly as the engine resolved it.
  const currentRgb = useEngineState((s) => s.layers.find((l) => l.current)?.rgb);
  return (
    <Loaded
      state={state}
      frame={{
        title: t("Select Color"),
        description: t("Choose an index color or a true color."),
        size: "lg",
        onClose,
      }}
    >
      {(color) => (
        <SelectColorDialog
          value={color}
          valueRgb={color.kind === "byLayer" ? currentRgb : undefined}
          allowByLayer
          allowByBlock
          onSelect={async (chosen) => {
            await session.runCommand("color", { color: colorParam(chosen) });
          }}
          onClose={onClose}
        />
      )}
    </Loaded>
  );
}

/** Format > Lineweight: the lineweight new objects get. OK sends the `lweight` command. */
export function CurrentLineweightDialog({ onClose }: { onClose: () => void }) {
  const { t } = useI18n();
  const session = useEngineSession();
  const { state } = useEngineLoad(loadLineweight);
  return (
    <Loaded
      state={state}
      frame={{ title: t("Lineweight"), description: t("Choose a lineweight."), size: "sm", onClose }}
    >
      {(code) => (
        <SelectLineweightDialog
          value={code}
          allowByLayer
          allowByBlock
          onSelect={async (chosen) => {
            await session.runCommand("lweight", { lineweight: lineweightParam(chosen) });
          }}
          onClose={onClose}
        />
      )}
    </Loaded>
  );
}
