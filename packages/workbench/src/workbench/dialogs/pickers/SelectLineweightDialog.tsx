import { Radio, RadioGroup } from "@bidcad/ui-kit";
import { useState } from "react";
import { useI18n } from "../../../i18n/index.ts";
import { useValueText } from "../../palettes/useValueText.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { lineweightCodes } from "./lineweights.ts";

export interface SelectLineweightDialogProps {
  /** The lineweight the list starts on (the engine's code). */
  value: number;
  allowByLayer?: boolean;
  allowByBlock?: boolean;
  onSelect: (code: number) => void | Promise<void>;
  onClose: () => void;
}

/** Lineweight: the standard weights in millimetres, with Default (and ByLayer and ByBlock where allowed). */
export function SelectLineweightDialog({
  value,
  allowByLayer = false,
  allowByBlock = false,
  onSelect,
  onClose,
}: SelectLineweightDialogProps) {
  const { t } = useI18n();
  const words = useValueText();
  const [code, setCode] = useState(value);
  const codes = lineweightCodes({ byLayer: allowByLayer, byBlock: allowByBlock });
  // A weight the standard list lacks (a drawing can hold any) stays selectable.
  const shown = codes.includes(code) ? codes : [...codes, code].sort((a, b) => a - b);
  return (
    <DialogFrame
      title={t("Lineweight")}
      description={t("Choose a lineweight.")}
      size="sm"
      bodyClassName="h-[320px] px-5 py-4"
      onClose={onClose}
      onApply={async () => {
        await onSelect(code);
      }}
      showApply={false}
    >
      <RadioGroup
        aria-label={t("Lineweights")}
        value={String(code)}
        onValueChange={(v) => setCode(Number(v))}
        className="gap-0.5"
      >
        {shown.map((c) => (
          <Radio key={c} value={String(c)}>
            {words.lineweight(c)}
          </Radio>
        ))}
      </RadioGroup>
    </DialogFrame>
  );
}
