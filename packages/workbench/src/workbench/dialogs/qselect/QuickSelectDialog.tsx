import { Checkbox, Field, FieldGroup, Input, Radio, RadioGroup, Select } from "@bidcad/ui-kit";
import { useId, useState } from "react";
import { type EngineSession, useEngineSession, useEngineState } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { asObject, num } from "../common/json.ts";
import { Loaded } from "../common/Loaded.tsx";
import { useEngineLoad } from "../common/useEngineLoad.ts";
import {
  type ApplyTo,
  DEFAULT_QUICK_SELECT,
  infoFromEngine,
  infoParams,
  isComplete,
  OPERATORS,
  type Operator,
  type QuickSelectInfo,
  type QuickSelectSettings,
  quickSelectParams,
} from "./model.ts";

/** The value of the "any type / any property" entries of the lists (the select primitive has no empty value). */
const ANY = "*any";

async function loadInfo(session: EngineSession): Promise<QuickSelectInfo> {
  return infoFromEngine(await session.runCommand("qselect.info", infoParams("drawing", "")));
}

/**
 * Quick Select: the objects of the drawing (or of the selection) of one type whose property matches a
 * value become the selection (or, excluded, everything else does). OK sends QSELECT.
 */
export function QuickSelectDialog({ onClose }: { onClose: () => void }) {
  const { t } = useI18n();
  const { state } = useEngineLoad(loadInfo);
  return (
    <Loaded
      state={state}
      frame={{
        title: t("Quick Select"),
        description: t("Select the objects of a type that have a property value."),
        size: "md",
        onClose,
      }}
    >
      {(info) => <QuickSelectForm initial={info} onClose={onClose} />}
    </Loaded>
  );
}

function QuickSelectForm({ initial, onClose }: { initial: QuickSelectInfo; onClose: () => void }) {
  const { t, tp } = useI18n();
  const session = useEngineSession();
  const selectionCount = useEngineState((s) => s.selection.length);
  const [info, setInfo] = useState(initial);
  const [settings, setSettings] = useState<QuickSelectSettings>(DEFAULT_QUICK_SELECT);
  const [notice, setNotice] = useState<string | null>(null);
  const ids = { scope: useId(), type: useId(), property: useId(), operator: useId(), value: useId() };
  const edit = (patch: Partial<QuickSelectSettings>) => setSettings((s) => ({ ...s, ...patch }));

  /** The lists follow what is chosen to search in (the drawing or the selection) and the type. */
  const refresh = async (applyTo: ApplyTo, type: string) => {
    const next = infoFromEngine(await session.runCommand("qselect.info", infoParams(applyTo, type)));
    setInfo(next);
    return next;
  };
  const chooseScope = (applyTo: ApplyTo) => {
    edit({ applyTo, type: "", property: "" });
    void refresh(applyTo, "").catch(() => undefined);
  };
  const chooseType = (type: string) => {
    edit({ type, property: "" });
    void refresh(settings.applyTo, type).catch(() => undefined);
  };

  const apply = async () => {
    const result = asObject(await session.runCommand("qselect", quickSelectParams(settings)));
    setNotice(tp("{n} object selected|{n} objects selected", num(result.selected, 0)));
  };

  const propertyLabel = propertyText(t);
  const operatorLabel: Record<Operator, string> = {
    "=": t("Equals"),
    "!=": t("Not equal to"),
    ">": t("Greater than"),
    "<": t("Less than"),
    "*": t("Wildcard match"),
  };

  return (
    <DialogFrame
      title={t("Quick Select")}
      description={t("Select the objects of a type that have a property value.")}
      size="md"
      onClose={onClose}
      onApply={apply}
      disabled={!isComplete(settings)}
    >
      <Field label={t("Apply to")} htmlFor={ids.scope}>
        <Select
          id={ids.scope}
          value={settings.applyTo}
          onValueChange={(v) => chooseScope(v === "selection" ? "selection" : "drawing")}
          options={[
            { value: "drawing", label: t("Entire drawing") },
            { value: "selection", label: t("Current selection"), disabled: selectionCount === 0 },
          ]}
        />
      </Field>
      <FieldGroup legend={t("Filter")}>
        <Field label={t("Object type")} htmlFor={ids.type}>
          <Select
            id={ids.type}
            value={settings.type === "" ? ANY : settings.type}
            onValueChange={(v) => chooseType(v === ANY ? "" : v)}
            options={[
              { value: ANY, label: t("Multiple") },
              ...info.types.map((x) => ({ value: x.type, label: `${x.type} (${x.count})` })),
            ]}
          />
        </Field>
        <Field label={t("Properties")} htmlFor={ids.property}>
          <Select
            id={ids.property}
            value={settings.property === "" ? ANY : settings.property}
            onValueChange={(v) => edit({ property: v === ANY ? "" : v })}
            options={[
              { value: ANY, label: t("No filter") },
              ...info.properties.map((p) => ({ value: p, label: propertyLabel(p) })),
            ]}
          />
        </Field>
        <Field label={t("Operator")} htmlFor={ids.operator}>
          <Select
            id={ids.operator}
            value={settings.operator}
            disabled={settings.property === ""}
            onValueChange={(v) => edit({ operator: OPERATORS.find((o) => o === v) ?? "=" })}
            options={OPERATORS.map((o) => ({ value: o, label: operatorLabel[o] }))}
          />
        </Field>
        <Field label={t("Value")} htmlFor={ids.value}>
          <Input
            id={ids.value}
            value={settings.value}
            disabled={settings.property === ""}
            aria-invalid={settings.property !== "" && !isComplete(settings) ? true : undefined}
            onChange={(event) => edit({ value: event.target.value })}
          />
        </Field>
      </FieldGroup>
      <FieldGroup legend={t("How to apply")}>
        <RadioGroup
          aria-label={t("How to apply")}
          value={settings.mode}
          onValueChange={(v) => edit({ mode: v === "exclude" ? "exclude" : "include" })}
        >
          <Radio value="include">{t("Include in new selection set")}</Radio>
          <Radio value="exclude">{t("Exclude from new selection set")}</Radio>
        </RadioGroup>
        <Checkbox
          checked={settings.append && settings.mode === "include"}
          disabled={settings.mode === "exclude"}
          onCheckedChange={(c) => edit({ append: c === true })}
        >
          {t("Append to current selection set")}
        </Checkbox>
      </FieldGroup>
      {notice === null ? null : (
        <p role="status" className="text-ui text-text-dim">
          {notice}
        </p>
      )}
    </DialogFrame>
  );
}

/** The usual properties by their names in the engine; others are shown as the engine names them. */
function propertyText(t: ReturnType<typeof useI18n>["t"]): (name: string) => string {
  const known: Record<string, string> = {
    type: t("Type"),
    layer: t("Layer"),
    color: t("Color"),
    linetype: t("Linetype"),
    lineweight: t("Lineweight"),
    ltscale: t("Linetype scale"),
    transparency: t("Transparency"),
    visible: t("Visible"),
    radius: t("Radius"),
    diameter: t("Diameter"),
    length: t("Length"),
    angle: t("Angle"),
    area: t("Area"),
    height: t("Height"),
    rotation: t("Rotation"),
  };
  return (name) => (Object.hasOwn(known, name) ? (known[name] ?? name) : name);
}
