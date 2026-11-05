import { ExportError, type ExportFormat, type ExportPhase } from "@bidcad/engine-client";
import {
  Button,
  Checkbox,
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
import { usePick } from "../common/pick.tsx";
import { PAPERS } from "../new/model.ts";
import { cancelExport, type ExportTexts, runExport, useExportJobs } from "./jobs.ts";
import {
  DPI_CHOICES,
  DXF_CHOICES,
  type ExportTab,
  type ExportValues,
  formatsFor,
  initialValues,
  isModel,
  MODEL,
  modeOf,
  optionsFrom,
  previewOptions,
  problem,
  SCALE_CHOICES,
  withFormat,
  withLayout,
} from "./model.ts";

function asTab(tab: string | undefined): ExportTab {
  return tab === "pdf" || tab === "plot" || tab === "preview" ? tab : undefined;
}

const round = (v: number) => Math.round(v * 1e4) / 1e4;

/**
 * Export (File > Export…, EXPORT) and Plot (Print…, PLOT, Plot Preview): the active drawing's model space or
 * a layout as PDF, PNG, SVG or DXF. The file is made in the export worker, so the drawing stays editable
 * while it runs: the dialog shows the progress with Cancel, and "Run in background" closes it while the
 * export goes on (the history says when the file is downloaded). Paper, orientation, scale and lineweights
 * default to the layout's page setup; Preview shows the sheet as it will come out.
 */
export function ExportDialog({ onClose, tab }: { onClose: () => void; tab?: string | undefined }) {
  const { t } = useI18n();
  const session = useEngineSession();
  const files = useFileActions();
  const doc = useEngineState((s) => activeDocument(s));
  const layoutInfo = useEngineState((s) => s.layouts);
  const running = useExportJobs(session, (s) => s.running);
  const lastError = useExportJobs(session, (s) => s.error);
  const exportTab = asTab(tab);
  const mode = modeOf(exportTab);
  const [values, setValues] = useState<ExportValues>(() =>
    initialValues(doc?.layout ?? null, doc?.title ?? ""),
  );
  const [preview, setPreview] = useState<string | null>(null);
  const [previewBusy, setPreviewBusy] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const previewRun = useRef<AbortController | null>(null);
  const pick = usePick();
  const formId = useId();
  const ids = {
    format: useId(),
    layout: useId(),
    paper: useId(),
    orientation: useId(),
    scale: useId(),
    dpi: useId(),
    lineweights: useId(),
    version: useId(),
    name: useId(),
  };
  const set = (patch: Partial<ExportValues>) => setValues((v) => ({ ...v, ...patch }));

  const texts: ExportTexts = {
    exported: (name, size) => t("Exported {name} ({size}).", { name, size }),
    cancelled: (name) => t("The export of {name} was cancelled.", { name }),
    failed: (name, why) => t("{name} could not be exported: {reason}", { name, reason: why }),
  };

  const title = mode === "plot" ? t("Plot") : t("Export");
  const formatLabel: Record<ExportFormat, string> = {
    pdf: t("PDF document"),
    png: t("PNG image"),
    svg: t("SVG drawing"),
    dxf: t("DXF drawing"),
  };
  const phaseLabel: Record<ExportPhase, string> = {
    snapshot: t("Taking a copy of the drawing…"),
    starting: t("Starting the exporter…"),
    reading: t("Reading the drawing…"),
    rendering: t("Making the file…"),
    done: t("Downloading…"),
  };

  const model = isModel(values.layout);
  const image = values.format !== "dxf";
  const missing = problem(values);
  const noDrawing = doc === null;

  const layoutOptions: SelectOption[] = [{ value: MODEL, label: t("Model space") }];
  const names = [...layoutInfo].sort((a, b) => a.tabOrder - b.tabOrder).map((l) => l.name);
  if (doc?.layout != null && !names.includes(doc.layout)) names.push(doc.layout);
  for (const name of names) {
    if (!isModel(name)) layoutOptions.push({ value: name, label: name });
  }
  const paperOptions: SelectOption[] = [
    { value: "", label: t("As in the page setup") },
    ...PAPERS.map((p) => ({ value: p.value, label: p.label })),
  ];
  const scaleOptions: SelectOption[] = [
    ...(model ? [] : [{ value: "setup", label: t("As in the page setup") }]),
    { value: "fit", label: t("Fit to paper") },
    ...SCALE_CHOICES.map((s) => ({ value: s, label: s })),
  ];

  // The preview's picture lives as long as it is shown.
  useEffect(() => {
    if (preview === null) return;
    return () => URL.revokeObjectURL(preview);
  }, [preview]);
  // Closing the dialog stops a preview being made (never an export: that one runs on in the background).
  useEffect(() => () => previewRun.current?.abort(), []);

  const runPreview = async () => {
    const engine = session.engine;
    if (engine === null || noDrawing) return;
    previewRun.current?.abort();
    const controller = new AbortController();
    previewRun.current = controller;
    setPreviewBusy(true);
    setNotice(null);
    try {
      const r = await engine.exportDrawing(previewOptions(values), undefined, controller.signal);
      if (!controller.signal.aborted) setPreview(URL.createObjectURL(r.blob));
    } catch (e) {
      if (!(e instanceof ExportError && e.code === "aborted")) setNotice(errorText(e));
    } finally {
      if (previewRun.current === controller) {
        previewRun.current = null;
        setPreviewBusy(false);
      }
    }
  };

  // Plot Preview opens the dialog showing the sheet.
  // biome-ignore lint/correctness/useExhaustiveDependencies: once, when the dialog opens as the preview.
  useEffect(() => {
    if (exportTab === "preview") void runPreview();
  }, []);

  const start = () => {
    if (missing !== null || running !== null || noDrawing) return;
    setNotice(null);
    void runExport(session, files, optionsFrom(values), texts).then((r) => {
      if (r !== null) onClose();
    });
  };

  const handleSubmit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    event.stopPropagation();
    start();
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

  const error = notice ?? lastError;
  const busy = running !== null;
  const fraction = running === null ? 0 : Math.round(Math.max(0, Math.min(1, running.fraction)) * 100);

  const footer = (
    <>
      {busy ? (
        <div className="flex flex-col gap-1 border-t border-panel-border px-5 py-2" role="status">
          <span className="truncate text-ui">
            {t("Exporting {name}", { name: running.name })} — {phaseLabel[running.phase]}
          </span>
          <div
            role="progressbar"
            aria-label={t("Export progress")}
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={fraction}
            className="h-1.5 w-full overflow-hidden rounded-bc bg-chrome-alt"
          >
            <div className="h-full bg-accent transition-[width]" style={{ width: `${fraction}%` }} />
          </div>
        </div>
      ) : null}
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
            {image ? (
              <Button
                className="me-auto"
                disabled={noDrawing || previewBusy || missing !== null}
                onClick={() => void runPreview()}
              >
                {previewBusy ? t("Previewing…") : t("Preview")}
              </Button>
            ) : null}
            <Button type="submit" form={formId} variant="primary" disabled={noDrawing || missing !== null}>
              {mode === "plot" ? t("Plot") : t("Export")}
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
      {pick.picking ? null : (
        <Dialog
          open
          onOpenChange={(open) => {
            if (!open) onClose();
          }}
          title={title}
          description={
            mode === "plot"
              ? t("Plot the drawing to a PDF, PNG or SVG file.")
              : t("Save a copy of the drawing as PDF, PNG, SVG or DXF.")
          }
          size="lg"
          footer={footer}
        >
          <form id={formId} onSubmit={handleSubmit} className="flex min-h-0 flex-col gap-3">
            {noDrawing ? (
              <p role="status" className="text-text-dim">
                {t("Open or start a drawing to export it.")}
              </p>
            ) : null}
            <div className="grid grid-cols-1 gap-3 md:grid-cols-[minmax(0,1fr)_minmax(0,1fr)]">
              <div className="flex min-w-0 flex-col gap-3">
                <FieldGroup legend={t("File")}>
                  <Field label={t("Format")} htmlFor={ids.format}>
                    <Select
                      id={ids.format}
                      value={values.format}
                      disabled={busy}
                      onValueChange={(v) => {
                        const format = formatsFor(mode).find((f) => f === v);
                        if (format !== undefined) setValues((cur) => withFormat(cur, format));
                      }}
                      options={formatsFor(mode).map((f) => ({ value: f, label: formatLabel[f] }))}
                    />
                  </Field>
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
                {image ? (
                  <FieldGroup legend={t("What to export")}>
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
                          aria-label={t("Area")}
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
                              className={
                                missing === "window" ? "text-ui text-danger" : "text-ui text-text-dim"
                              }
                            >
                              {values.window === null
                                ? t("Pick the two corners of the area on the drawing.")
                                : `${round(values.window[0][0])}, ${round(values.window[0][1])} — ${round(values.window[1][0])}, ${round(values.window[1][1])}`}
                            </span>
                          </div>
                        ) : null}
                      </>
                    ) : (
                      <p className="text-ui text-text-dim">{t("A layout exports its whole sheet.")}</p>
                    )}
                  </FieldGroup>
                ) : (
                  <FieldGroup legend={t("DXF")}>
                    <Field label={t("Version")} htmlFor={ids.version}>
                      <Select
                        id={ids.version}
                        value={values.version}
                        disabled={busy}
                        onValueChange={(v) => {
                          const version = DXF_CHOICES.find((c) => c === v);
                          set({ version: version ?? "drawing" });
                        }}
                        options={[
                          { value: "drawing", label: t("Same as the drawing") },
                          ...DXF_CHOICES.map((v) => ({ value: v, label: v.replace(/^R/, "") })),
                        ]}
                      />
                    </Field>
                    <Checkbox
                      checked={values.binary}
                      disabled={busy}
                      onCheckedChange={(c) => set({ binary: c === true })}
                    >
                      {t("Binary DXF (smaller, faster to open)")}
                    </Checkbox>
                  </FieldGroup>
                )}
              </div>
              {image ? (
                <div className="flex min-w-0 flex-col gap-3">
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
                    <Field label={t("Orientation")} htmlFor={ids.orientation}>
                      <Select
                        id={ids.orientation}
                        value={values.orientation}
                        disabled={busy}
                        onValueChange={(v) => {
                          if (v === "setup" || v === "portrait" || v === "landscape") set({ orientation: v });
                        }}
                        options={[
                          { value: "setup", label: t("As in the page setup") },
                          { value: "portrait", label: t("Portrait") },
                          { value: "landscape", label: t("Landscape") },
                        ]}
                      />
                    </Field>
                    <Field label={t("Scale")} htmlFor={ids.scale}>
                      <Select
                        id={ids.scale}
                        value={values.scale}
                        disabled={busy}
                        onValueChange={(scale) => set({ scale })}
                        options={scaleOptions}
                      />
                    </Field>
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
                  </FieldGroup>
                  {preview === null ? null : (
                    <figure className="m-0 flex flex-col gap-1">
                      <img
                        src={preview}
                        alt={t("Plot preview")}
                        className="max-h-[240px] w-full rounded-bc border border-panel-border bg-field object-contain"
                      />
                      <figcaption className="text-xs text-text-dim">
                        {t("Preview of the sheet as it will be plotted.")}
                      </figcaption>
                    </figure>
                  )}
                </div>
              ) : null}
            </div>
          </form>
        </Dialog>
      )}
    </>
  );
}
