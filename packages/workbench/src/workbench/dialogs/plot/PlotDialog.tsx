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
import { errorText } from "../common/errors.ts";
import { asObject, num } from "../common/json.ts";
import { usePick } from "../common/pick.tsx";
import { readVars } from "../common/vars.ts";
import { useDialogs } from "../DialogsProvider.tsx";
import { ExportProgress } from "../export/ExportProgress.tsx";
import { cancelExport, type ExportTexts, runExport, useExportJobs } from "../export/jobs.ts";
import {
  DPI_CHOICES,
  problem as exportProblem,
  formatsFor,
  initialValues,
  isModel,
  MODEL,
  withFormat,
  withLayout,
} from "../export/model.ts";
import { describePage } from "../pagesetup/describe.ts";
import {
  DEFAULT_UNITS,
  NO_DEVICE,
  type Page,
  parseLayoutPage,
  SCALE_PRESETS,
  STANDARD_PAPERS,
  type UnitContext,
} from "../pagesetup/model.ts";
import {
  layoutParams,
  type PlotValues,
  pictureKey,
  pictureOptions,
  plotOptions,
  SHEET_DPI,
  validScale,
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
 * the drawing stays editable. There is no copies field: a browser tab has no print path of its own.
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
  const sheetRun = useRef<AbortController | null>(null);
  const pick = usePick();
  const formId = useId();
  const ids = {
    format: useId(),
    layout: useId(),
    paper: useId(),
    scale: useId(),
    dpi: useId(),
    lineweights: useId(),
    name: useId(),
  };
  const set = (patch: Partial<PlotValues>) => setValues((v) => ({ ...v, ...patch }));

  const texts: ExportTexts = {
    exported: (name, size) => t("Exported {name} ({size}).", { name, size }),
    cancelled: (name) => t("The export of {name} was cancelled.", { name }),
    failed: (name, why) => t("{name} could not be exported: {reason}", { name, reason: why }),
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
  const missing = exportProblem(values) ?? (model && !validScale(values.scale) ? ("scale" as const) : null);
  const busy = running !== null;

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
        setValues((cur) =>
          cur.format === output ? cur : { ...withFormat(cur, output), applyToLayout: cur.applyToLayout },
        );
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
    if (missing !== null || busy || noDrawing) return;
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

  const pickWindow = async () => {
    const first = await pick.start({ mode: "point", message: t("Specify the first corner of the window.") });
    const a = first?.points[0];
    if (a === undefined) return;
    const second = await pick.start({ mode: "point", message: t("Specify the opposite corner.") });
    const b = second?.points[0];
    if (b === undefined) return;
    set({
      area: "window",
      window: [
        [Math.min(a[0], b[0]), Math.min(a[1], b[1])],
        [Math.max(a[0], b[0]), Math.max(a[1], b[1])],
      ],
    });
  };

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
            <Button type="submit" form={formId} variant="primary" disabled={noDrawing || missing !== null}>
              {t("Plot")}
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
      {pick.picking || sheet.open ? null : (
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
                        const format = formatsFor("plot").find((f) => f === v);
                        if (format !== undefined)
                          setValues((cur) => ({
                            ...withFormat(cur, format),
                            applyToLayout: cur.applyToLayout,
                          }));
                      }}
                      options={formatsFor("plot").map((f) => ({ value: f, label: formatLabel[f] }))}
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
                      onValueChange={(layout) =>
                        setValues((cur) => ({ ...withLayout(cur, layout), applyToLayout: cur.applyToLayout }))
                      }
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
                      {values.area === "window" ? (
                        <div className="flex flex-wrap items-center gap-2">
                          <Button disabled={busy} onClick={() => void pickWindow()}>
                            {t("Pick Window")}
                          </Button>
                          <span
                            className={missing === "window" ? "text-ui text-danger" : "text-ui text-text-dim"}
                          >
                            {values.window === null
                              ? t("Pick the two corners of the area on the drawing.")
                              : `${round(values.window[0][0])}, ${round(values.window[0][1])} — ${round(values.window[1][0])}, ${round(values.window[1][1])}`}
                          </span>
                        </div>
                      ) : null}
                    </>
                  ) : (
                    <div className="flex flex-col gap-2">
                      <p className="text-ui text-text-dim">
                        {page === null
                          ? t("A layout plots its whole sheet.")
                          : t("Page setup: {summary}", { summary: describePage(page, layoutUnits, t) })}
                      </p>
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
