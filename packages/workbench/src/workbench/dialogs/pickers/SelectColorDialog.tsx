import type { ColorInfo } from "@bidcad/engine-client";
import { ColorPicker } from "@bidcad/ui-kit";
import { useRef } from "react";
import { useI18n } from "../../../i18n/index.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { useColorPickerLabels } from "./colorLabels.ts";
import { fromColorValue, toColorValue, toResolvedValue } from "./colorValue.ts";
import { useRecentColors } from "./recentColors.ts";

export interface SelectColorDialogProps {
  /** The colour the dialog starts on. */
  value: ColorInfo;
  /**
   * The colour the dialog starts on as the engine resolved it (`#rrggbb`): the preview shows it exactly
   * while ByLayer or ByBlock stays chosen.
   */
  valueRgb?: string | undefined;
  /** ByLayer and ByBlock are offered (a layer's colour is always an index or a true colour). */
  allowByLayer?: boolean;
  allowByBlock?: boolean;
  /** Called with the chosen colour on OK; a refusal (a rejected promise) keeps the dialog open. */
  onSelect: (color: ColorInfo) => void | Promise<void>;
  onClose: () => void;
}

/**
 * Select Color: the same colour picker as every colour swatch (index palette, true colour, ByLayer and
 * ByBlock, recent colours), shown inline with OK and Cancel. OK sends the chosen colour once.
 */
export function SelectColorDialog({
  value,
  valueRgb,
  allowByLayer = false,
  allowByBlock = false,
  onSelect,
  onClose,
}: SelectColorDialogProps) {
  const { t } = useI18n();
  const labels = useColorPickerLabels();
  const recent = useRecentColors((state) => state.colors);
  const remember = useRecentColors((state) => state.remember);
  const resolved = toResolvedValue(valueRgb);
  // The colour the picker shows now: a pick or an edit, not yet applied. A ref, because OK may follow the
  // edit in the same event (Enter in a field) before a re-render.
  const chosen = useRef<ColorInfo>(value);
  return (
    <DialogFrame
      title={t("Select Color")}
      description={t("Choose an index color or a true color.")}
      size="md"
      onClose={onClose}
      onApply={async () => {
        await onSelect(chosen.current);
        if (chosen.current.kind !== "byLayer" && chosen.current.kind !== "byBlock") {
          remember(toColorValue(chosen.current));
        }
      }}
      showApply={false}
    >
      <ColorPicker
        value={toColorValue(value)}
        {...(resolved === undefined ? {} : { resolvedColor: resolved })}
        recent={recent}
        labels={labels}
        allowByLayer={allowByLayer}
        allowByBlock={allowByBlock}
        onChange={(next) => {
          chosen.current = fromColorValue(next);
        }}
      />
    </DialogFrame>
  );
}
