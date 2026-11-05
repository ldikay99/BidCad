// biome-ignore-all lint/a11y/useFocusableInteractive: the style list is one tab stop (roving tabindex on the selected row); the swatch inside a row is reached by its own button.
import type { JsonValue } from "@bidcad/engine-client";
import {
  Button,
  Checkbox,
  ColorSwatchButton,
  type ColorValue,
  Combobox,
  colorToCss,
  cx,
  Dialog,
  DialogFooter,
  Field,
  FieldGroup,
  Input,
  parseHex,
  Radio,
  RadioGroup,
  rgbColor,
  Select,
  type SelectOption,
} from "@bidcad/ui-kit";
import { useVirtualizer } from "@tanstack/react-virtual";
import { type ChangeEvent, type KeyboardEvent, useEffect, useId, useRef, useState } from "react";
import { useEngineSession, useEngineState, useFileActions } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { errorText } from "../common/errors.ts";
import { asObject, str } from "../common/json.ts";
import { useColorPickerLabels } from "../pickers/colorLabels.ts";
import { useRecentColors } from "../pickers/recentColors.ts";
import {
  END_STYLES,
  type EndStyle,
  FILL_STYLES,
  type FillStyle,
  indexOfStyle,
  JOIN_STYLES,
  type JoinStyle,
  type LayoutTable,
  LINEWEIGHTS_MM,
  parseIndex,
  parseLayoutTables,
  parseMode,
  parseScreening,
  parseSummary,
  parseTable,
  parseTables,
  parseWarnings,
  penOfIndex,
  type StyleMode,
  type StylePatch,
  type StyleRow,
  setParams,
  stem,
  type TableDetail,
  type TableSummary,
  validStyleName,
  validTableName,
} from "./model.ts";

const ROW_HEIGHT = 36;
const OBJECT = "object";

/** `0.25` as `0.25 mm`. */
const mmText = (mm: number) => `${mm.toFixed(2)} mm`;

/**
 * Plot Style Tables (STYLESMANAGER, File > Plot Styles…, Format > Plot Style…): the tables of pens a plot
 * can use. Pick a table, pick a pen and change its colour, lineweight, linetype, screening, end, join and
 * fill; every change is one `stylesmanager` command and shows at once (the drawing keeps its own copy of a
 * built-in table the first time it is edited). New tables, copies, deletion and files are commands too.
 */
export function PlotStylesDialog({ onClose, table }: { onClose: () => void; table?: string | undefined }) {
  "use no memo"; // `useVirtualizer` returns a stable object that changes inside: memoized rows would not scroll.
  const { t } = useI18n();
  const session = useEngineSession();
  const files = useFileActions();
  const linetypes = useEngineState((s) => s.linetypes);
  const labels = useColorPickerLabels();
  const recent = useRecentColors((s) => s.colors);
  const remember = useRecentColors((s) => s.remember);
  const [tables, setTables] = useState<TableSummary[] | null>(null);
  const [selectedTable, setSelectedTable] = useState<string | null>(table ?? null);
  const [detail, setDetail] = useState<TableDetail | null>(null);
  const [selectedStyle, setSelectedStyle] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const [newName, setNewName] = useState("");
  const [newKind, setNewKind] = useState<"colorDependent" | "named">("colorDependent");
  const [copyFrom, setCopyFrom] = useState(OBJECT);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [layouts, setLayouts] = useState<LayoutTable[]>([]);
  const [mode, setMode] = useState<StyleMode>("colorDependent");
  /** A copy or a rename of the table shown, asking for the new name. */
  const [renaming, setRenaming] = useState<{ kind: "copy" | "rename"; text: string } | null>(null);
  const [indexText, setIndexText] = useState("");
  const [styleName, setStyleName] = useState("");
  const [screeningText, setScreeningText] = useState("");
  const scrollRef = useRef<HTMLDivElement>(null);
  const fileInput = useRef<HTMLInputElement>(null);
  const ids = {
    table: useId(),
    list: useId(),
    screening: useId(),
    lineweight: useId(),
    linetype: useId(),
    end: useId(),
    join: useId(),
    fill: useId(),
    newName: useId(),
    newKind: useId(),
    copy: useId(),
    styleName: useId(),
    renameTo: useId(),
    index: useId(),
  };

  const call = (params: Record<string, JsonValue>) => session.runCommand("stylesmanager", params);

  const loadTables = async (): Promise<TableSummary[]> => {
    const answer = await call({ action: "list" });
    const list = parseTables(answer);
    setTables(list);
    setLayouts(parseLayoutTables(answer));
    setMode(parseMode(answer));
    return list;
  };

  // The list of tables, once; the first one (or the one asked for) is shown.
  // biome-ignore lint/correctness/useExhaustiveDependencies: once, when the dialog opens.
  useEffect(() => {
    let cancelled = false;
    loadTables().then(
      (list) => {
        if (cancelled) return;
        setSelectedTable((cur) =>
          cur !== null && list.some((x) => x.name === cur) ? cur : (list[0]?.name ?? null),
        );
      },
      (e: unknown) => {
        if (!cancelled) setError(errorText(e));
      },
    );
    return () => {
      cancelled = true;
    };
  }, []);

  // The table chosen.
  // biome-ignore lint/correctness/useExhaustiveDependencies: `call` is rebuilt every render; the table name is the trigger.
  useEffect(() => {
    if (selectedTable === null) return;
    let cancelled = false;
    call({ action: "get", name: selectedTable }).then(
      (v) => {
        if (cancelled) return;
        const d = parseTable(v);
        setDetail(d);
        setSelectedStyle((cur) =>
          cur !== null && d.rows.some((r) => r.name === cur) ? cur : (d.rows[0]?.name ?? null),
        );
        setConfirmDelete(false);
      },
      (e: unknown) => {
        if (!cancelled) setError(errorText(e));
      },
    );
    return () => {
      cancelled = true;
    };
  }, [selectedTable]);

  const rows = detail?.rows ?? [];
  const row = rows.find((r) => r.name === selectedStyle) ?? null;
  const virtualizer = useVirtualizer({
    count: rows.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => ROW_HEIGHT,
    overscan: 8,
  });
  const activeIndex = rows.findIndex((r) => r.name === selectedStyle);

  // The screening field follows the pen shown.
  // biome-ignore lint/correctness/useExhaustiveDependencies: only a change of pen or of its stored value resets the text.
  useEffect(() => {
    setScreeningText(row === null ? "" : String(row.screening));
  }, [row?.name, row?.screening]);

  const run = async (work: () => Promise<void>) => {
    if (busy) return;
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      await work();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  /** Applies `patch` to the pen shown: one command, whose answer is the table as it now is. */
  const edit = (patch: StylePatch, style: StyleRow | null = row) => {
    if (detail === null || style === null) return;
    void run(async () => {
      const answer = await call(setParams(detail.name, style.name, patch));
      const next = parseTable(answer);
      setDetail(next);
      // A built-in table is now kept in the drawing: the list says so.
      await loadTables();
      setSelectedTable(next.name);
    });
  };

  const handleKeys = (event: KeyboardEvent<HTMLDivElement>) => {
    if (rows.length === 0) return;
    let next = activeIndex;
    if (event.key === "ArrowDown") next = Math.min(rows.length - 1, activeIndex + 1);
    else if (event.key === "ArrowUp") next = Math.max(0, activeIndex - 1);
    else if (event.key === "Home") next = 0;
    else if (event.key === "End") next = rows.length - 1;
    else if (event.key === "PageDown") next = Math.min(rows.length - 1, activeIndex + 10);
    else if (event.key === "PageUp") next = Math.max(0, activeIndex - 10);
    else return;
    event.preventDefault();
    const target = rows[next];
    if (target !== undefined) {
      setSelectedStyle(target.name);
      virtualizer.scrollToIndex(next);
    }
  };

  const createTable = () => {
    if (tables === null || !validTableName(newName, tables)) return;
    void run(async () => {
      const params: Record<string, JsonValue> = { action: "new", name: newName.trim() };
      if (copyFrom === OBJECT) params.kind = newKind;
      else params.from = copyFrom;
      const made = parseSummary(await call(params));
      await loadTables();
      setCreating(false);
      setNewName("");
      setSelectedTable(made.name);
    });
  };

  const deleteTable = () => {
    if (detail === null) return;
    void run(async () => {
      await call({ action: "delete", name: detail.name });
      const list = await loadTables();
      setConfirmDelete(false);
      setDetail(null);
      setSelectedTable(list[0]?.name ?? null);
    });
  };

  /** Copy or rename the table shown, as asked in the name field. */
  const confirmRename = () => {
    if (renaming === null || detail === null || tables === null) return;
    if (!validTableName(renaming.text, tables)) return;
    const { kind, text } = renaming;
    const from = detail.name;
    void run(async () => {
      const made = parseSummary(await call({ action: kind, name: from, to: text.trim() }));
      await loadTables();
      setRenaming(null);
      setSelectedTable(made.name);
      setNotice(
        kind === "copy"
          ? t("Copied {from} to {to}.", { from, to: made.name })
          : t("Renamed {from} to {to}.", { from, to: made.name }),
      );
    });
  };

  /** Give a layout's page setup a plot style table (`None` for no table). */
  const assign = (layout: string, table: string) => {
    void run(async () => {
      const answer = await call({ action: "assign", name: table, layout });
      await loadTables();
      const warnings = parseWarnings(answer);
      setNotice(
        [
          t("{layout} plots with {table}.", { layout, table: table === "None" ? t("no table") : table }),
          ...warnings,
        ].join(" "),
      );
    });
  };

  /** Switch the drawing's plot style mode. */
  const changeMode = (next: StyleMode) => {
    if (next === mode) return;
    void run(async () => {
      const answer = await call({ action: "mode", mode: next });
      await loadTables();
      setNotice(parseWarnings(answer).join(" ") || null);
    });
  };

  /** Show the pen of an index colour (colour-dependent tables). */
  const goToIndex = () => {
    const n = parseIndex(indexText);
    if (n === null) return;
    const pen = penOfIndex(rows, n);
    if (pen === undefined) {
      setError(t("This table has no pen for index color {n}.", { n }));
      return;
    }
    setError(null);
    setSelectedStyle(pen.name);
    virtualizer.scrollToIndex(rows.indexOf(pen));
  };

  const saveFile = () => {
    if (detail === null) return;
    void run(async () => {
      const answer = asObject(await call({ action: "save", name: detail.name }));
      const name = `${stem(detail.name)}.json`;
      files.downloadExport(new Blob([str(answer.text)], { type: "application/json" }), name);
      setNotice(t("Saved {name}.", { name }));
    });
  };

  const loadFile = (event: ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0];
    event.target.value = "";
    if (file === undefined) return;
    void run(async () => {
      const text = await file.text();
      let answer: JsonValue;
      try {
        answer = await call({ action: "load", text });
      } catch {
        // A file without a name of its own is named after the file.
        answer = await call({ action: "load", text, name: file.name.replace(/\.[^.]*$/, "") });
      }
      const made = parseSummary(answer);
      await loadTables();
      setSelectedTable(made.name);
    });
  };

  const tableOptions: SelectOption[] = (tables ?? []).map((x) => ({
    value: x.name,
    label: x.builtin
      ? t("{name} (built in)", { name: x.name })
      : x.inDrawing
        ? t("{name} (in this drawing)", { name: x.name })
        : x.name,
  }));
  const lineweightOptions: SelectOption[] = [
    { value: OBJECT, label: t("Use object lineweight") },
    ...LINEWEIGHTS_MM.map((mm) => ({
      value: String(mm),
      label: mm === 0 ? t("0.00 mm (thinnest)") : mmText(mm),
    })),
  ];
  if (row?.lineweight != null && !LINEWEIGHTS_MM.includes(row.lineweight)) {
    lineweightOptions.push({ value: String(row.lineweight), label: mmText(row.lineweight) });
  }
  const linetypeOptions = [
    { value: OBJECT, label: t("Use object linetype") },
    ...linetypes.map((name) => ({ value: name, label: name })),
  ];
  const endLabels: Record<EndStyle, string> = {
    object: t("Use object end style"),
    butt: t("Butt"),
    square: t("Square"),
    round: t("Round"),
    diamond: t("Diamond"),
  };
  const joinLabels: Record<JoinStyle, string> = {
    object: t("Use object join style"),
    miter: t("Miter"),
    bevel: t("Bevel"),
    round: t("Round"),
    diamond: t("Diamond"),
  };
  const fillLabels: Record<FillStyle, string> = {
    object: t("Use object fill style"),
    solid: t("Solid"),
    checkerboard: t("Checkerboard"),
    crosshatch: t("Crosshatch"),
    diamonds: t("Diamonds"),
    horizontalBars: t("Horizontal bars"),
    slantLeft: t("Slant left"),
    slantRight: t("Slant right"),
    squareDots: t("Square dots"),
    verticalBars: t("Vertical bars"),
  };

  const colorValue = (hex: string | null): ColorValue => {
    const rgb = hex === null ? null : parseHex(hex);
    return rgb === null ? { kind: "bylayer" } : rgbColor(rgb);
  };
  const penLabels = { ...labels, byLayer: t("Use object color") };
  const commitColor = (style: StyleRow, value: ColorValue) => {
    if (value.kind === "rgb" || value.kind === "index") remember(value);
    const css = value.kind === "bylayer" || value.kind === "byblock" ? null : colorToCss(value);
    edit({ color: css }, style);
  };
  const swatch = (style: StyleRow, small: boolean, tabIndex?: number) => (
    <ColorSwatchButton
      label={t("Pen color of {name}", { name: style.name })}
      value={colorValue(style.color)}
      {...(style.color === null ? { valueText: t("Use object color") } : {})}
      recent={recent}
      labels={penLabels}
      closeLabel={t("Close")}
      allowByLayer
      allowByBlock={false}
      size={small ? "sm" : "md"}
      disabled={busy}
      {...(tabIndex === undefined ? {} : { tabIndex })}
      onCommit={(value) => commitColor(style, value)}
    />
  );

  const named = detail?.kind === "named";
  const canDelete = detail?.inDrawing === true;

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title={t("Plot Style Tables")}
      description={t("Choose a plot style table and edit the pens it prints with.")}
      size="xl"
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
            <Button variant="primary" onClick={onClose}>
              {t("Close")}
            </Button>
          </DialogFooter>
        </>
      }
    >
      <div className="flex min-h-0 flex-col gap-3">
        <div className="flex flex-wrap items-end gap-2">
          <Field label={t("Plot style table")} htmlFor={ids.table} className="min-w-0 flex-1 basis-64">
            <Select
              id={ids.table}
              value={selectedTable ?? ""}
              disabled={busy || tables === null}
              onValueChange={(v) => setSelectedTable(v)}
              options={tableOptions}
            />
          </Field>
          <div className="flex flex-wrap gap-2">
            <Button disabled={busy || tables === null} onClick={() => setCreating((c) => !c)}>
              {t("New Table…")}
            </Button>
            <Button
              disabled={busy || detail === null}
              onClick={() =>
                setRenaming({ kind: "copy", text: detail === null ? "" : `${stem(detail.name)} copy` })
              }
            >
              {t("Copy…")}
            </Button>
            <Button
              disabled={busy || !canDelete}
              onClick={() => setRenaming({ kind: "rename", text: detail === null ? "" : stem(detail.name) })}
            >
              {t("Rename…")}
            </Button>
            <Button disabled={busy || detail === null} onClick={saveFile}>
              {t("Save to File")}
            </Button>
            <Button disabled={busy} onClick={() => fileInput.current?.click()}>
              {t("Load from File…")}
            </Button>
            <input
              ref={fileInput}
              type="file"
              accept=".json,.ctb,.stb,application/json"
              hidden
              aria-label={t("Plot style table file")}
              onChange={loadFile}
            />
            {confirmDelete ? (
              <>
                <Button variant="primary" disabled={busy} onClick={deleteTable}>
                  {t("Delete the Table")}
                </Button>
                <Button onClick={() => setConfirmDelete(false)}>{t("Keep It")}</Button>
              </>
            ) : (
              <Button disabled={busy || !canDelete} onClick={() => setConfirmDelete(true)}>
                {t("Delete Table")}
              </Button>
            )}
          </div>
        </div>
        {detail === null ? null : (
          <p className="text-ui text-text-dim">
            {detail.kind === "named"
              ? t("Named table: pens are picked by name, for objects and layers.")
              : t("Color-dependent table: the pen of each index color prints that color.")}
            {detail.builtin ? ` ${t("Editing it makes a copy in this drawing.")}` : ""}
            {!detail.builtin && !detail.inDrawing ? ` ${t("Editing it makes a copy in this drawing.")}` : ""}
          </p>
        )}
        {creating && tables !== null ? (
          <FieldGroup legend={t("New plot style table")}>
            <Field
              label={t("Name")}
              htmlFor={ids.newName}
              error={
                newName.trim() !== "" && !validTableName(newName, tables)
                  ? t(
                      "Use a name that is not taken, without slashes, colons, quotes or * ? < > | characters.",
                    )
                  : null
              }
            >
              <Input
                id={ids.newName}
                value={newName}
                spellCheck={false}
                onChange={(e) => setNewName(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") {
                    e.preventDefault();
                    createTable();
                  }
                }}
              />
            </Field>
            <Field label={t("Copy of")} htmlFor={ids.copy}>
              <Select
                id={ids.copy}
                value={copyFrom}
                onValueChange={setCopyFrom}
                options={[{ value: OBJECT, label: t("An empty table") }, ...tableOptions]}
              />
            </Field>
            {copyFrom === OBJECT ? (
              <Field label={t("Type")} htmlFor={ids.newKind}>
                <Select
                  id={ids.newKind}
                  value={newKind}
                  onValueChange={(v) => setNewKind(v === "named" ? "named" : "colorDependent")}
                  options={[
                    { value: "colorDependent", label: t("Color-dependent (.ctb)") },
                    { value: "named", label: t("Named (.stb)") },
                  ]}
                />
              </Field>
            ) : null}
            <div className="flex gap-2">
              <Button
                variant="primary"
                disabled={busy || !validTableName(newName, tables)}
                onClick={createTable}
              >
                {t("Create")}
              </Button>
              <Button onClick={() => setCreating(false)}>{t("Cancel")}</Button>
            </div>
          </FieldGroup>
        ) : null}
        {renaming === null || tables === null ? null : (
          <FieldGroup
            legend={
              renaming.kind === "copy" ? t("Copy the plot style table") : t("Rename the plot style table")
            }
          >
            <Field
              label={t("New name")}
              htmlFor={ids.renameTo}
              error={
                renaming.text.trim() !== "" &&
                !validTableName(
                  renaming.text,
                  renaming.kind === "rename" ? tables.filter((x) => x.name !== detail?.name) : tables,
                )
                  ? t(
                      "Use a name that is not taken, without slashes, colons, quotes or * ? < > | characters.",
                    )
                  : null
              }
            >
              <Input
                id={ids.renameTo}
                value={renaming.text}
                spellCheck={false}
                onChange={(e) => setRenaming({ ...renaming, text: e.target.value })}
                onKeyDown={(e) => {
                  if (e.key === "Enter") {
                    e.preventDefault();
                    confirmRename();
                  }
                }}
              />
            </Field>
            <div className="flex gap-2">
              <Button
                variant="primary"
                disabled={busy || !validTableName(renaming.text, tables)}
                onClick={confirmRename}
              >
                {renaming.kind === "copy" ? t("Copy") : t("Rename")}
              </Button>
              <Button onClick={() => setRenaming(null)}>{t("Cancel")}</Button>
            </div>
          </FieldGroup>
        )}
        <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
          <FieldGroup legend={t("Plot style mode")}>
            <RadioGroup
              aria-label={t("Plot style mode")}
              value={mode}
              disabled={busy || tables === null}
              onValueChange={(v) => changeMode(v === "named" ? "named" : "colorDependent")}
            >
              <Radio value="colorDependent">{t("Color-dependent (.ctb)")}</Radio>
              <Radio value="named">{t("Named (.stb)")}</Radio>
            </RadioGroup>
          </FieldGroup>
          <FieldGroup legend={t("Plot style table of each layout")}>
            {layouts.length === 0 ? (
              <p className="text-ui text-text-dim">{t("This drawing has no layouts.")}</p>
            ) : (
              layouts.map((l) => (
                <Field key={l.layout} label={l.layout} htmlFor={`${ids.table}-${l.layout}`}>
                  <Select
                    id={`${ids.table}-${l.layout}`}
                    value={l.table}
                    disabled={busy || tables === null}
                    onValueChange={(table) => assign(l.layout, table)}
                    options={[
                      { value: "None", label: t("None") },
                      ...(tables ?? []).map((x) => ({ value: x.name, label: x.name })),
                      ...(l.table !== "None" && !(tables ?? []).some((x) => x.name === l.table)
                        ? [{ value: l.table, label: l.table }]
                        : []),
                    ]}
                  />
                </Field>
              ))
            )}
          </FieldGroup>
        </div>
        <div className="grid min-h-0 grid-cols-1 gap-3 md:grid-cols-[minmax(0,2fr)_minmax(0,3fr)]">
          <div className="flex min-w-0 flex-col gap-1">
            <span id={`${ids.list}-label`} className="text-ui text-text-dim">
              {t("Pens ({count})", { count: rows.length })}
            </span>
            <div
              ref={scrollRef}
              role="listbox"
              aria-labelledby={`${ids.list}-label`}
              aria-activedescendant={selectedStyle === null ? undefined : `${ids.list}-${activeIndex}`}
              tabIndex={0}
              onKeyDown={handleKeys}
              className="h-56 overflow-auto rounded-bc border border-panel-border bg-field md:h-80"
            >
              <div className="relative w-full" style={{ height: virtualizer.getTotalSize() }}>
                {virtualizer.getVirtualItems().map((item) => {
                  const r = rows[item.index];
                  if (r === undefined) return null;
                  const selected = r.name === selectedStyle;
                  return (
                    // biome-ignore lint/a11y/useKeyWithClickEvents: the list handles the keys.
                    <div
                      key={r.name}
                      id={`${ids.list}-${item.index}`}
                      role="option"
                      data-pen={r.name}
                      aria-selected={selected}
                      onClick={() => setSelectedStyle(r.name)}
                      className={cx(
                        "absolute inset-x-0 flex items-center gap-2 px-2 text-ui",
                        selected ? "bg-accent text-text-on-accent" : "hover:bg-control-hover",
                      )}
                      style={{ top: item.start, height: ROW_HEIGHT }}
                    >
                      {swatch(r, true, -1)}
                      <span className="min-w-0 flex-1 truncate">{r.name}</span>
                      <span className={cx("shrink-0 text-xs", selected ? "" : "text-text-dim")}>
                        {r.lineweight === null ? t("Object") : mmText(r.lineweight)}
                      </span>
                    </div>
                  );
                })}
              </div>
            </div>
            {detail !== null && !named ? (
              <div className="flex items-end gap-2">
                <Field label={t("Go to index color (1-255)")} htmlFor={ids.index} className="min-w-0 flex-1">
                  <Input
                    id={ids.index}
                    inputMode="numeric"
                    value={indexText}
                    aria-invalid={indexText.trim() !== "" && parseIndex(indexText) === null}
                    onChange={(e) => setIndexText(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") {
                        e.preventDefault();
                        goToIndex();
                      }
                    }}
                  />
                </Field>
                <Button disabled={parseIndex(indexText) === null} onClick={goToIndex}>
                  {t("Go")}
                </Button>
              </div>
            ) : null}
            {named ? (
              <div className="flex items-end gap-2">
                <Field label={t("New pen")} htmlFor={ids.styleName} className="min-w-0 flex-1">
                  <Input
                    id={ids.styleName}
                    value={styleName}
                    spellCheck={false}
                    onChange={(e) => setStyleName(e.target.value)}
                  />
                </Field>
                <Button
                  disabled={busy || !validStyleName(styleName, rows)}
                  onClick={() => {
                    const name = styleName.trim();
                    if (detail === null) return;
                    void run(async () => {
                      const next = parseTable(await call(setParams(detail.name, name, {})));
                      setDetail(next);
                      setSelectedStyle(name);
                      setStyleName("");
                      await loadTables();
                    });
                  }}
                >
                  {t("Add")}
                </Button>
              </div>
            ) : null}
          </div>
          <div className="flex min-w-0 flex-col gap-3">
            {row === null ? (
              <p role="status" className="text-text-dim">
                {tables === null || (selectedTable !== null && detail === null)
                  ? t("Loading…")
                  : t("Choose a pen to edit it.")}
              </p>
            ) : (
              <FieldGroup legend={row.name}>
                {indexOfStyle(row) === null ? null : (
                  <p className="text-ui text-text-dim">
                    {t("Applies to objects drawn in index color {n}.", { n: indexOfStyle(row) ?? 0 })}
                  </p>
                )}
                <Field label={t("Pen color")}>
                  <div className="flex items-center gap-2">
                    {swatch(row, false)}
                    <span className="text-ui text-text-dim">
                      {row.color === null ? t("Use object color") : row.color}
                    </span>
                  </div>
                </Field>
                <Checkbox
                  checked={row.grayscale}
                  disabled={busy}
                  onCheckedChange={(c) => edit({ grayscale: c === true })}
                >
                  {t("Print in shades of gray")}
                </Checkbox>
                <Field label={t("Screening (%)")} htmlFor={ids.screening}>
                  <Input
                    id={ids.screening}
                    inputMode="numeric"
                    value={screeningText}
                    disabled={busy}
                    aria-invalid={parseScreening(screeningText) === null}
                    onChange={(e) => setScreeningText(e.target.value)}
                    onBlur={() => {
                      const n = parseScreening(screeningText);
                      if (n === null) setScreeningText(String(row.screening));
                      else if (n !== row.screening) edit({ screening: n });
                    }}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") {
                        e.preventDefault();
                        const n = parseScreening(screeningText);
                        if (n !== null && n !== row.screening) edit({ screening: n });
                      }
                    }}
                  />
                </Field>
                <Field label={t("Lineweight")} htmlFor={ids.lineweight}>
                  <Select
                    id={ids.lineweight}
                    value={row.lineweight === null ? OBJECT : String(row.lineweight)}
                    disabled={busy}
                    onValueChange={(v) => edit({ lineweight: v === OBJECT ? null : Number(v) })}
                    options={lineweightOptions}
                  />
                </Field>
                <Field label={t("Linetype")} htmlFor={ids.linetype}>
                  <Combobox
                    id={ids.linetype}
                    value={row.linetype ?? t("Use object linetype")}
                    disabled={busy}
                    options={linetypeOptions.map((o) => ({
                      value: o.value === OBJECT ? t("Use object linetype") : o.value,
                      label: o.label,
                    }))}
                    openOnFocus
                    toggleLabel={t("Show linetypes")}
                    emptyText={t("No linetype matches.")}
                    onValueChange={() => undefined}
                    onCommit={(value) => {
                      const v = value.trim();
                      if (v === t("Use object linetype") || v === "") {
                        if (row.linetype !== null) edit({ linetype: null });
                      } else if (
                        v !== row.linetype &&
                        linetypes.some((l) => l.toLowerCase() === v.toLowerCase())
                      ) {
                        edit({ linetype: linetypes.find((l) => l.toLowerCase() === v.toLowerCase()) ?? v });
                      }
                    }}
                  />
                </Field>
                <Field label={t("Line end")} htmlFor={ids.end}>
                  <Select
                    id={ids.end}
                    value={row.end}
                    disabled={busy}
                    onValueChange={(v) => edit({ end: END_STYLES.find((x) => x === v) ?? "object" })}
                    options={END_STYLES.map((v) => ({ value: v, label: endLabels[v] }))}
                  />
                </Field>
                <Field label={t("Line join")} htmlFor={ids.join}>
                  <Select
                    id={ids.join}
                    value={row.join}
                    disabled={busy}
                    onValueChange={(v) => edit({ join: JOIN_STYLES.find((x) => x === v) ?? "object" })}
                    options={JOIN_STYLES.map((v) => ({ value: v, label: joinLabels[v] }))}
                  />
                </Field>
                <Field label={t("Fill")} htmlFor={ids.fill}>
                  <Select
                    id={ids.fill}
                    value={row.fill}
                    disabled={busy}
                    onValueChange={(v) => edit({ fill: FILL_STYLES.find((x) => x === v) ?? "object" })}
                    options={FILL_STYLES.map((v) => ({ value: v, label: fillLabels[v] }))}
                  />
                </Field>
                {named && row.name !== "Normal" ? (
                  <div>
                    <Button
                      disabled={busy}
                      onClick={() => {
                        if (detail === null) return;
                        void run(async () => {
                          const next = parseTable(
                            await call({ action: "set", name: detail.name, removeStyle: row.name }),
                          );
                          setDetail(next);
                          setSelectedStyle(next.rows[0]?.name ?? null);
                          await loadTables();
                        });
                      }}
                    >
                      {t("Remove This Pen")}
                    </Button>
                  </div>
                ) : null}
              </FieldGroup>
            )}
          </div>
        </div>
      </div>
    </Dialog>
  );
}
