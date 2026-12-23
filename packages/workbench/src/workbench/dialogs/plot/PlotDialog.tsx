import { ExportError, type ExportFormat } from "@bidcad/engine-client";
import {
  Button,
  Checkbox,
  Combobox,
  Dialog,
  DialogFooter,
  Field,
  FieldGroup,
  Input,
  Radio,
  RadioGroup,
  Select,
  type SelectOption,
} from "@bidcad/ui-kit";
import { type FormEvent, useEffect, useId, useRef, useState } from "react";
import { useEngineSession, useEngineState, useFileActions } from "../../../engine/index.ts";
import { activeDocument } from "../../../engine/store.ts";
import { useI18n } from "../../../i18n/index.ts";
import { useBuildingNotice } from "../../three/storeys/BuildingNotice.tsx";
import { errorText } from "../common/errors.ts";
import { asObject, num } from "../common/json.ts";
import { usePick } from "../common/pick.tsx";
import { readVars } from "../common/vars.ts";
import { useDialogs } from "../DialogsProvider.tsx";
import { ExportProgress } from "../export/ExportProgress.tsx";
import {
  cancelExport,
  type ExportTexts,
  type PrintTexts,
  runExport,
  runPrint,
  useExportJobs,
} from "../export/jobs.ts";
import {
  DPI_CHOICES,
  initialValues,
  isModel,
  MODEL,
  SHEET_FORMATS,
  withFormat,
  withLayout,
} from "../export/model.ts";
import { describePage, plotAreaLabel } from "../pagesetup/describe.ts";
import {
  DEFAULT_UNITS,
  type Device,
  NO_DEVICE,
  NO_STYLE_TABLE,
  type Page,
  PLOT_AREAS,
  parseDevices,
  parseLayoutPage,
  SCALE_PRESETS,
  STANDARD_PAPERS,
  type UnitContext,
} from "../pagesetup/model.ts";
import { pickWindow } from "../pagesetup/pickWindow.ts";
import { parseTables } from "../plotstyles/model.ts";
import {
  layoutParams,
  type PlotValues,
  pictureKey,
  pictureOptions,
  plotOptions,
  plotProblem,
  printOptions,
  SHEET_DPI,
  type Tri,
  withApply,
} from "./model.ts";

const round = (v: number) => Math.round(v * 1e4) / 1e4;
/** How long the thumbnail waits for the settings to stop changing before it is made again. */
const PREVIEW_DELAY_MS = 450;

/**
 * Plot (PLOT, Print…, Ctrl+P) and Plot Preview: the sheet of a layout, or part of model space, as a PDF, PNG
 * or SVG file. The settings start from the layout's page setup and can be kept in it ("Apply to layout"). A
 * small preview follows the settings (made in the export worker after a short pause, and cancelled when they
 * change again), Preview shows the sheet at full size, and Plot makes the file with progress and Cancel while
 * the drawing stays editable. Print… makes a print-ready PDF the same way and opens the browser's print dialog
 * for it (from a hidden frame, or in a tab where the browser cannot print a PDF in a frame). There is no
 * copies field: the browser's print dialog has its own. A one-off plot can choose the plot style table,
 * transparency, upside-down, centring or offset, the plotter and a layout's plot area, without changing the
 * page setup.
 */
export function PlotDialog({ onClose, tab }: { onClose: () => void; tab?: string | undefined }) {
  const { t } = useI18n();
  const session = useEngineSession();
  const files = useFileActions();
  const dialogs = useDialogs();
  const doc = useEngineState((s) => activeDocument(s));
  const layoutInfo = useEngineState((s) => s.layouts);
  const running = useExportJobs(session, (s) => s.running);
  const lastError = useExportJobs(session, (s) => s.error);
  const [values, setValues] = useState<PlotValues>(() =>
    withApply(initialValues(doc?.layout ?? null, doc?.title ?? "")),
  );
  const [units, setUnits] = useState<UnitContext>(DEFAULT_UNITS);
  const [page, setPage] = useState<Page | null>(null);
  /** What the layout's own plotter makes (the engine plots a layout on its page setup's plotter). */
  const [plotter, setPlotter] = useState<{ name: string; output: ExportFormat } | null>(null);
  const [thumb, setThumb] = useState<{ url: string; key: string } | null>(null);
  const [thumbBusy, setThumbBusy] = useState(false);
  const [sheet, setSheet] = useState<{ open: boolean; url: string | null; busy: boolean }>({
    open: tab === "preview",
    url: null,
    busy: false,
  });
  const [notice, setNotice] = useState<string | null>(null);
  /** The two corners of a window are being picked. */
  const [choosing, setChoosing] = useState(false);
  /** The plotters and plot style tables a one-off plot can choose. */
  const [choices, setChoices] = useState<{ devices: Device[]; tables: string[] }>({
    devices: [],
    tables: [],
  });
  const sheetRun = useRef<AbortController | null>(null);
  const pick = usePick();
  const building = useBuildingNotice(onClose);
  const formId = useId();
  const ids = {
    format: useId(),
    layout: useId(),
    paper: useId(),
    scale: useId(),
    dpi: useId(),
    lineweights: useId(),
    name: useId(),
    upsideDown: useId(),
    transparency: useId(),
    style: useId(),
    device: useId(),
    offsetX: useId(),
    offsetY: useId(),
  };
  const set = (patch: Partial<PlotValues>) => setValues((v) => ({ ...v, ...patch }));

  const texts: ExportTexts = {
    exported: (name, size) => t("Exported {name} ({size}).", { name, size }),
    cancelled: (name) => t("The export of {name} was cancelled.", { name }),
    failed: (name, why) => t("{name} could not be exported: {reason}", { name, reason: why }),
  };
  const printTexts: PrintTexts = {
    sent: (name) => t("Sent {name} to the print dialog.", { name }),
    tab: (name) => t("Opened {name} in a new tab: print it from there.", { name }),
    saved: (name) =>
      t("{name} could not be shown for printing here and was saved instead: print the file.", { name }),
    cancelled: (name) => t("The print of {name} was cancelled.", { name }),
    failed: (name, why) => t("{name} could not be printed: {reason}", { name, reason: why }),
  };
  const formatLabel: Record<ExportFormat, string> = {
    pdf: t("PDF document"),
    png: t("PNG image"),
    svg: t("SVG drawing"),
    dxf: t("DXF drawing"),
  };

  const model = isModel(values.layout);
  const noDrawing = doc === null;
  const fitLabel = t("Fit to paper");
  const missing = plotProblem(values);
  const busy = running !== null;

  // The plotters and plot style tables a plot can choose.
  useEffect(() => {
    let cancelled = false;
    void (async () => {
      const [devices, tables] = await Promise.all([
        session.runCommand("plottermanager", { action: "list" }).then(parseDevices, () => []),
        session.runCommand("stylesmanager", { action: "list" }).then(parseTables, () => []),
      ]);
      if (!cancelled) setChoices({ devices, tables: tables.map((x) => x.name) });
    })();
    return () => {
      cancelled = true;
    };
  }, [session]);

  // The drawing's units turn a scale ratio into the engine's paper units per drawing unit.
  useEffect(() => {
    let cancelled = false;
    void readVars(session, ["INSUNITS", "MEASUREMENT"]).then((vars) => {
      if (cancelled) return;
      setUnits({
        insunits: Math.trunc(num(vars.INSUNITS, 0)),
        measurement: Math.trunc(num(vars.MEASUREMENT, 1)),
        paperMm: false,
      });
    });
    return () => {
      cancelled = true;
    };
  }, [session]);

  // The page setup of the layout being plotted.
  useEffect(() => {
    if (isModel(values.layout)) {
      setPage(null);
      return;
    }
    let cancelled = false;
    session.runCommand("pagesetup", { layout: values.layout }).then(
      (v) => {
        if (!cancelled) setPage(parseLayoutPage(v, values.layout).page);
      },
      () => {
        if (!cancelled) setPage(null);
      },
    );
    return () => {
      cancelled = true;
    };
  }, [session, values.layout]);

  // A layout that names a plotter (not "None") is plotted on it: its output decides the file's format.
  const deviceName = page === null || page.device === NO_DEVICE ? null : page.device;
  useEffect(() => {
    if (deviceName === null) {
      setPlotter(null);
      return;
    }
    let cancelled = false;
    session.runCommand("plottermanager", { action: "get", name: deviceName }).then(
      (v) => {
        if (cancelled) return;
        const out = asObject(v).output;
        const output: ExportFormat = out === "png" ? "png" : out === "svg" ? "svg" : "pdf";
        setPlotter({ name: deviceName, output });
        setValues((cur) => (cur.format === output ? cur : withFormat(cur, output)));
      },
      () => {
        if (!cancelled) setPlotter(null);
      },
    );
    return () => {
      cancelled = true;
    };
  }, [session, deviceName]);
  const lockedFormat = !model && plotter !== null ? plotter.output : null;
  // The picture of a sheet is a PNG, which a layout on a PDF or SVG plotter cannot make.
  const previewable = lockedFormat === null || lockedFormat === "png";

  const layoutUnits: UnitContext = { ...units, paperMm: page?.paperMm ?? false };
  const wanted = pictureKey(values, layoutUnits);
  const ready = !noDrawing && missing === null && !busy && !pick.picking && previewable;

  // The small preview follows the settings: after a pause, one at a time, the older one cancelled.
  // biome-ignore lint/correctness/useExhaustiveDependencies: `wanted` carries every setting the picture depends on.
  useEffect(() => {
    if (!ready || sheet.open) return;
    const engine = session.engine;
    if (engine === null) return;
    const controller = new AbortController();
    const timer = setTimeout(() => {
      setThumbBusy(true);
      engine.exportDrawing(pictureOptions(values, layoutUnits, 72), undefined, controller.signal).then(
        (r) => {
          if (controller.signal.aborted) return;
          setThumb({ url: URL.createObjectURL(r.blob), key: wanted });
          setThumbBusy(false);
        },
        (e: unknown) => {
          if (controller.signal.aborted) return;
          setThumbBusy(false);
          if (!(e instanceof ExportError && e.code === "aborted")) setNotice(errorText(e));
        },
      );
    }, PREVIEW_DELAY_MS);
    return () => {
      clearTimeout(timer);
      controller.abort();
      setThumbBusy(false);
    };
  }, [session, wanted, ready, sheet.open]);

  // A picture lives as long as it is shown.
  const thumbUrl = thumb?.url ?? null;
  useEffect(() => {
    if (thumbUrl === null) return;
    return () => URL.revokeObjectURL(thumbUrl);
  }, [thumbUrl]);
  const sheetUrl = sheet.url;
  useEffect(() => {
    if (sheetUrl === null) return;
    return () => URL.revokeObjectURL(sheetUrl);
  }, [sheetUrl]);
  useEffect(() => () => sheetRun.current?.abort(), []);

  const showSheet = () => {
    const engine = session.engine;
    if (engine === null || !ready) return;
    sheetRun.current?.abort();
    const controller = new AbortController();
    sheetRun.current = controller;
    setNotice(null);
    setSheet({ open: true, url: null, busy: true });
    engine.exportDrawing(pictureOptions(values, layoutUnits, SHEET_DPI), undefined, controller.signal).then(
      (r) => {
        if (!controller.signal.aborted)
          setSheet({ open: true, url: URL.createObjectURL(r.blob), busy: false });
      },
      (e: unknown) => {
        if (controller.signal.aborted) return;
        setSheet({ open: false, url: null, busy: false });
        if (!(e instanceof ExportError && e.code === "aborted")) setNotice(errorText(e));
      },
    );
  };

  // Plot Preview opens the dialog showing the sheet.
  // biome-ignore lint/correctness/useExhaustiveDependencies: once, when the dialog opens as the preview.
  useEffect(() => {
    if (tab === "preview") showSheet();
  }, []);

  const closeSheet = () => {
    sheetRun.current?.abort();
    setSheet({ open: false, url: null, busy: false });
  };

  const start = async () => {
    if (missing !== null || busy || noDrawing || building.waiting) return;
    setNotice(null);
    const keep = layoutParams(values);
    if (Object.keys(keep).length > 0) {
      try {
        await session.runCommand("pagesetup", keep);
      } catch (e) {
        setNotice(errorText(e));
        return;
      }
    }
    const result = await runExport(session, files, plotOptions(values, layoutUnits), texts);
    if (result !== null) onClose();
  };

  const handleSubmit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    event.stopPropagation();
    void start();
  };

  /** Print: a print-ready PDF for the browser's print dialog (the tab, if one is needed, opens in this click). */
  const startPrint = async () => {
    if (missing !== null || busy || noDrawing || building.waiting) return;
    const target = files.printTarget();
    setNotice(null);
    const keep = layoutParams(values);
    if (Object.keys(keep).length > 0) {
      try {
        await session.runCommand("pagesetup", keep);
      } catch (e) {
        target.abandon();
        setNotice(errorText(e));
        return;
      }
    }
    const printed = await runPrint(session, target, printOptions(values, layoutUnits), printTexts);
    if (printed !== null) onClose();
  };

  const chooseWindow = async () => {
    // The dialog stays hidden from the first corner to the last: not for the instant between the two picks.
    setChoosing(true);
    try {
      const w = await pickWindow(
        session,
        pick,
        { first: t("Specify the first corner of the window."), opposite: t("Specify the opposite corner.") },
        values.layout,
        doc?.layout ?? MODEL,
      );
      if (w === null) return;
      const corners = [
        [w[0], w[1]],
        [w[2], w[3]],
      ] as const;
      if (model) set({ area: "window", window: corners });
      else set({ layoutArea: "window", window: corners });
    } catch (e) {
      setNotice(errorText(e));
    } finally {
      setChoosing(false);
    }
  };

  const windowRow = (
    <div className="flex flex-wrap items-center gap-2">
      <Button disabled={busy} onClick={() => void chooseWindow()}>
        {t("Pick Window")}
      </Button>
      <span className={missing === "window" ? "text-ui text-danger" : "text-ui text-text-dim"}>
        {values.window === null
          ? t("Pick the two corners of the area on the drawing.")
          : `${round(values.window[0][0])}, ${round(values.window[0][1])} — ${round(values.window[1][0])}, ${round(values.window[1][1])}`}
      </span>
    </div>
  );
  const triOptions = (on: string, off: string): SelectOption[] => [
    { value: "setup", label: t("As in the page setup") },
    { value: "on", label: on },
    { value: "off", label: off },
  ];
  const tri = (v: string): Tri | null => (v === "setup" || v === "on" || v === "off" ? v : null);
  const tableOptions: SelectOption[] = [
    { value: "", label: t("As in the page setup") },
    { value: NO_STYLE_TABLE, label: t("None") },
    ...choices.tables.map((name) => ({ value: name, label: name })),
  ];
  const deviceOptions: SelectOption[] = [
    { value: "", label: model ? t("None (the built-in sheet)") : t("As in the page setup") },
    ...choices.devices.filter((d) => d.name !== NO_DEVICE).map((d) => ({ value: d.name, label: d.name })),
  ];

  const layoutOptions: SelectOption[] = [{ value: MODEL, label: t("Model space") }];
  const names = [...layoutInfo].sort((a, b) => a.tabOrder - b.tabOrder).map((l) => l.name);
  if (doc?.layout != null && !names.includes(doc.layout)) names.push(doc.layout);
  for (const name of names) if (!isModel(name)) layoutOptions.push({ value: name, label: name });
  const paperOptions: SelectOption[] = [
    { value: "", label: t("As in the page setup") },
    ...STANDARD_PAPERS.map((p) => ({ value: p.value, label: p.label })),
  ];
  const scaleOptions = [
    { value: fitLabel, label: fitLabel },
    ...SCALE_PRESETS.map((s) => ({ value: s, label: s })),
  ];

  const error = notice ?? lastError;
  const thumbStale = thumb !== null && thumb.key !== wanted;

  const footer = (
    <>
      {busy ? <ExportProgress running={running} /> : null}
      {error === null || busy ? null : (
        <p role="alert" className="border-t border-panel-border px-5 py-2 text-ui text-danger">
          {error}
        </p>
      )}
      {busy ? null : building.notice}
      <DialogFooter>
        {busy ? (
          <>
            <Button variant="primary" onClick={() => cancelExport(session)}>
              {t("Cancel Export")}
            </Button>
            <Button onClick={onClose}>{t("Run in Background")}</Button>
          </>
        ) : (
          <>
            {values.format === "dxf" ? null : (
              <Button className="me-auto" disabled={!ready || sheet.busy} onClick={showSheet}>
                {t("Preview…")}
              </Button>
            )}
            <Button
              disabled={noDrawing || missing !== null || building.waiting}
              onClick={() => void startPrint()}
            >
              {building.open ? t("Print anyway…") : t("Print…")}
            </Button>
            <Button
              type="submit"
              form={formId}
              variant="primary"
              disabled={noDrawing || missing !== null || building.waiting}
            >
              {building.open ? t("Plot anyway") : t("Plot")}
            </Button>
            <Button onClick={onClose}>{t("Cancel")}</Button>
          </>
        )}
      </DialogFooter>
    </>
  );

  return (
    <>
      {pick.bar}
      {pick.picking || choosing || sheet.open ? null : (
        <Dialog
          open
          onOpenChange={(open) => {
            if (!open) onClose();
          }}
          title={t("Plot")}
          description={t("Plot the drawing to a PDF, PNG or SVG file.")}
          size="xl"
          footer={footer}
        >
          <form id={formId} onSubmit={handleSubmit} className="flex min-h-0 flex-col gap-3">
            {noDrawing ? (
              <p role="status" className="text-text-dim">
                {t("Open or start a drawing to plot it.")}
              </p>
            ) : null}
            <div className="grid grid-cols-1 gap-3 md:grid-cols-[minmax(0,3fr)_minmax(0,2fr)]">
              <div className="flex min-w-0 flex-col gap-3">
                <FieldGroup legend={t("Plot to")}>
                  <Field label={t("Printer or plotter")} htmlFor={ids.format}>
                    <Select
                      id={ids.format}
                      value={values.format}
                      disabled={busy || lockedFormat !== null}
                      onValueChange={(v) => {
                        const format = SHEET_FORMATS.find((f) => f === v);
                        if (format !== undefined) setValues((cur) => withFormat(cur, format));
                      }}
                      options={SHEET_FORMATS.map((f) => ({ value: f, label: formatLabel[f] }))}
                    />
                  </Field>
                  {lockedFormat === null || plotter === null ? null : (
                    <p className="text-ui text-text-dim">
                      {t(
                        "This layout prints on {plotter}, which makes {format} files. Set its plotter to None in Page Setup to plot another format.",
                        {
                          plotter: plotter.name,
                          format: formatLabel[lockedFormat],
                        },
                      )}
                    </p>
                  )}
                  <Field
                    label={t("File name")}
                    htmlFor={ids.name}
                    error={
                      missing === "name"
                        ? t("Give the file a name without slashes, colons, quotes or * ? < > | characters.")
                        : null
                    }
                  >
                    <Input
                      id={ids.name}
                      value={values.name}
                      disabled={busy}
                      spellCheck={false}
                      aria-invalid={missing === "name"}
                      onChange={(event) => set({ name: event.target.value })}
                    />
                  </Field>
                </FieldGroup>
                <FieldGroup legend={t("What to plot")}>
                  <Field label={t("Space")} htmlFor={ids.layout}>
                    <Select
                      id={ids.layout}
                      value={values.layout}
                      disabled={busy}
                      onValueChange={(layout) => setValues((cur) => withLayout(cur, layout))}
                      options={layoutOptions}
                    />
                  </Field>
                  {model ? (
                    <>
                      <RadioGroup
                        aria-label={t("Plot area")}
                        value={values.area}
                        disabled={busy}
                        onValueChange={(v) => {
                          if (v === "extents" || v === "display" || v === "limits" || v === "window")
                            set({ area: v });
                        }}
                      >
                        <Radio value="extents">{t("Extents")}</Radio>
                        <Radio value="display">{t("Display")}</Radio>
                        <Radio value="limits">{t("Limits")}</Radio>
                        <Radio value="window">{t("Window")}</Radio>
                      </RadioGroup>
                      {values.area === "window" ? windowRow : null}
                      <Checkbox
                        checked={values.center}
                        disabled={busy}
                        onCheckedChange={(c) => set({ center: c === true })}
                      >
                        {t("Center the plot on the paper")}
                      </Checkbox>
                      {values.center ? null : (
                        <div className="grid grid-cols-2 gap-2">
                          <Field label={t("X offset (mm)")} htmlFor={ids.offsetX}>
                            <Input
                              id={ids.offsetX}
                              inputMode="decimal"
                              value={values.offsetX}
                              disabled={busy}
                              aria-invalid={missing === "offset"}
                              onChange={(e) => set({ offsetX: e.target.value })}
                            />
                          </Field>
                          <Field label={t("Y offset (mm)")} htmlFor={ids.offsetY}>
                            <Input
                              id={ids.offsetY}
                              inputMode="decimal"
                              value={values.offsetY}
                              disabled={busy}
                              aria-invalid={missing === "offset"}
                              onChange={(e) => set({ offsetY: e.target.value })}
                            />
                          </Field>
                          {missing === "offset" ? (
                            <p role="alert" className="col-span-2 text-ui text-danger">
                              {t("Offsets are numbers of millimeters, -1000 to 1000.")}
                            </p>
                          ) : null}
                        </div>
                      )}
                    </>
                  ) : (
                    <div className="flex flex-col gap-2">
                      <p className="text-ui text-text-dim">
                        {page === null
                          ? t("A layout plots its whole sheet.")
                          : t("Page setup: {summary}", { summary: describePage(page, layoutUnits, t) })}
                      </p>
                      <RadioGroup
                        aria-label={t("Plot area")}
                        value={values.layoutArea}
                        disabled={busy}
                        onValueChange={(v) => {
                          const area = PLOT_AREAS.find((a) => a === v);
                          if (v === "setup") set({ layoutArea: "setup" });
                          else if (area !== undefined) set({ layoutArea: area });
                        }}
                      >
                        <Radio value="setup">{t("As in the page setup")}</Radio>
                        {PLOT_AREAS.map((a) => (
                          <Radio key={a} value={a}>
                            {a === "layout" ? t("Layout (the whole sheet)") : plotAreaLabel(a, t)}
                          </Radio>
                        ))}
                      </RadioGroup>
                      {values.layoutArea === "window" ? windowRow : null}
                      <div>
                        <Button
                          disabled={busy}
                          onClick={() => dialogs.open({ kind: "pageSetup", tab: values.layout })}
                        >
                          {t("Page Setup…")}
                        </Button>
                      </div>
                    </div>
                  )}
                </FieldGroup>
                <FieldGroup legend={t("Sheet")}>
                  <Field label={t("Paper size")} htmlFor={ids.paper}>
                    <Select
                      id={ids.paper}
                      value={values.paper}
                      disabled={busy}
                      onValueChange={(paper) => set({ paper })}
                      options={paperOptions}
                    />
                  </Field>
                  <RadioGroup
                    aria-label={t("Drawing orientation")}
                    value={values.orientation}
                    disabled={busy}
                    onValueChange={(v) => {
                      if (v === "setup" || v === "portrait" || v === "landscape") set({ orientation: v });
                    }}
                  >
                    <Radio value="setup">{t("As in the page setup")}</Radio>
                    <Radio value="portrait">{t("Portrait")}</Radio>
                    <Radio value="landscape">{t("Landscape")}</Radio>
                  </RadioGroup>
                  {model ? (
                    <Field
                      label={t("Scale (paper : drawing)")}
                      htmlFor={ids.scale}
                      error={missing === "scale" ? t("Enter a scale such as 1:100, 2:1 or 1:12.5.") : null}
                    >
                      <Combobox
                        id={ids.scale}
                        value={values.scale === "fit" ? fitLabel : values.scale}
                        disabled={busy}
                        aria-invalid={missing === "scale"}
                        options={scaleOptions}
                        toggleLabel={t("Show scales")}
                        onValueChange={(text) => set({ scale: text.trim() === fitLabel ? "fit" : text })}
                      />
                    </Field>
                  ) : (
                    <p className="text-ui text-text-dim">
                      {t("The sheet plots at full size; the viewports on it set the scales of the drawing.")}
                    </p>
                  )}
                  <Field label={t("Upside-down")} htmlFor={ids.upsideDown}>
                    <Select
                      id={ids.upsideDown}
                      value={values.upsideDown}
                      disabled={busy}
                      onValueChange={(v) => {
                        const next = tri(v);
                        if (next !== null) set({ upsideDown: next });
                      }}
                      options={triOptions(t("Plot upside-down"), t("Plot right way up"))}
                    />
                  </Field>
                  <Field label={t("Plot style table")} htmlFor={ids.style}>
                    <Select
                      id={ids.style}
                      value={values.plotStyleTable}
                      disabled={busy}
                      onValueChange={(plotStyleTable) => set({ plotStyleTable })}
                      options={tableOptions}
                    />
                  </Field>
                  <Field label={t("Transparency")} htmlFor={ids.transparency}>
                    <Select
                      id={ids.transparency}
                      value={values.transparency}
                      disabled={busy}
                      onValueChange={(v) => {
                        const next = tri(v);
                        if (next !== null) set({ transparency: next });
                      }}
                      options={triOptions(t("Plot transparency"), t("Ignore transparency"))}
                    />
                  </Field>
                  {values.format === "pdf" && choices.devices.length > 0 ? (
                    <Field label={t("Plotter")} htmlFor={ids.device}>
                      <Select
                        id={ids.device}
                        value={values.device}
                        disabled={busy}
                        onValueChange={(device) => set({ device })}
                        options={deviceOptions}
                      />
                    </Field>
                  ) : null}
                  <Field label={t("Lineweights")} htmlFor={ids.lineweights}>
                    <Select
                      id={ids.lineweights}
                      value={values.lineweights}
                      disabled={busy}
                      onValueChange={(v) => {
                        if (v === "setup" || v === "on" || v === "off") set({ lineweights: v });
                      }}
                      options={[
                        { value: "setup", label: t("As in the page setup") },
                        { value: "on", label: t("Plot lineweights") },
                        { value: "off", label: t("Thin lines only") },
                      ]}
                    />
                  </Field>
                  {values.format === "png" ? (
                    <Field label={t("Resolution")} htmlFor={ids.dpi}>
                      <Select
                        id={ids.dpi}
                        value={values.dpi}
                        disabled={busy}
                        onValueChange={(dpi) => set({ dpi })}
                        options={DPI_CHOICES.map((d) => ({ value: d, label: t("{dpi} dpi", { dpi: d }) }))}
                      />
                    </Field>
                  ) : null}
                  {model ? null : (
                    <Checkbox
                      checked={values.applyToLayout}
                      disabled={busy}
                      onCheckedChange={(c) => set({ applyToLayout: c === true })}
                    >
                      {t("Apply to layout")}
                    </Checkbox>
                  )}
                </FieldGroup>
              </div>
              <div className="flex min-w-0 flex-col gap-2">
                <span className="text-ui text-text-dim">{t("Preview")}</span>
                <div className="relative flex h-56 items-center justify-center overflow-hidden rounded-bc border border-panel-border bg-field md:h-80">
                  {thumb === null ? (
                    <span role="status" className="px-3 text-center text-ui text-text-dim">
                      {!previewable
                        ? t("No preview: this layout's plotter does not make pictures.")
                        : missing !== null
                          ? t("Complete the settings to see the preview.")
                          : thumbBusy
                            ? t("Preparing the preview…")
                            : t("The preview appears here.")}
                    </span>
                  ) : (
                    <img
                      src={thumb.url}
                      alt={t("Plot preview")}
                      className={
                        thumbStale
                          ? "max-h-full max-w-full object-contain opacity-50"
                          : "max-h-full max-w-full object-contain"
                      }
                    />
                  )}
                  {thumb !== null && (thumbBusy || thumbStale) && missing === null ? (
                    <span role="status" className="absolute bottom-1 end-2 text-xs text-text-dim">
                      {t("Updating…")}
                    </span>
                  ) : null}
                </div>
                <p className="text-xs text-text-dim">{t("Preview of the sheet as it will be plotted.")}</p>
              </div>
            </div>
          </form>
        </Dialog>
      )}
      {sheet.open ? (
        <Dialog
          open
          onOpenChange={(open) => {
            if (!open) closeSheet();
          }}
          title={t("Plot Preview")}
          description={t("The sheet at full size, as it will be plotted.")}
          size="xl"
          footer={
            <DialogFooter>
              <Button variant="primary" onClick={closeSheet}>
                {t("Close")}
              </Button>
            </DialogFooter>
          }
        >
          <div className="flex min-h-48 items-center justify-center">
            {sheet.url === null ? (
              <p role="status" className="text-text-dim">
                {t("Preparing the preview…")}
              </p>
            ) : (
              <img
                src={sheet.url}
                alt={t("Plot preview, full size")}
                className="max-h-[70vh] max-w-full rounded-bc border border-panel-border bg-field object-contain"
              />
            )}
          </div>
        </Dialog>
      ) : null}
    </>
  );
}
