import { IconButton, RadioGroup, RadioTile } from "@bidcad/ui-kit";
import { useStore } from "zustand";
import { useShallow } from "zustand/react/shallow";
import { useEngineSession } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { canTurn, isPaper, proportion } from "./renderFormats.ts";
import { renderPrefsOf } from "./renderPrefs.ts";
import { ShapeDrawing } from "./ShapeDrawing.tsx";
import { shapeDetail, shapeName, TILES, tileValue } from "./shapeLabels.ts";

/** The shape of the picture: ready-made ones drawn to scale, and a button that turns the chosen one round. */
export function ShapePicker() {
  const { t } = useI18n();
  const prefs = renderPrefsOf(useEngineSession());
  const { shape, turned, custom, view } = useStore(
    prefs,
    useShallow((s) => ({ shape: s.shape, turned: s.turned, custom: s.custom, view: s.view })),
  );
  const pick = (value: string) => {
    const tile = TILES.find((x) => x.value === value);
    if (tile === undefined) return;
    // Paper stays lying the way it was when only the sheet changes.
    prefs.getState().choose(tile.shape, isPaper(tile.shape) && isPaper(shape) ? turned : tile.turned);
  };
  const selected = tileValue(shape, turned);
  return (
    <div className="flex flex-col gap-1">
      <div className="flex items-center justify-between gap-2">
        <span className="text-xs font-semibold text-text-dim">{t("Shape")}</span>
        <IconButton
          icon="rotate"
          label={t("Turn the shape round")}
          disabled={!canTurn(shape)}
          onClick={() => prefs.getState().turn()}
        />
      </div>
      <RadioGroup
        aria-label={t("Shape")}
        value={selected}
        onValueChange={pick}
        className="grid grid-cols-4 gap-1"
      >
        {TILES.map((tile) => {
          const lying = tile.value === selected ? turned : tile.turned;
          const name = shapeName(t, tile.shape, lying);
          const detail = shapeDetail(t, tile.shape, lying);
          return (
            <RadioTile
              key={tile.value}
              value={tile.value}
              aria-label={`${name}, ${detail}`}
              className="h-auto w-full min-w-0 flex-col gap-0.5 px-0.5 py-1.5"
            >
              <ShapeDrawing
                shape={tile.shape}
                proportion={proportion({ shape: tile.shape, turned: lying, custom, view })}
              />
              <span className="max-w-full truncate text-xs">{name}</span>
              <span className="max-w-full truncate text-[0.6875rem] text-text-dim leading-tight">
                {detail}
              </span>
            </RadioTile>
          );
        })}
      </RadioGroup>
    </div>
  );
}
