import type { JsonValue } from "@bidcad/engine-client";
import {
  Field,
  FieldGroup,
  Input,
  Select,
  type SelectOption,
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
} from "@bidcad/ui-kit";
import { useId, useState } from "react";
import { type EngineSession, useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { num, str } from "../common/json.ts";
import { Loaded } from "../common/Loaded.tsx";
import { NumberInput } from "../common/NumberInput.tsx";
import { useEngineLoad } from "../common/useEngineLoad.ts";
import {
  Check,
  ChoiceField,
  ColorField,
  FlagField,
  LineweightField,
  NameField,
  NumField,
  TextField,
} from "./fields.tsx";
import {
  ARROWHEADS,
  allFields,
  arrowheadOf,
  changedFields,
  type DimFields,
  fieldsFromEngine,
  saveParams,
  type ToleranceMethod,
  toleranceFields,
  toleranceMethod,
} from "./model.ts";
import { useDimStyleLabels } from "./useDimStyleLabels.ts";

export interface DimStyleEditorProps {
  /** The style to edit, or the style a new one starts from. */
  base: string;
  /** Set when making a new style: its name is asked for. */
  newName?: string;
  /** Called after the style was saved. */
  onSaved: (name: string) => void;
  onClose: () => void;
}

interface Data {
  fields: DimFields;
  textStyles: readonly string[];
}

async function loadFields(session: EngineSession, base: string | undefined): Promise<Data> {
  const answer = await session.runCommand("dimstyle.list", { name: base ?? "Standard" });
  const tables = (await session.call("query.tables")).value;
  return { fields: fieldsFromEngine(answer), textStyles: tables.textStyles };
}

/**
 * The style editor (Modify or New): lines, symbols and arrows, text, fit, primary and alternate units
 * and tolerances. OK saves with one `dimstyle` command (every field for a new style, the changed ones for
 * an existing one); the style does not become current by being edited.
 */
export function DimStyleEditor(props: DimStyleEditorProps) {
  const { t } = useI18n();
  const title = props.newName === undefined ? t("Modify Dimension Style") : t("New Dimension Style");
  const description = t("Set the lines, arrows, text, units and tolerances of a dimension style.");
  const { state } = useEngineLoad(loadFields, props.base);
  return (
    <Loaded state={state} frame={{ title, description, size: "xl", onClose: props.onClose }}>
      {(data) => <EditorForm {...props} data={data} title={title} description={description} />}
    </Loaded>
  );
}

function EditorForm({
  base,
  newName,
  onSaved,
  onClose,
  data,
  title,
  description,
}: DimStyleEditorProps & { data: Data; title: string; description: string }) {
  const { t } = useI18n();
  const session = useEngineSession();
  const [fields, setFields] = useState<DimFields>(data.fields);
  const [name, setName] = useState(newName ?? base);
  const [method, setMethod] = useState<ToleranceMethod>(() => toleranceMethod(data.fields));
  const nameId = useId();
  const upperId = useId();
  const lowerId = useId();
  const labels = useDimStyleLabels();
  const set = (field: string, value: JsonValue) => setFields((f) => ({ ...f, [field]: value }));
  const patch = (values: Record<string, JsonValue>) => setFields((f) => ({ ...f, ...values }));
  const props = { fields, set };
  const isNew = newName !== undefined;
  const changed = changedFields(data.fields, fields);
  const nameBad = isNew && name.trim() === "";

  const apply = async () => {
    const target = isNew ? name.trim() : base;
    await session.runCommand("dimstyle", saveParams(target, isNew ? allFields(fields) : changed));
    await session.refreshTables();
    onSaved(target);
  };

  const arrowOptions: SelectOption[] = ARROWHEADS.map((a) => ({
    value: a.value,
    label: labels.arrowheads[a.id] ?? a.id,
  }));
  const textStyleOptions: SelectOption[] = (
    data.textStyles.includes(str(fields.textStyle))
      ? data.textStyles
      : [...data.textStyles, str(fields.textStyle)]
  ).map((n) => ({ value: n, label: n }));
  const zin = num(fields.zeroSuppression, 0);

  return (
    <DialogFrame
      title={title}
      description={description}
      size="xl"
      bodyClassName="h-[460px] max-h-[75vh] px-5 py-4"
      onClose={onClose}
      onApply={apply}
      showApply={false}
      unchanged={!isNew && Object.keys(changed).length === 0}
      disabled={nameBad}
    >
      <div className="flex min-h-0 flex-1 flex-col gap-3">
        {isNew ? (
          <Field label={t("New style name")} htmlFor={nameId}>
            <Input
              id={nameId}
              value={name}
              aria-invalid={nameBad ? true : undefined}
              onChange={(event) => setName(event.target.value)}
            />
          </Field>
        ) : null}
        <Tabs defaultValue="lines" className="flex min-h-0 flex-1 flex-col">
          <TabsList aria-label={t("Dimension style sections")} className="border-b border-panel-border">
            <TabsTrigger value="lines">{t("Lines")}</TabsTrigger>
            <TabsTrigger value="symbols">{t("Symbols and Arrows")}</TabsTrigger>
            <TabsTrigger value="text">{t("Text")}</TabsTrigger>
            <TabsTrigger value="fit">{t("Fit")}</TabsTrigger>
            <TabsTrigger value="primary">{t("Primary Units")}</TabsTrigger>
            <TabsTrigger value="alternate">{t("Alternate Units")}</TabsTrigger>
            <TabsTrigger value="tolerances">{t("Tolerances")}</TabsTrigger>
          </TabsList>
          <div className="min-h-0 flex-1 overflow-auto pt-3">
            <TabsContent value="lines" className="grid grid-cols-2 gap-3">
              <FieldGroup legend={t("Dimension lines")}>
                <ColorField {...props} label={t("Color")} field="dimLineColor" />
                <LineweightField {...props} label={t("Lineweight")} field="dimLineweight" />
                <NumField {...props} label={t("Extend beyond ticks")} field="dimLineExtend" min={0} />
                <NumField {...props} label={t("Baseline spacing")} field="baselineSpacing" min={0} />
                <FlagField {...props} label={t("Suppress first dimension line")} field="suppressDim1" />
                <FlagField {...props} label={t("Suppress second dimension line")} field="suppressDim2" />
              </FieldGroup>
              <FieldGroup legend={t("Extension lines")}>
                <ColorField {...props} label={t("Color")} field="extLineColor" />
                <LineweightField {...props} label={t("Lineweight")} field="extLineweight" />
                <NumField {...props} label={t("Extend beyond dimension lines")} field="extExtend" min={0} />
                <NumField {...props} label={t("Offset from origin")} field="extOffset" />
                <FlagField {...props} label={t("Suppress first extension line")} field="suppressExt1" />
                <FlagField {...props} label={t("Suppress second extension line")} field="suppressExt2" />
                <FlagField {...props} label={t("Fixed length extension lines")} field="fixedExt" />
                <NumField {...props} label={t("Length")} field="fixedExtLength" min={0} />
              </FieldGroup>
            </TabsContent>
            <TabsContent value="symbols" className="grid grid-cols-2 gap-3">
              <FieldGroup legend={t("Arrowheads")}>
                <NameField
                  {...props}
                  label={t("First")}
                  field="arrowBlock1"
                  options={arrowOptions}
                  value={arrowheadOf(fields, "arrowBlock1")}
                />
                <NameField
                  {...props}
                  label={t("Second")}
                  field="arrowBlock2"
                  options={arrowOptions}
                  value={arrowheadOf(fields, "arrowBlock2")}
                />
                <NameField
                  {...props}
                  label={t("Leader")}
                  field="leaderArrowBlock"
                  options={arrowOptions}
                  value={
                    str(fields.leaderArrowBlock) === ""
                      ? "_CLOSEDFILLED"
                      : str(fields.leaderArrowBlock).toUpperCase()
                  }
                />
                <NumField {...props} label={t("Arrow size")} field="arrowSize" min={0} />
              </FieldGroup>
              <div className="flex flex-col gap-3">
                <FieldGroup legend={t("Center marks")}>
                  <NumField {...props} label={t("Size (negative: center lines)")} field="centerMark" />
                </FieldGroup>
                <FieldGroup legend={t("Arc length symbol")}>
                  <ChoiceField
                    {...props}
                    label={t("Placement")}
                    field="arcSymbol"
                    options={labels.arcSymbol}
                  />
                </FieldGroup>
                <FieldGroup legend={t("Radius dimension jog")}>
                  <NumField {...props} label={t("Jog angle")} field="jogAngle" min={5} max={90} />
                </FieldGroup>
              </div>
            </TabsContent>
            <TabsContent value="text" className="grid grid-cols-2 gap-3">
              <FieldGroup legend={t("Text appearance")}>
                <NameField {...props} label={t("Text style")} field="textStyle" options={textStyleOptions} />
                <ColorField {...props} label={t("Text color")} field="textColor" />
                <NumField {...props} label={t("Text height")} field="textHeight" min={Number.MIN_VALUE} />
              </FieldGroup>
              <FieldGroup legend={t("Text placement")}>
                <ChoiceField
                  {...props}
                  label={t("Vertical")}
                  field="textAbove"
                  options={labels.textVertical}
                />
                <ChoiceField
                  {...props}
                  label={t("Horizontal")}
                  field="textJust"
                  options={labels.textHorizontal}
                />
                <NumField {...props} label={t("Vertical offset")} field="textVerticalPos" />
                <NumField {...props} label={t("Offset from dimension line")} field="textGap" />
              </FieldGroup>
              <FieldGroup legend={t("Text alignment")}>
                <FlagField
                  {...props}
                  label={t("Horizontal text inside extension lines")}
                  field="textInsideHorizontal"
                />
                <FlagField
                  {...props}
                  label={t("Horizontal text outside extension lines")}
                  field="textOutsideHorizontal"
                />
              </FieldGroup>
            </TabsContent>
            <TabsContent value="fit" className="grid grid-cols-2 gap-3">
              <FieldGroup legend={t("Fit options")}>
                <ChoiceField
                  {...props}
                  label={t("When space is short, move")}
                  field="fit"
                  options={labels.fit}
                  fallback={3}
                />
                <FlagField
                  {...props}
                  label={t("Always keep text between extension lines")}
                  field="textInside"
                />
                <FlagField
                  {...props}
                  label={t("Suppress arrows if they do not fit")}
                  field="suppressOutsideArrows"
                />
                <FlagField
                  {...props}
                  label={t("Draw dimension line between extension lines")}
                  field="forceLineInside"
                />
              </FieldGroup>
              <div className="flex flex-col gap-3">
                <FieldGroup legend={t("Text placement")}>
                  <ChoiceField
                    {...props}
                    label={t("When text is not at the default position")}
                    field="textMove"
                    options={labels.textMove}
                  />
                </FieldGroup>
                <FieldGroup legend={t("Scale")}>
                  <NumField {...props} label={t("Overall scale")} field="scale" min={0} />
                </FieldGroup>
              </div>
            </TabsContent>
            <TabsContent value="primary" className="grid grid-cols-2 gap-3">
              <FieldGroup legend={t("Linear dimensions")}>
                <ChoiceField
                  {...props}
                  label={t("Unit format")}
                  field="linearUnit"
                  options={labels.linearUnit}
                  fallback={2}
                />
                <ChoiceField
                  {...props}
                  label={t("Precision")}
                  field="decimals"
                  options={labels.precision}
                  fallback={4}
                />
                <TextField {...props} label={t("Decimal separator")} field="decimalSeparator" />
                <NumField {...props} label={t("Round off")} field="round" min={0} />
                <TextField {...props} label={t("Prefix or suffix")} field="post" />
                <NumField
                  {...props}
                  label={t("Measurement scale")}
                  field="linearFactor"
                  min={Number.MIN_VALUE}
                />
                <div className="flex gap-4">
                  <Suppress
                    label={t("Leading zeros")}
                    bit={4}
                    value={zin}
                    onChange={(v) => set("zeroSuppression", v)}
                  />
                  <Suppress
                    label={t("Trailing zeros")}
                    bit={8}
                    value={zin}
                    onChange={(v) => set("zeroSuppression", v)}
                  />
                </div>
              </FieldGroup>
              <FieldGroup legend={t("Angular dimensions")}>
                <ChoiceField
                  {...props}
                  label={t("Units format")}
                  field="angularUnit"
                  options={labels.angularUnit}
                />
                <ChoiceField
                  {...props}
                  label={t("Precision")}
                  field="angularDecimals"
                  options={labels.precision}
                />
              </FieldGroup>
            </TabsContent>
            <TabsContent value="alternate" className="grid grid-cols-2 gap-3">
              <FieldGroup legend={t("Alternate units")}>
                <FlagField {...props} label={t("Display alternate units")} field="alt" />
                <ChoiceField
                  {...props}
                  label={t("Unit format")}
                  field="altUnit"
                  options={labels.linearUnit}
                  fallback={2}
                />
                <ChoiceField
                  {...props}
                  label={t("Precision")}
                  field="altDecimals"
                  options={labels.precision}
                  fallback={2}
                />
                <NumField
                  {...props}
                  label={t("Multiplier for alternate units")}
                  field="altFactor"
                  min={Number.MIN_VALUE}
                />
                <NumField {...props} label={t("Round distances to")} field="altRound" min={0} />
                <TextField {...props} label={t("Prefix or suffix")} field="altPost" />
              </FieldGroup>
            </TabsContent>
            <TabsContent value="tolerances" className="grid grid-cols-2 gap-3">
              <FieldGroup legend={t("Tolerance format")}>
                <MethodField
                  value={method}
                  options={labels.toleranceMethod}
                  label={t("Method")}
                  onChange={(next) => {
                    setMethod(next);
                    patch(toleranceFields(next, fields));
                  }}
                />
                {/* A symmetrical tolerance is one value: the upper one sets both sides. */}
                <Field label={t("Upper value")} htmlFor={upperId}>
                  <NumberInput
                    id={upperId}
                    value={num(fields.tolPlus, 0)}
                    onValueChange={(value) =>
                      patch(
                        method === "symmetrical" ? { tolPlus: value, tolMinus: value } : { tolPlus: value },
                      )
                    }
                  />
                </Field>
                <Field label={t("Lower value")} htmlFor={lowerId}>
                  <NumberInput
                    id={lowerId}
                    value={num(fields.tolMinus, 0)}
                    disabled={method === "symmetrical"}
                    onValueChange={(value) => patch({ tolMinus: value })}
                  />
                </Field>
                <ChoiceField
                  {...props}
                  label={t("Precision")}
                  field="tolDecimals"
                  options={labels.precision}
                  fallback={4}
                />
                <NumField
                  {...props}
                  label={t("Scaling for height")}
                  field="tolScale"
                  min={Number.MIN_VALUE}
                />
                <ChoiceField
                  {...props}
                  label={t("Vertical position")}
                  field="tolJust"
                  options={labels.toleranceJustify}
                  fallback={1}
                />
              </FieldGroup>
            </TabsContent>
          </div>
        </Tabs>
      </div>
    </DialogFrame>
  );
}

function MethodField({
  value,
  options,
  label,
  onChange,
}: {
  value: ToleranceMethod;
  options: readonly SelectOption[];
  label: string;
  onChange: (method: ToleranceMethod) => void;
}) {
  const id = useId();
  return (
    <Field label={label} htmlFor={id}>
      <Select
        id={id}
        value={value}
        options={options}
        onValueChange={(next) => {
          if (next === "none" || next === "symmetrical" || next === "deviation" || next === "limits")
            onChange(next);
        }}
      />
    </Field>
  );
}

/** One bit of DIMZIN as a check box (the other bits stay as they are). */
function Suppress({
  label,
  bit,
  value,
  onChange,
}: {
  label: string;
  bit: number;
  value: number;
  onChange: (value: number) => void;
}) {
  return (
    <Check
      label={label}
      checked={(value & bit) !== 0}
      onChange={(on) => onChange(on ? value | bit : value & ~bit)}
    />
  );
}
