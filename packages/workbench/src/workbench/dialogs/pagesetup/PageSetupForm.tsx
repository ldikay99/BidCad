import {
  Button,
  Checkbox,
  Combobox,
  Field,
  FieldGroup,
  Input,
  Radio,
  RadioGroup,
  Select,
  type SelectOption,
} from "@bidcad/ui-kit";
import { useEffect, useId, useState } from "react";
import { useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { errorText } from "../common/errors.ts";
import { usePick } from "../common/pick.tsx";
import { plotAreaLabel } from "./describe.ts";
import {
  CUSTOM_PAPER,
  changesFor,
  type Device,
  type DevicePaper,
  isModelSpace,
  type LayoutPage,
  MODEL_PLOT_AREAS,
  NO_DEVICE,
  NO_STYLE_TABLE,
  type PageValues,
  PLOT_AREAS,
  type PlotArea,
  pageProblem,
  parseDevicePapers,
  parseLayoutPage,
  SCALE_PRESETS,
  STANDARD_PAPERS,
  type UnitContext,
  valuesFromPage,
} from "./model.ts";
import { pickWindow } from "./pickWindow.ts";

/** What the form needs besides the page: the plotters, the plot style tables and the drawing's units. */
export interface FormData {
  devices: Device[];
  tables: string[];
  units: Omit<UnitContext, "paperMm">;
  /** The tab shown now (restored after a window is picked on another one). */
  current: string;
}

const round = (v: number) => Math.round(v * 1e4) / 1e4;

/**
 * The form of one page setup (a layout's or model space's): OK sends one `pagesetup` command with what
 * changed. The plot window is picked on the drawing, in the space it belongs to.
 */
export function PageSetupForm({
  data,
  entry,
  onClose,
  onCloseAll,
}: {
  data: FormData;
  entry: LayoutPage;
  onClose: () => void;
  onCloseAll: () => void;
}) {
  const { t } = useI18n();
  const session = useEngineSession();
  const pick = usePick();
  const model = isModelSpace(entry.layout);
  const units: UnitContext = { ...data.units, paperMm: entry.page.paperMm };
  const [devicePapers, setDevicePapers] = useState<DevicePaper[]>([]);
  const [baseline, setBaseline] = useState<PageValues>(() => valuesFromPage(entry.page, units, [], model));
  const [values, setValues] = useState<PageValues>(baseline);
  const [pickError, setPickError] = useState<string | null>(null);
  const [choosing, setChoosing] = useState(false);
  const ids = {
    device: useId(),
    paper: useId(),
    width: useId(),
    height: useId(),
    scale: useId(),
    style: useId(),
    left: useId(),
    bottom: useId(),
    right: useId(),
    top: useId(),
  };
  const set = (patch: Partial<PageValues>) => setValues((v) => ({ ...v, ...patch }));

  // A plotter's own papers, when one is chosen.
  useEffect(() => {
    if (values.device === NO_DEVICE) {
      setDevicePapers([]);
      return;
    }
    let cancelled = false;
    session.runCommand("plottermanager", { action: "get", name: values.device }).then(
      (v) => {
        if (!cancelled) setDevicePapers(parseDevicePapers(v));
      },
      () => {
        if (!cancelled) setDevicePapers([]);
      },
    );
    return () => {
      cancelled = true;
    };
  }, [session, values.device]);

  const problem = pageProblem(values, units);
  const params = changesFor(baseline, values, units);
  const unchanged = Object.keys(params).length === 0;

  const apply = async () => {
    if (unchanged) return;
    const answer = await session.runCommand("pagesetup", { layout: entry.layout, ...params });
    const page = parseLayoutPage(answer, entry.layout).page;
    const fresh = valuesFromPage(page, { ...units, paperMm: page.paperMm }, devicePapers, model);
    setBaseline(fresh);
    setValues(fresh);
  };

  const deviceOptions: SelectOption[] = [
    { value: NO_DEVICE, label: t("None (the built-in sheet)") },
    ...data.devices.map((d) => ({ value: d.name, label: `${d.name} (${d.output.toUpperCase()})` })),
  ];
  if (!deviceOptions.some((o) => o.value === values.device)) {
    deviceOptions.push({ value: values.device, label: values.device });
  }
  const onDevice = values.device !== NO_DEVICE && devicePapers.length > 0;
  const paperOptions: SelectOption[] = onDevice
    ? devicePapers.map((p) => ({ value: p.name, label: p.name }))
    : STANDARD_PAPERS.map((p) => ({ value: p.value, label: p.label }));
  paperOptions.push({ value: CUSTOM_PAPER, label: t("Custom size…") });
  if (!paperOptions.some((o) => o.value === values.paper)) {
    paperOptions.unshift({ value: values.paper, label: values.paper });
  }
  const tableOptions: SelectOption[] = [
    { value: NO_STYLE_TABLE, label: t("None") },
    ...data.tables.map((x) => ({ value: x, label: x })),
  ];
  if (!tableOptions.some((o) => o.value === values.plotStyleTable)) {
    tableOptions.push({ value: values.plotStyleTable, label: values.plotStyleTable });
  }

  const changeDevice = async (device: string) => {
    if (device === NO_DEVICE) {
      set({ device });
      return;
    }
    let papers: DevicePaper[] = [];
    try {
      papers = parseDevicePapers(await session.runCommand("plottermanager", { action: "get", name: device }));
    } catch {
      papers = [];
    }
    const w =
      values.paper === CUSTOM_PAPER
        ? Number(values.customWidth)
        : (STANDARD_PAPERS.find((p) => p.value === values.paper)?.size[0] ?? 0);
    const h =
      values.paper === CUSTOM_PAPER
        ? Number(values.customHeight)
        : (STANDARD_PAPERS.find((p) => p.value === values.paper)?.size[1] ?? 0);
    const same = papers.find(
      (p) =>
        Math.abs(Math.min(p.width, p.height) - Math.min(w, h)) < 0.6 &&
        Math.abs(Math.max(p.width, p.height) - Math.max(w, h)) < 0.6,
    );
    const pickedPaper = same ?? papers[0];
    setDevicePapers(papers);
    set(pickedPaper === undefined ? { device } : { device, paper: pickedPaper.name });
  };

  /** Two corners picked on the drawing, in the space this page setup belongs to. */
  const chooseWindow = async () => {
    setPickError(null);
    // The form stays hidden from the first corner to the last: not for the instant between the two picks.
    setChoosing(true);
    try {
      const window = await pickWindow(
        session,
        pick,
        { first: t("Specify the first corner of the window."), opposite: t("Specify the opposite corner.") },
        entry.layout,
        data.current,
      );
      if (window !== null) set({ plotArea: "window", window });
    } catch (e) {
      setPickError(errorText(e));
    } finally {
      setChoosing(false);
    }
  };

  const sizeError = problem === "size" ? t("Enter the paper's width and height in millimeters.") : null;
  const marginsError = problem === "margins" ? t("Margins are 0 to 1000 mm.") : null;
  const scaleError = problem === "scale" ? t("Enter a scale such as 1:100, 2:1 or 1:12.5.") : null;
  const margin = (i: 0 | 1 | 2 | 3, id: string, label: string) => (
    <Field label={label} htmlFor={id} error={i === 0 ? marginsError : null}>
      <Input
        id={id}
        inputMode="decimal"
        value={values.margins[i]}
        aria-invalid={marginsError !== null}
        onChange={(e) => {
          const next = [...values.margins] as [string, string, string, string];
          next[i] = e.target.value;
          set({ margins: next });
        }}
      />
    </Field>
  );

  const areas: readonly PlotArea[] = model ? MODEL_PLOT_AREAS : PLOT_AREAS;
  const name = model ? t("Model space") : entry.layout;

  return (
    <>
      {pick.bar}
      {pick.picking || choosing ? null : (
        <DialogFrame
          title={t("Page Setup: {name}", { name })}
          description={
            model
              ? t("Set the plotter, paper, plot area, scale and plot style table of model space.")
              : t("Set the plotter, paper, scale and plot style table of this layout.")
          }
          size="lg"
          onClose={onClose}
          onApply={apply}
          unchanged={unchanged}
          disabled={problem !== null}
          extraButtons={<Button onClick={onCloseAll}>{t("Close Manager")}</Button>}
        >
          <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
            <div className="flex min-w-0 flex-col gap-3">
              <FieldGroup legend={t("Printer or plotter")}>
                <Field label={t("Name")} htmlFor={ids.device}>
                  <Select
                    id={ids.device}
                    value={values.device}
                    onValueChange={(v) => void changeDevice(v)}
                    options={deviceOptions}
                  />
                </Field>
              </FieldGroup>
              <FieldGroup legend={t("Paper")}>
                <Field label={t("Paper size")} htmlFor={ids.paper}>
                  <Select
                    id={ids.paper}
                    value={values.paper}
                    onValueChange={(paper) => set({ paper })}
                    options={paperOptions}
                  />
                </Field>
                {values.paper === CUSTOM_PAPER ? (
                  <>
                    <Field label={t("Width (mm)")} htmlFor={ids.width} error={sizeError}>
                      <Input
                        id={ids.width}
                        inputMode="decimal"
                        value={values.customWidth}
                        aria-invalid={sizeError !== null}
                        onChange={(e) => set({ customWidth: e.target.value })}
                      />
                    </Field>
                    <Field label={t("Height (mm)")} htmlFor={ids.height}>
                      <Input
                        id={ids.height}
                        inputMode="decimal"
                        value={values.customHeight}
                        aria-invalid={sizeError !== null}
                        onChange={(e) => set({ customHeight: e.target.value })}
                      />
                    </Field>
                  </>
                ) : null}
                <RadioGroup
                  aria-label={t("Drawing orientation")}
                  value={values.landscape ? "landscape" : "portrait"}
                  onValueChange={(v) => set({ landscape: v === "landscape" })}
                >
                  <Radio value="portrait">{t("Portrait")}</Radio>
                  <Radio value="landscape">{t("Landscape")}</Radio>
                </RadioGroup>
                <Checkbox
                  checked={values.upsideDown}
                  onCheckedChange={(c) => set({ upsideDown: c === true })}
                >
                  {t("Plot upside-down")}
                </Checkbox>
              </FieldGroup>
              <FieldGroup legend={t("Printable margins (mm)")}>
                {margin(0, ids.left, t("Left"))}
                {margin(1, ids.bottom, t("Bottom"))}
                {margin(2, ids.right, t("Right"))}
                {margin(3, ids.top, t("Top"))}
              </FieldGroup>
            </div>
            <div className="flex min-w-0 flex-col gap-3">
              <FieldGroup legend={t("What to plot")}>
                <RadioGroup
                  aria-label={t("Plot area")}
                  value={values.plotArea}
                  onValueChange={(v) => {
                    const area = areas.find((a) => a === v);
                    if (area !== undefined) set({ plotArea: area });
                  }}
                >
                  {areas.map((a) => (
                    <Radio key={a} value={a}>
                      {a === "layout" ? t("Layout (the whole sheet)") : plotAreaLabel(a, t)}
                    </Radio>
                  ))}
                </RadioGroup>
                {values.plotArea === "window" ? (
                  <div className="flex flex-wrap items-center gap-2">
                    <Button onClick={() => void chooseWindow()}>{t("Pick Window")}</Button>
                    <span className={problem === "window" ? "text-ui text-danger" : "text-ui text-text-dim"}>
                      {values.window === null
                        ? t("Pick the two corners of the area on the drawing.")
                        : `${round(values.window[0])}, ${round(values.window[1])} — ${round(values.window[2])}, ${round(values.window[3])}`}
                    </span>
                  </div>
                ) : null}
                {pickError === null ? null : (
                  <p role="alert" className="text-ui text-danger">
                    {pickError}
                  </p>
                )}
                <Checkbox checked={values.center} onCheckedChange={(c) => set({ center: c === true })}>
                  {t("Center the plot on the paper")}
                </Checkbox>
              </FieldGroup>
              <FieldGroup legend={t("Plot scale")}>
                <Checkbox checked={values.fit} onCheckedChange={(c) => set({ fit: c === true })}>
                  {t("Fit to paper")}
                </Checkbox>
                <Field
                  label={t("Scale (paper : drawing)")}
                  htmlFor={ids.scale}
                  error={values.fit ? null : scaleError}
                >
                  <Combobox
                    id={ids.scale}
                    value={values.ratio}
                    disabled={values.fit}
                    aria-invalid={!values.fit && scaleError !== null}
                    options={SCALE_PRESETS.map((s) => ({ value: s, label: s }))}
                    toggleLabel={t("Show scales")}
                    onValueChange={(ratio) => set({ ratio })}
                  />
                </Field>
                <p className="text-ui text-text-dim">
                  {t(
                    "1:100 means 1 mm on the paper stands for 100 mm of the drawing, whatever the drawing's units.",
                  )}
                </p>
              </FieldGroup>
              <FieldGroup legend={t("Plot style table")}>
                <Field label={t("Name")} htmlFor={ids.style}>
                  <Select
                    id={ids.style}
                    value={values.plotStyleTable}
                    onValueChange={(plotStyleTable) => set({ plotStyleTable })}
                    options={tableOptions}
                  />
                </Field>
                <Checkbox
                  checked={values.showPlotStyles}
                  onCheckedChange={(c) => set({ showPlotStyles: c === true })}
                >
                  {t("Display plot styles on the layout")}
                </Checkbox>
              </FieldGroup>
              <FieldGroup legend={t("Plot options")}>
                <Checkbox
                  checked={values.lineweights}
                  onCheckedChange={(c) => set({ lineweights: c === true })}
                >
                  {t("Plot object lineweights")}
                </Checkbox>
                <Checkbox
                  checked={values.plotTransparency}
                  onCheckedChange={(c) => set({ plotTransparency: c === true })}
                >
                  {t("Plot transparency")}
                </Checkbox>
              </FieldGroup>
            </div>
          </div>
        </DialogFrame>
      )}
    </>
  );
}
