import { isLanguageCode, LANGUAGES } from "@bidcad/i18n";
import type { Movement3d } from "@bidcad/protocol";
import {
  Checkbox,
  Field,
  FieldGroup,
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
import {
  type LanguagePreference,
  RIGHT_CLICK_DELAY,
  type RightClickMode,
  type ThemePreference,
  type UiScale,
  useUi,
  useUiStore,
} from "../../../state/ui.ts";
import { MovementSettings } from "../../three/MovementSettings.tsx";
import { movePrefsOf } from "../../three/movePrefs.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { asObject, num } from "../common/json.ts";
import { Loaded } from "../common/Loaded.tsx";
import { NumberInput } from "../common/NumberInput.tsx";
import { useEngineLoad } from "../common/useEngineLoad.ts";
import { readVar } from "../common/vars.ts";
import { type OptionsValues, optionsChange, optionsChanged, optionsFromEngine } from "./model.ts";

interface Data {
  values: OptionsValues;
  /** SELECTIONPREVIEW as the engine reported it (its other bits stay as they are). */
  rawPreview: number;
}

async function loadOptions(session: EngineSession): Promise<Data> {
  const profile = await session.runCommand("options", null);
  const saveTime = await readVar(session, "SAVETIME");
  return {
    values: optionsFromEngine(profile, saveTime),
    rawPreview: Math.trunc(num(asObject(profile).SELECTIONPREVIEW, 3)),
  };
}

/** The interface preferences of this browser (not part of the engine): theme, language, right button. */
interface Preferences {
  theme: ThemePreference;
  language: LanguagePreference;
  rightClick: RightClickMode;
  rightClickDelay: number;
  uiScale: UiScale;
  /** How the hand moves the 3D view. */
  movement: Movement3d;
}

/**
 * Options: the engine's profile settings the interface offers (display, open and save, drafting,
 * selection) and this browser's own preferences. OK sends the changed engine settings in one `options`
 * call (and `setvar SAVETIME` for the autosave interval); the preferences are kept in the browser.
 */
export function OptionsDialog({ onClose, tab }: { onClose: () => void; tab?: string | undefined }) {
  const { t } = useI18n();
  const { state } = useEngineLoad(loadOptions);
  return (
    <Loaded
      state={state}
      frame={{
        title: t("Options"),
        description: t("Set how BidCad looks, saves, snaps and selects."),
        size: "lg",
        onClose,
      }}
    >
      {(data) => <OptionsForm data={data} onClose={onClose} tab={tab} />}
    </Loaded>
  );
}

function OptionsForm({ data, onClose, tab }: { data: Data; onClose: () => void; tab?: string | undefined }) {
  const { t } = useI18n();
  const session = useEngineSession();
  const uiStore = useUiStore();
  const theme = useUi((s) => s.theme);
  const language = useUi((s) => s.language);
  const rightClick = useUi((s) => s.rightClick);
  const rightClickDelay = useUi((s) => s.rightClickDelay);
  const uiScale = useUi((s) => s.uiScale);
  const [values, setValues] = useState(data.values);
  const [initialPrefs] = useState<Preferences>({
    theme,
    language,
    rightClick,
    rightClickDelay,
    uiScale,
    movement: movePrefsOf(session).getState().movement,
  });
  const [prefs, setPrefs] = useState<Preferences>(initialPrefs);
  const set = (patch: Partial<OptionsValues>) => setValues((v) => ({ ...v, ...patch }));
  const prefsChanged = (Object.keys(prefs) as (keyof Preferences)[]).some(
    (k) => prefs[k] !== initialPrefs[k],
  );

  const apply = async () => {
    const change = optionsChange(data.values, values, data.rawPreview);
    if (Object.keys(change.profile).length > 0) await session.runCommand("options", change.profile);
    if (change.saveTime !== null)
      await session.runCommand("setvar", { name: "SAVETIME", value: change.saveTime });
    if (Object.keys(change.profile).length > 0) await session.refreshSettings();
    // The preferences of this browser take effect at once and stay.
    const ui = uiStore.getState();
    if (prefs.theme !== initialPrefs.theme) ui.setTheme(prefs.theme);
    if (prefs.language !== initialPrefs.language) ui.setLanguage(prefs.language);
    if (prefs.uiScale !== initialPrefs.uiScale) ui.setUiScale(prefs.uiScale);
    if (prefs.movement !== initialPrefs.movement) movePrefsOf(session).setState({ movement: prefs.movement });
    if (
      prefs.rightClick !== initialPrefs.rightClick ||
      prefs.rightClickDelay !== initialPrefs.rightClickDelay
    ) {
      ui.setRightClick(prefs.rightClick, prefs.rightClickDelay);
    }
  };

  return (
    <DialogFrame
      title={t("Options")}
      description={t("Set how BidCad looks, saves, snaps and selects.")}
      size="lg"
      bodyClassName="h-[420px] max-h-[75vh] px-5 py-4"
      onClose={onClose}
      onApply={apply}
      unchanged={!optionsChanged(data.values, values) && !prefsChanged}
    >
      <Tabs defaultValue={tab ?? "display"} className="flex min-h-0 flex-1 flex-col">
        <TabsList aria-label={t("Options sections")} className="border-b border-panel-border">
          <TabsTrigger value="display">{t("Display")}</TabsTrigger>
          <TabsTrigger value="saving">{t("Open and Save")}</TabsTrigger>
          <TabsTrigger value="drafting">{t("Drafting")}</TabsTrigger>
          <TabsTrigger value="selection">{t("Selection")}</TabsTrigger>
          <TabsTrigger value="preferences">{t("User Preferences")}</TabsTrigger>
        </TabsList>
        <div className="min-h-0 flex-1 overflow-auto pt-3">
          <TabsContent value="display">
            <DisplayTab values={values} set={set} />
          </TabsContent>
          <TabsContent value="saving">
            <SavingTab values={values} set={set} />
          </TabsContent>
          <TabsContent value="drafting">
            <DraftingTab values={values} set={set} />
          </TabsContent>
          <TabsContent value="selection">
            <SelectionTab values={values} set={set} />
          </TabsContent>
          <TabsContent value="preferences">
            <PreferencesTab prefs={prefs} set={(patch) => setPrefs((p) => ({ ...p, ...patch }))} />
          </TabsContent>
        </div>
      </Tabs>
    </DialogFrame>
  );
}

interface TabProps {
  values: OptionsValues;
  set: (patch: Partial<OptionsValues>) => void;
}

function DisplayTab({ values, set }: TabProps) {
  const { t } = useI18n();
  const ids = { cursor: useId(), opacity: useId() };
  return (
    <div className="grid grid-cols-2 gap-3">
      <FieldGroup legend={t("Crosshair")}>
        <Field label={t("Crosshair size (% of the screen)")} htmlFor={ids.cursor}>
          <NumberInput
            id={ids.cursor}
            value={values.cursorSize}
            min={1}
            max={100}
            onValueChange={(cursorSize) => set({ cursorSize })}
          />
        </Field>
      </FieldGroup>
      <FieldGroup legend={t("Display performance")}>
        <Checkbox
          checked={values.lineweightDisplay}
          onCheckedChange={(c) => set({ lineweightDisplay: c === true })}
        >
          {t("Show lineweights")}
        </Checkbox>
        <Checkbox
          checked={values.quickProperties}
          onCheckedChange={(c) => set({ quickProperties: c === true })}
        >
          {t("Show quick properties for the selection")}
        </Checkbox>
      </FieldGroup>
      <FieldGroup legend={t("Selection area")}>
        <Checkbox checked={values.selectionArea} onCheckedChange={(c) => set({ selectionArea: c === true })}>
          {t("Fill the selection window")}
        </Checkbox>
        <Field label={t("Fill opacity (%)")} htmlFor={ids.opacity}>
          <NumberInput
            id={ids.opacity}
            value={values.selectionAreaOpacity}
            integer
            min={0}
            max={100}
            disabled={!values.selectionArea}
            onValueChange={(selectionAreaOpacity) => set({ selectionAreaOpacity })}
          />
        </Field>
      </FieldGroup>
    </div>
  );
}

function SavingTab({ values, set }: TabProps) {
  const { t } = useI18n();
  const id = useId();
  return (
    <FieldGroup legend={t("File safety")}>
      <Field label={t("Automatic save every (minutes, 0 is off)")} htmlFor={id}>
        <NumberInput
          id={id}
          value={values.autosaveMinutes}
          integer
          min={0}
          max={600}
          onValueChange={(autosaveMinutes) => set({ autosaveMinutes })}
        />
      </Field>
    </FieldGroup>
  );
}

function DraftingTab({ values, set }: TabProps) {
  const { t } = useI18n();
  const id = useId();
  return (
    <div className="grid grid-cols-2 gap-3">
      <FieldGroup legend={t("Object snap")}>
        <Field label={t("Snap target size (pixels)")} htmlFor={id}>
          <NumberInput
            id={id}
            value={values.aperture}
            min={1}
            max={50}
            onValueChange={(aperture) => set({ aperture })}
          />
        </Field>
        <Checkbox checked={values.snapToHatch} onCheckedChange={(c) => set({ snapToHatch: c === true })}>
          {t("Snap to hatch objects")}
        </Checkbox>
      </FieldGroup>
    </div>
  );
}

function SelectionTab({ values, set }: TabProps) {
  const { t } = useI18n();
  const ids = { box: useId(), gripSize: useId(), gripLimit: useId(), grips: useId() };
  return (
    <div className="grid grid-cols-2 gap-3">
      <div className="flex flex-col gap-3">
        <FieldGroup legend={t("Pickbox")}>
          <Field label={t("Pickbox size (pixels)")} htmlFor={ids.box}>
            <NumberInput
              id={ids.box}
              value={values.pickBox}
              min={0}
              max={50}
              onValueChange={(pickBox) => set({ pickBox })}
            />
          </Field>
        </FieldGroup>
        <FieldGroup legend={t("Selection modes")}>
          <Checkbox checked={values.noun} onCheckedChange={(c) => set({ noun: c === true })}>
            {t("Select objects before starting a command")}
          </Checkbox>
          <Checkbox checked={values.shiftToAdd} onCheckedChange={(c) => set({ shiftToAdd: c === true })}>
            {t("Use Shift to add to the selection")}
          </Checkbox>
          <Checkbox checked={values.pressAndDrag} onCheckedChange={(c) => set({ pressAndDrag: c === true })}>
            {t("Allow press and drag for selection windows")}
          </Checkbox>
        </FieldGroup>
        <FieldGroup legend={t("Selection preview")}>
          <Checkbox checked={values.previewIdle} onCheckedChange={(c) => set({ previewIdle: c === true })}>
            {t("When no command is active")}
          </Checkbox>
          <Checkbox
            checked={values.previewCommand}
            onCheckedChange={(c) => set({ previewCommand: c === true })}
          >
            {t("When a command asks for objects")}
          </Checkbox>
        </FieldGroup>
      </div>
      <FieldGroup legend={t("Grips")}>
        <Field label={t("Grips")} htmlFor={ids.grips}>
          <Select
            id={ids.grips}
            value={String(values.grips)}
            onValueChange={(v) => set({ grips: Number(v) })}
            options={[
              { value: "0", label: t("Off") },
              { value: "1", label: t("On") },
              { value: "2", label: t("On, with block insertion points only") },
            ]}
          />
        </Field>
        <Field label={t("Grip size (pixels)")} htmlFor={ids.gripSize}>
          <NumberInput
            id={ids.gripSize}
            value={values.gripSize}
            min={1}
            max={255}
            onValueChange={(gripSize) => set({ gripSize })}
          />
        </Field>
        <Field label={t("Show grips on up to (objects)")} htmlFor={ids.gripLimit}>
          <NumberInput
            id={ids.gripLimit}
            value={values.gripObjectLimit}
            integer
            min={0}
            max={32767}
            onValueChange={(gripObjectLimit) => set({ gripObjectLimit })}
          />
        </Field>
      </FieldGroup>
    </div>
  );
}

function PreferencesTab({ prefs, set }: { prefs: Preferences; set: (patch: Partial<Preferences>) => void }) {
  const { t } = useI18n();
  const ids = { theme: useId(), language: useId(), scale: useId(), delay: useId() };
  return (
    <div className="grid grid-cols-2 gap-3">
      <FieldGroup legend={t("Interface")}>
        <Field label={t("Theme")} htmlFor={ids.theme}>
          <Select
            id={ids.theme}
            value={prefs.theme}
            onValueChange={(v) => {
              if (v === "system" || v === "dark" || v === "light") set({ theme: v });
            }}
            options={[
              { value: "system", label: t("Follow the system") },
              { value: "dark", label: t("Dark") },
              { value: "light", label: t("Light") },
            ]}
          />
        </Field>
        <Field label={t("Language")} htmlFor={ids.language}>
          <Select
            id={ids.language}
            value={prefs.language}
            onValueChange={(v) => {
              if (v === "auto" || isLanguageCode(v)) set({ language: v });
            }}
            options={[
              { value: "auto", label: t("Automatic") },
              ...LANGUAGES.map((l) => ({ value: l.code, label: l.name })),
            ]}
          />
        </Field>
        <Field label={t("Interface size")} htmlFor={ids.scale}>
          <Select
            id={ids.scale}
            value={prefs.uiScale}
            onValueChange={(v) => {
              if (v === "100" || v === "125" || v === "150" || v === "auto") set({ uiScale: v });
            }}
            options={[
              { value: "100", label: "100 %" },
              { value: "125", label: "125 %" },
              { value: "150", label: "150 %" },
              { value: "auto", label: t("Larger on large displays") },
            ]}
          />
        </Field>
      </FieldGroup>
      <FieldGroup legend={t("Right-click customization")}>
        <RadioGroup
          aria-label={t("Right-click customization")}
          value={prefs.rightClick}
          onValueChange={(v) => {
            if (v === "timed" || v === "enter" || v === "menu") set({ rightClick: v });
          }}
        >
          <Radio value="timed">{t("Quick click is Enter, hold for the shortcut menu")}</Radio>
          <Radio value="enter">{t("Always Enter while a command runs")}</Radio>
          <Radio value="menu">{t("Always the shortcut menu")}</Radio>
        </RadioGroup>
        <Field label={t("Hold time (milliseconds)")} htmlFor={ids.delay}>
          <NumberInput
            id={ids.delay}
            value={prefs.rightClickDelay}
            integer
            min={RIGHT_CLICK_DELAY.min}
            max={RIGHT_CLICK_DELAY.max}
            disabled={prefs.rightClick !== "timed"}
            onValueChange={(rightClickDelay) => set({ rightClickDelay })}
          />
        </Field>
      </FieldGroup>
      <FieldGroup legend={t("Moving in 3D")}>
        <MovementSettings value={prefs.movement} onChange={(movement) => set({ movement })} />
      </FieldGroup>
    </div>
  );
}
