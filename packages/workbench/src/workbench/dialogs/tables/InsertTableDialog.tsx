import { Checkbox, Field, FieldGroup, Input, Select } from "@bidcad/ui-kit";
import { useId, useState } from "react";
import { type EngineSession, useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { errorText } from "../common/errors.ts";
import { Loaded } from "../common/Loaded.tsx";
import { NumberInput } from "../common/NumberInput.tsx";
import { OptionalNumberInput } from "../common/OptionalNumberInput.tsx";
import { PointFields } from "../common/PointFields.tsx";
import { usePick } from "../common/pick.tsx";
import { useEngineLoad } from "../common/useEngineLoad.ts";
import {
  DEFAULT_TABLE,
  TABLE_LIMITS,
  type TableSettings,
  type TableStyleList,
  tableParams,
  tableStylesFromEngine,
} from "./model.ts";

async function loadStyles(session: EngineSession): Promise<TableStyleList> {
  return tableStylesFromEngine(await session.runCommand("tablestyle", {}));
}

/** Insert Table: the table style, the numbers of columns and data rows and where to put it. OK sends TABLE. */
export function InsertTableDialog({ onClose }: { onClose: () => void }) {
  const { t } = useI18n();
  const { state } = useEngineLoad(loadStyles);
  return (
    <Loaded
      state={state}
      frame={{
        title: t("Insert Table"),
        description: t("Choose the style and size of a new table."),
        size: "lg",
        onClose,
      }}
    >
      {(styles) => <TableForm styles={styles} onClose={onClose} />}
    </Loaded>
  );
}

function TableForm({ styles, onClose }: { styles: TableStyleList; onClose: () => void }) {
  const { t, tp } = useI18n();
  const session = useEngineSession();
  const pick = usePick();
  const [settings, setSettings] = useState<TableSettings>({ ...DEFAULT_TABLE, style: styles.current });
  const [onScreen, setOnScreen] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const ids = {
    style: useId(),
    cols: useId(),
    rows: useId(),
    cw: useId(),
    rh: useId(),
    title: useId(),
    header: useId(),
  };
  const edit = (patch: Partial<TableSettings>) => setSettings((s) => ({ ...s, ...patch }));

  const apply = async () => {
    try {
      let at: readonly [number, number] = settings.point;
      if (onScreen) {
        const outcome = await pick.start({
          mode: "point",
          message: t("Specify the insertion point of the table."),
        });
        const point = outcome?.points[0];
        if (point === undefined) throw new Error(t("The table was cancelled."));
        at = point;
      }
      // The engine builds a table with the current table style: choose it first.
      if (settings.style !== styles.current) {
        await session.runCommand("tablestyle", { name: settings.style, current: true });
      }
      await session.runCommand("table", tableParams(settings, at));
      setNotice(null);
    } catch (e) {
      setNotice(errorText(e));
      throw e;
    }
  };

  return (
    <>
      {pick.bar}
      {pick.picking ? null : (
        <DialogFrame
          title={t("Insert Table")}
          description={t("Choose the style and size of a new table.")}
          size="lg"
          bodyClassName="h-[430px] max-h-[75vh] px-5 py-4"
          onClose={onClose}
          onApply={apply}
        >
          <div className="grid min-h-0 flex-1 grid-cols-[1fr_240px] gap-4">
            <div className="flex min-h-0 flex-col gap-3 overflow-auto">
              <FieldGroup legend={t("Table style")}>
                <Field label={t("Style")} htmlFor={ids.style}>
                  <Select
                    id={ids.style}
                    value={settings.style}
                    onValueChange={(style) => edit({ style })}
                    options={styles.styles.map((s) => ({ value: s.name, label: s.name }))}
                  />
                </Field>
              </FieldGroup>
              <FieldGroup legend={t("Columns and rows")}>
                <Field label={t("Columns")} htmlFor={ids.cols}>
                  <NumberInput
                    id={ids.cols}
                    integer
                    min={TABLE_LIMITS.columns.min}
                    max={TABLE_LIMITS.columns.max}
                    value={settings.columns}
                    onValueChange={(columns) => edit({ columns })}
                  />
                </Field>
                <Field label={t("Data rows")} htmlFor={ids.rows}>
                  <NumberInput
                    id={ids.rows}
                    integer
                    min={TABLE_LIMITS.rows.min}
                    max={TABLE_LIMITS.rows.max}
                    value={settings.rows}
                    onValueChange={(rows) => edit({ rows })}
                  />
                </Field>
                <Field label={t("Column width")} htmlFor={ids.cw}>
                  <OptionalNumberInput
                    id={ids.cw}
                    min={0}
                    value={settings.columnWidth}
                    placeholder={t("Automatic")}
                    onValueChange={(columnWidth) => edit({ columnWidth })}
                  />
                </Field>
                <Field label={t("Row height")} htmlFor={ids.rh}>
                  <OptionalNumberInput
                    id={ids.rh}
                    min={0}
                    value={settings.rowHeight}
                    placeholder={t("Automatic")}
                    onValueChange={(rowHeight) => edit({ rowHeight })}
                  />
                </Field>
              </FieldGroup>
              <FieldGroup legend={t("Title and header")}>
                <Checkbox checked={settings.title} onCheckedChange={(c) => edit({ title: c === true })}>
                  {t("Title row")}
                </Checkbox>
                <Input
                  id={ids.title}
                  aria-label={t("Title text")}
                  placeholder={t("Title text")}
                  disabled={!settings.title}
                  value={settings.titleText}
                  onChange={(event) => edit({ titleText: event.target.value })}
                />
                <Checkbox checked={settings.header} onCheckedChange={(c) => edit({ header: c === true })}>
                  {t("Header row")}
                </Checkbox>
                <Input
                  id={ids.header}
                  aria-label={t("Header cells, separated by commas")}
                  placeholder={t("Header cells, separated by commas")}
                  disabled={!settings.header}
                  value={settings.headerText}
                  onChange={(event) => edit({ headerText: event.target.value })}
                />
              </FieldGroup>
            </div>
            <div className="flex min-h-0 flex-col gap-3 overflow-auto">
              <FieldGroup legend={t("Insertion point")}>
                <Checkbox checked={onScreen} onCheckedChange={(c) => setOnScreen(c === true)}>
                  {t("Specify on-screen")}
                </Checkbox>
                <PointFields
                  label={t("Insertion point coordinates")}
                  value={settings.point}
                  disabled={onScreen}
                  onChange={(point) => edit({ point })}
                  pick={pick}
                  message={t("Specify the insertion point of the table.")}
                />
              </FieldGroup>
              <FieldGroup legend={t("Preview")}>
                <TablePreview settings={settings} />
                <p className="text-ui text-text-dim" aria-live="polite">
                  {t("{columns} by {rows}", {
                    columns: tp("{n} column|{n} columns", settings.columns),
                    rows: tp("{n} data row|{n} data rows", settings.rows),
                  })}
                </p>
              </FieldGroup>
              {notice === null ? null : (
                <p role="alert" className="text-danger">
                  {notice}
                </p>
              )}
            </div>
          </div>
        </DialogFrame>
      )}
    </>
  );
}

/** The shape of the table: its rows and columns drawn to scale of the preview box (a long table shows its first rows). */
function TablePreview({ settings }: { settings: TableSettings }) {
  const { t } = useI18n();
  const extra = (settings.title ? 1 : 0) + (settings.header ? 1 : 0);
  const columns = Math.min(Math.max(settings.columns, 1), 12);
  const rows = Math.min(Math.max(settings.rows, 0) + extra, 12);
  const width = 200;
  const height = 120;
  const cw = width / columns;
  const rh = height / Math.max(rows, 1);
  // The positions of the lines between rows and between columns.
  const rowLines = Array.from({ length: Math.max(rows - 1, 0) }, (_, i) => (i + 1) * rh);
  const columnLines = Array.from({ length: Math.max(columns - 1, 0) }, (_, i) => (i + 1) * cw);
  return (
    <svg
      role="img"
      aria-label={t("Sketch of the table")}
      viewBox={`-2 -2 ${width + 4} ${height + 4}`}
      className="h-28 w-full text-text-dim"
    >
      <rect x="0" y="0" width={width} height={height} fill="none" stroke="currentColor" />
      {rowLines.map((y) => (
        <line key={`r${y}`} x1="0" x2={width} y1={y} y2={y} stroke="currentColor" />
      ))}
      {columnLines.map((x) => (
        <line key={`c${x}`} y1={settings.title ? rh : 0} y2={height} x1={x} x2={x} stroke="currentColor" />
      ))}
    </svg>
  );
}
