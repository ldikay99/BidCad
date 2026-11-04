import type { ColorInfo } from "@bidcad/engine-client";
import { ColorSwatchButton, type ColorSwatchButtonProps } from "@bidcad/ui-kit";
import { useI18n } from "../../../i18n/index.ts";
import { useColorPickerLabels } from "./colorLabels.ts";
import { fromColorValue, toColorValue, toResolvedValue } from "./colorValue.ts";
import { useRecentColors } from "./recentColors.ts";

export interface EngineColorSwatchProps
  extends Pick<
    ColorSwatchButtonProps,
    "size" | "className" | "tabIndex" | "open" | "onOpenChange" | "side" | "align" | "disabled"
  > {
  /** Accessible name without the colour (already translated), for example "Color of Walls". */
  label: string;
  value: ColorInfo;
  /** `#rrggbb` that ByLayer and ByBlock resolve to, as the engine reported it. */
  rgb?: string | null | undefined;
  /** Offer ByLayer and ByBlock (a layer's colour is always an index or a true colour). */
  allowByLayer?: boolean;
  allowByBlock?: boolean;
  /** The selection does not share one colour: the swatch says "Varies" and picking sets them all. */
  varies?: boolean;
  /**
   * The colour was chosen: run the engine command (one call, one undo step). The picker previews on its own
   * while the person drags, so nothing reaches the engine until this is called.
   */
  onApply: (color: ColorInfo) => void;
}

/**
 * The colour swatch of the workbench (R-39): a button that shows a colour and opens the colour picker, a
 * popover on wide screens and a bottom sheet on phones. Choosing a colour calls `onApply` once; Esc or a
 * tap outside drops the preview and applies nothing. Recent colours are shared by every swatch. The picker
 * mounts only while it is open, so a list of swatches costs one button each.
 */
export function EngineColorSwatch({
  label,
  value,
  rgb,
  allowByLayer = false,
  allowByBlock = false,
  varies = false,
  onApply,
  ...rest
}: EngineColorSwatchProps) {
  const { t } = useI18n();
  const labels = useColorPickerLabels();
  const recent = useRecentColors((state) => state.colors);
  const remember = useRecentColors((state) => state.remember);
  const resolved = toResolvedValue(rgb);
  return (
    <ColorSwatchButton
      {...rest}
      label={label}
      value={toColorValue(value)}
      {...(varies ? { valueText: t("Varies") } : {})}
      // The engine's own RGB is the truth: the swatch paints it, the picker's palette is an approximation.
      {...(resolved === undefined || varies ? {} : { resolvedColor: resolved, paintColor: resolved })}
      recent={recent}
      labels={labels}
      closeLabel={t("Close")}
      allowByLayer={allowByLayer}
      allowByBlock={allowByBlock}
      onCommit={(color) => {
        remember(color);
        onApply(fromColorValue(color));
      }}
    />
  );
}
