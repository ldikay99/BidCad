import {
  Button,
  Checkbox,
  Field,
  FieldGroup,
  Input,
  Radio,
  RadioGroup,
  Select,
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
} from "@bidcad/ui-kit";
import { useId, useState } from "react";
import { type EngineSession, useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { ALL_SNAP_BITS, SNAP_MODES, useSnapModeLabels } from "../../snap/modes.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { asObject, num } from "../common/json.ts";
import { Loaded } from "../common/Loaded.tsx";
import { NumberInput } from "../common/NumberInput.tsx";
import { useEngineLoad } from "../common/useEngineLoad.ts";
import {
  type DraftingValues,
  draftingChanged,
  draftingFromProfile,
  draftingParams,
  POLAR_INCREMENTS,
  validAngleList,
} from "./model.ts";

interface DraftingData {
  values: DraftingValues;
  raw: { autosnap: number; polarMode: number };
}

async function loadDrafting(session: EngineSession): Promise<DraftingData> {
  const profile = await session.runCommand("options", null);
  const p = asObject(profile);
  return {
    values: draftingFromProfile(profile),
    raw: { autosnap: num(p.AUTOSNAP, 37), polarMode: num(p.POLARMODE, 0) },
  };
}

/**
 * Drafting Settings: snap and grid, polar tracking, object snap and dynamic input. The values come from
 * the engine's profile; OK sends only what changed, in one `options` call.
 */
export function DraftingSettingsDialog({ onClose, tab }: { onClose: () => void; tab?: string | undefined }) {
  const { t } = useI18n();
  const { state } = useEngineLoad(loadDrafting);
  return (
    <Loaded
      state={state}
      frame={{
        title: t("Drafting Settings"),
        description: t("Set snap, grid, polar tracking, object snap and dynamic input."),
        size: "lg",
        onClose,
      }}
    >
      {(data) => <DraftingForm data={data} onClose={onClose} tab={tab} />}
    </Loaded>
  );
}

function DraftingForm({
  data,
  onClose,
  tab,
}: {
  data: DraftingData;
  onClose: () => void;
  tab?: string | undefined;
}) {
  const { t } = useI18n();
  const session = useEngineSession();
  const [values, setValues] = useState(data.values);
  const set = (patch: Partial<DraftingValues>) => setValues((v) => ({ ...v, ...patch }));
  const listValid = !values.additionalAngles || validAngleList(values.additionalList);

  const apply = async () => {
    const params = draftingParams(data.values, values, data.raw);
    if (Object.keys(params).length === 0) return;
    await session.runCommand("options", params);
    await session.refreshSettings();
  };

  return (
    <DialogFrame
      title={t("Drafting Settings")}
      description={t("Set snap, grid, polar tracking, object snap and dynamic input.")}
      size="lg"
      bodyClassName="h-[400px] max-h-[70vh] px-5 py-4"
      onClose={onClose}
      onApply={apply}
      unchanged={!draftingChanged(data.values, values)}
      disabled={!listValid}
    >
      <Tabs defaultValue={tab ?? "snap"} className="flex min-h-0 flex-col">
        <TabsList aria-label={t("Drafting settings sections")} className="border-b border-panel-border">
          <TabsTrigger value="snap">{t("Snap and Grid")}</TabsTrigger>
          <TabsTrigger value="polar">{t("Polar Tracking")}</TabsTrigger>
          <TabsTrigger value="osnap">{t("Object Snap")}</TabsTrigger>
          <TabsTrigger value="dynamic">{t("Dynamic Input")}</TabsTrigger>
        </TabsList>
        <TabsContent value="snap" className="pt-3">
          <SnapGridTab values={values} set={set} />
        </TabsContent>
        <TabsContent value="polar" className="pt-3">
          <PolarTab values={values} set={set} listValid={listValid} />
        </TabsContent>
        <TabsContent value="osnap" className="pt-3">
          <ObjectSnapTab values={values} set={set} />
        </TabsContent>
        <TabsContent value="dynamic" className="pt-3">
          <DynamicTab values={values} set={set} />
        </TabsContent>
      </Tabs>
    </DialogFrame>
  );
}

interface TabProps {
  values: DraftingValues;
  set: (patch: Partial<DraftingValues>) => void;
}

function SnapGridTab({ values, set }: TabProps) {
  const { t } = useI18n();
  const ids = { snapX: useId(), snapY: useId(), gridX: useId(), gridY: useId(), major: useId() };
  return (
    <div className="grid grid-cols-2 gap-3">
      <FieldGroup legend={t("Snap")}>
        <Checkbox checked={values.snapOn} onCheckedChange={(c) => set({ snapOn: c === true })}>
          {t("Snap on (F9)")}
        </Checkbox>
        <Field label={t("Snap spacing X")} htmlFor={ids.snapX}>
          <NumberInput
            id={ids.snapX}
            value={values.snapX}
            min={Number.MIN_VALUE}
            onValueChange={(snapX) => set({ snapX })}
          />
        </Field>
        <Field label={t("Snap spacing Y")} htmlFor={ids.snapY}>
          <NumberInput
            id={ids.snapY}
            value={values.snapY}
            min={Number.MIN_VALUE}
            onValueChange={(snapY) => set({ snapY })}
          />
        </Field>
      </FieldGroup>
      <FieldGroup legend={t("Grid")}>
        <Checkbox checked={values.gridOn} onCheckedChange={(c) => set({ gridOn: c === true })}>
          {t("Grid on (F7)")}
        </Checkbox>
        <Field label={t("Grid spacing X")} htmlFor={ids.gridX}>
          <NumberInput
            id={ids.gridX}
            value={values.gridX}
            min={0}
            onValueChange={(gridX) => set({ gridX })}
          />
        </Field>
        <Field label={t("Grid spacing Y")} htmlFor={ids.gridY}>
          <NumberInput
            id={ids.gridY}
            value={values.gridY}
            min={0}
            onValueChange={(gridY) => set({ gridY })}
          />
        </Field>
        <Field label={t("Major line every")} htmlFor={ids.major}>
          <NumberInput
            id={ids.major}
            value={values.gridMajor}
            integer
            min={1}
            max={100}
            onValueChange={(gridMajor) => set({ gridMajor })}
          />
        </Field>
      </FieldGroup>
    </div>
  );
}

function PolarTab({ values, set, listValid }: TabProps & { listValid: boolean }) {
  const { t } = useI18n();
  const ids = { angle: useId(), list: useId() };
  const increments = POLAR_INCREMENTS.includes(values.polarAngle)
    ? POLAR_INCREMENTS
    : [...POLAR_INCREMENTS, values.polarAngle].sort((a, b) => b - a);
  return (
    <div className="grid grid-cols-2 gap-3">
      <FieldGroup legend={t("Polar angle settings")}>
        <Checkbox checked={values.polarOn} onCheckedChange={(c) => set({ polarOn: c === true })}>
          {t("Polar tracking on (F10)")}
        </Checkbox>
        <Field label={t("Increment angle")} htmlFor={ids.angle}>
          <Select
            id={ids.angle}
            value={String(values.polarAngle)}
            onValueChange={(v) => set({ polarAngle: Number(v) })}
            options={increments.map((a) => ({ value: String(a), label: String(a) }))}
          />
        </Field>
        <Checkbox
          checked={values.additionalAngles}
          onCheckedChange={(c) => set({ additionalAngles: c === true })}
        >
          {t("Additional angles")}
        </Checkbox>
        <Field label={t("Angles (degrees, separated by ;)")} htmlFor={ids.list}>
          <Input
            id={ids.list}
            value={values.additionalList}
            disabled={!values.additionalAngles}
            aria-invalid={listValid ? undefined : true}
            onChange={(event) => set({ additionalList: event.target.value })}
          />
        </Field>
      </FieldGroup>
      <div className="flex flex-col gap-3">
        <FieldGroup legend={t("Polar angle measurement")}>
          <RadioGroup
            aria-label={t("Polar angle measurement")}
            value={values.polarRelative ? "relative" : "absolute"}
            onValueChange={(v) => set({ polarRelative: v === "relative" })}
          >
            <Radio value="absolute">{t("Absolute")}</Radio>
            <Radio value="relative">{t("Relative to last segment")}</Radio>
          </RadioGroup>
        </FieldGroup>
        <FieldGroup legend={t("Object snap tracking settings")}>
          <RadioGroup
            aria-label={t("Object snap tracking settings")}
            value={values.trackAllPolar ? "all" : "ortho"}
            onValueChange={(v) => set({ trackAllPolar: v === "all" })}
          >
            <Radio value="ortho">{t("Track orthogonally only")}</Radio>
            <Radio value="all">{t("Track using all polar angle settings")}</Radio>
          </RadioGroup>
        </FieldGroup>
        <FieldGroup legend={t("Acquire tracking points")}>
          <RadioGroup
            aria-label={t("Acquire tracking points")}
            value={values.shiftAcquire ? "shift" : "auto"}
            onValueChange={(v) => set({ shiftAcquire: v === "shift" })}
          >
            <Radio value="auto">{t("Automatically")}</Radio>
            <Radio value="shift">{t("Press Shift to acquire")}</Radio>
          </RadioGroup>
        </FieldGroup>
      </div>
    </div>
  );
}

function ObjectSnapTab({ values, set }: TabProps) {
  const { t } = useI18n();
  const labels = useSnapModeLabels();
  const toggle = (bit: number, on: boolean) =>
    set({ osnapModes: on ? values.osnapModes | bit : values.osnapModes & ~bit });
  return (
    <div className="flex flex-col gap-3">
      <div className="flex gap-6">
        <Checkbox checked={values.osnapOn} onCheckedChange={(c) => set({ osnapOn: c === true })}>
          {t("Object snap on (F3)")}
        </Checkbox>
        <Checkbox checked={values.trackOn} onCheckedChange={(c) => set({ trackOn: c === true })}>
          {t("Object snap tracking on (F11)")}
        </Checkbox>
      </div>
      <FieldGroup legend={t("Object snap modes")}>
        <div className="grid grid-cols-2 gap-x-6 gap-y-1">
          {SNAP_MODES.map((mode) => (
            <Checkbox
              key={mode.id}
              checked={(values.osnapModes & mode.bit) !== 0}
              onCheckedChange={(c) => toggle(mode.bit, c === true)}
            >
              {labels[mode.id] ?? mode.id}
            </Checkbox>
          ))}
        </div>
        <div className="mt-1 flex gap-2">
          <Button onClick={() => set({ osnapModes: ALL_SNAP_BITS })}>{t("Select All")}</Button>
          <Button onClick={() => set({ osnapModes: 0 })}>{t("Clear All")}</Button>
        </div>
      </FieldGroup>
      <Checkbox checked={values.osnapHatch} onCheckedChange={(c) => set({ osnapHatch: c === true })}>
        {t("Snap to hatch objects")}
      </Checkbox>
    </div>
  );
}

const GRIP_DIMENSIONS: readonly {
  bit: number;
  label: "result" | "length" | "absolute" | "angle" | "radius";
}[] = [
  { bit: 1, label: "result" },
  { bit: 2, label: "length" },
  { bit: 4, label: "absolute" },
  { bit: 8, label: "angle" },
  { bit: 16, label: "radius" },
];

function DynamicTab({ values, set }: TabProps) {
  const { t } = useI18n();
  const words = {
    result: t("Resulting dimension"),
    length: t("Length change"),
    absolute: t("Absolute angle"),
    angle: t("Angle change"),
    radius: t("Arc radius"),
  };
  return (
    <div className="grid grid-cols-2 gap-3">
      <div className="flex flex-col gap-3">
        <FieldGroup legend={t("Pointer input")}>
          <Checkbox checked={values.dynOn} onCheckedChange={(c) => set({ dynOn: c === true })}>
            {t("Dynamic input on (F12)")}
          </Checkbox>
          <RadioGroup
            aria-label={t("Coordinate format")}
            value={values.dynCartesian ? "cartesian" : "polar"}
            onValueChange={(v) => set({ dynCartesian: v === "cartesian" })}
          >
            <Radio value="polar">{t("Polar format")}</Radio>
            <Radio value="cartesian">{t("Cartesian format")}</Radio>
          </RadioGroup>
          <RadioGroup
            aria-label={t("Coordinate reference")}
            value={values.dynAbsolute ? "absolute" : "relative"}
            onValueChange={(v) => set({ dynAbsolute: v === "absolute" })}
          >
            <Radio value="relative">{t("Relative coordinates")}</Radio>
            <Radio value="absolute">{t("Absolute coordinates")}</Radio>
          </RadioGroup>
        </FieldGroup>
        <Checkbox checked={values.dynPrompt} onCheckedChange={(c) => set({ dynPrompt: c === true })}>
          {t("Show command prompting near the cursor")}
        </Checkbox>
      </div>
      <div className="flex flex-col gap-3">
        <FieldGroup legend={t("Dimension input")}>
          <RadioGroup
            aria-label={t("Dimension visibility")}
            value={String(values.dynDimVisibility)}
            onValueChange={(v) => set({ dynDimVisibility: Number(v) })}
          >
            <Radio value="0">{t("Show as needed")}</Radio>
            <Radio value="1">{t("Show two at a time")}</Radio>
            <Radio value="2">{t("Show all")}</Radio>
          </RadioGroup>
        </FieldGroup>
        <FieldGroup legend={t("While stretching a grip, show")}>
          {GRIP_DIMENSIONS.map(({ bit, label }) => (
            <Checkbox
              key={bit}
              checked={(values.dynGripDims & bit) !== 0}
              onCheckedChange={(c) =>
                set({ dynGripDims: c === true ? values.dynGripDims | bit : values.dynGripDims & ~bit })
              }
            >
              {words[label]}
            </Checkbox>
          ))}
        </FieldGroup>
      </div>
    </div>
  );
}
