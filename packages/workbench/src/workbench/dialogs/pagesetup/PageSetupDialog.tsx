import {
  Button,
  Checkbox,
  Combobox,
  cx,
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
import { useEffect, useId, useState } from "react";
import { type EngineSession, useEngineSession, useEngineState } from "../../../engine/index.ts";
import { activeDocument } from "../../../engine/store.ts";
import { useI18n } from "../../../i18n/index.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { errorText } from "../common/errors.ts";
import { num } from "../common/json.ts";
import { useEngineLoad } from "../common/useEngineLoad.ts";
import { readVars } from "../common/vars.ts";
import { parseTables, type TableSummary } from "../plotstyles/model.ts";
import { describePage } from "./describe.ts";
import {
  CUSTOM_PAPER,
  changesFor,
  DEFAULT_UNITS,
  type Device,
  type DevicePaper,
  importParams,
  type LayoutPage,
  NO_DEVICE,
  NO_STYLE_TABLE,
  type PageValues,
  pageProblem,
  parseDevicePapers,
  parseDevices,
  parseLayoutPage,
  SCALE_PRESETS,
  STANDARD_PAPERS,
  type UnitContext,
  valuesFromPage,
} from "./model.ts";

/** Everything the manager and the editor need from the engine. */
interface SetupData {
  layouts: LayoutPage[];
  devices: Device[];
  tables: TableSummary[];
  units: Omit<UnitContext, "paperMm">;
}

async function loadSetup(session: EngineSession, names: string): Promise<SetupData> {
  const layoutNames = names === "" ? [] : names.split("\n");
  const [vars, devices, tables, layouts] = await Promise.all([
    readVars(session, ["INSUNITS", "MEASUREMENT"]),
    session.runCommand("plottermanager", { action: "list" }),
    session.runCommand("stylesmanager", { action: "list" }),
    Promise.all(
      layoutNames.map(async (name) =>
        parseLayoutPage(await session.runCommand("pagesetup", { layout: name }), name),
      ),
    ),
  ]);
  return {
    layouts,
    devices: parseDevices(devices),
    tables: parseTables(tables),
    units: { insunits: Math.trunc(num(vars.INSUNITS, 0)), measurement: Math.trunc(num(vars.MEASUREMENT, 1)) },
  };
}

/**
 * Page Setup Manager (PAGESETUP, File > Page Setup Manager…): the page setup of every layout (plotter, paper,
 * orientation, scale, plot style table) and "Modify…" for one, a form whose OK sends one `pagesetup` command.
 * A layout's setup can also be copied from another layout. `layout` opens the form of that layout at once.
 */
export function PageSetupDialog({ onClose, layout }: { onClose: () => void; layout?: string | undefined }) {
  const doc = useEngineState((s) => activeDocument(s));
  const layoutInfo = useEngineState((s) => s.layouts);
  const names = [...layoutInfo]
    .sort((a, b) => a.tabOrder - b.tabOrder)
    .map((l) => l.name)
    .filter((n) => n.toLowerCase() !== "model");
  const key = names.join("\n");
  const { state, reload } = useEngineLoad(loadSetup, key);
  const [editing, setEditing] = useState<string | null>(layout ?? null);
  const cameFromList = layout === undefined;
  const data = state.status === "ready" ? state.data : null;
  const entry = data?.layouts.find((l) => l.layout === editing);
  if (data !== null && entry !== undefined) {
    return (
      <PageSetupForm
        key={editing}
        data={data}
        entry={entry}
        onClose={() => {
          if (cameFromList) {
            reload();
            setEditing(null);
          } else onClose();
        }}
        onCloseAll={onClose}
      />
    );
  }
  return (
    <PageSetupList
      data={data}
      problem={state.status === "error" ? state.message : null}
      current={doc?.layout ?? null}
      onModify={setEditing}
      onClose={onClose}
      onChanged={reload}
    />
  );
}

// ---------- the list ----------

function PageSetupList({
  data,
  problem,
  current,
  onModify,
  onClose,
  onChanged,
}: {
  /** `null` while the engine has not answered. */
  data: SetupData | null;
  problem: string | null;
  current: string | null;
  onModify: (layout: string) => void;
  onClose: () => void;
  onChanged: () => void;
}) {
  const { t } = useI18n();
  const session = useEngineSession();
  const layouts = data?.layouts ?? [];
  const first = layouts.find((l) => l.layout === current)?.layout ?? layouts[0]?.layout ?? null;
  const [picked, setSelected] = useState<string | null>(null);
  const selected = picked !== null && layouts.some((l) => l.layout === picked) ? picked : first;
  const [source, setSource] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const listId = useId();
  const sourceId = useId();
  const others = layouts.filter((l) => l.layout !== selected);
  const sourceName = others.some((l) => l.layout === source) ? source : (others[0]?.layout ?? "");

  const copy = async () => {
    const from = layouts.find((l) => l.layout === sourceName);
    if (from === undefined || selected === null || busy) return;
    setBusy(true);
    setError(null);
    try {
      await session.runCommand("pagesetup", { layout: selected, ...importParams(from.page) });
      setNotice(t("Copied the page setup of {from} to {to}.", { from: from.layout, to: selected }));
      onChanged();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  const options: SelectOption[] = others.map((l) => ({ value: l.layout, label: l.layout }));

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title={t("Page Setup Manager")}
      description={t("Choose a layout and change how it is plotted.")}
      size="lg"
      footer={
        <>
          {error === null ? null : (
            <p role="alert" className="border-t border-panel-border px-5 py-2 text-ui text-danger">
              {error}
            </p>
          )}
          {notice === null ? null : (
            <p role="status" className="border-t border-panel-border px-5 py-2 text-ui text-text-dim">
              {notice}
            </p>
          )}
          <DialogFooter>
            <Button disabled={selected === null} onClick={() => selected !== null && onModify(selected)}>
              {t("Modify…")}
            </Button>
            <Button variant="primary" onClick={onClose}>
              {t("Close")}
            </Button>
          </DialogFooter>
        </>
      }
    >
      <div className="flex min-h-0 flex-col gap-3">
        {data === null ? (
          <p
            role={problem === null ? "status" : "alert"}
            className={problem === null ? "text-text-dim" : "text-danger"}
          >
            {problem ?? t("Loading…")}
          </p>
        ) : layouts.length === 0 ? (
          <p role="status" className="text-text-dim">
            {t("This drawing has no layouts. Add one from the layout tabs to give it a page setup.")}
          </p>
        ) : (
          <div
            role="listbox"
            aria-label={t("Layouts")}
            id={listId}
            className="flex max-h-72 flex-col overflow-auto rounded-bc border border-panel-border bg-field"
          >
            {layouts.map((l) => {
              const on = l.layout === selected;
              return (
                <button
                  key={l.layout}
                  type="button"
                  role="option"
                  aria-selected={on}
                  onClick={() => setSelected(l.layout)}
                  onDoubleClick={() => onModify(l.layout)}
                  className={cx(
                    "flex min-h-(--bc-control-height) flex-col items-start gap-px px-3 py-1.5 text-start text-ui",
                    on ? "bg-accent text-text-on-accent" : "hover:bg-control-hover",
                  )}
                >
                  <span className="font-medium">
                    {l.layout}
                    {l.layout === current ? ` ${t("(current)")}` : ""}
                  </span>
                  <span className={cx("text-xs", on ? "" : "text-text-dim")}>
                    {describePage(l.page, { ...(data?.units ?? DEFAULT_UNITS), paperMm: l.page.paperMm }, t)}
                  </span>
                </button>
              );
            })}
          </div>
        )}
        {others.length === 0 || selected === null ? null : (
          <FieldGroup legend={t("Use another layout's page setup")}>
            <Field label={t("Copy from")} htmlFor={sourceId}>
              <Select id={sourceId} value={sourceName} onValueChange={setSource} options={options} />
            </Field>
            <div>
              <Button disabled={busy} onClick={() => void copy()}>
                {t("Copy to {name}", { name: selected })}
              </Button>
            </div>
          </FieldGroup>
        )}
      </div>
    </Dialog>
  );
}

// ---------- the form ----------

function PageSetupForm({
  data,
  entry,
  onClose,
  onCloseAll,
}: {
  data: SetupData;
  entry: LayoutPage;
  onClose: () => void;
  onCloseAll: () => void;
}) {
  const { t } = useI18n();
  const session = useEngineSession();
  const units: UnitContext = { ...data.units, paperMm: entry.page.paperMm };
  const [devicePapers, setDevicePapers] = useState<DevicePaper[]>([]);
  const [baseline, setBaseline] = useState<PageValues>(() => valuesFromPage(entry.page, units, []));
  const [values, setValues] = useState<PageValues>(baseline);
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
    const fresh = valuesFromPage(page, { ...units, paperMm: page.paperMm }, devicePapers);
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
    ...data.tables.map((x) => ({ value: x.name, label: x.name })),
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
    const pick = same ?? papers[0];
    setDevicePapers(papers);
    set(pick === undefined ? { device } : { device, paper: pick.name });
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

  return (
    <DialogFrame
      title={t("Page Setup: {name}", { name: entry.layout })}
      description={t("Set the plotter, paper, scale and plot style table of this layout.")}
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
            <p className="text-ui text-text-dim">
              {t("A layout plots its whole sheet. To plot part of model space, use the Plot dialog.")}
            </p>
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
            <Checkbox checked={values.lineweights} onCheckedChange={(c) => set({ lineweights: c === true })}>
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
  );
}
