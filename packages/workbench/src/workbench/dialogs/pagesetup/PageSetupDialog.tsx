import {
  Button,
  Checkbox,
  cx,
  Dialog,
  DialogFooter,
  Field,
  FieldGroup,
  Input,
  Select,
  type SelectOption,
} from "@bidcad/ui-kit";
import { type ChangeEvent, useId, useRef, useState } from "react";
import { type EngineSession, useEngineSession, useEngineState } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { errorText } from "../common/errors.ts";
import { asArray, asObject, num } from "../common/json.ts";
import { useEngineLoad } from "../common/useEngineLoad.ts";
import { readVars } from "../common/vars.ts";
import { describePage } from "./describe.ts";
import {
  base64Of,
  DEFAULT_UNITS,
  importParams,
  isModelSpace,
  type LayoutPage,
  MODEL_SPACE,
  type NamedSetup,
  type Page,
  parseDevices,
  parseSetupList,
  type SetupList,
  type UnitContext,
  validSetupName,
} from "./model.ts";
import { type FormData, PageSetupForm } from "./PageSetupForm.tsx";

/** Everything the manager and the editor need from the engine. */
interface SetupData extends FormData {
  list: SetupList;
}

async function loadSetup(session: EngineSession, _layouts: string): Promise<SetupData> {
  const [vars, devices, list] = await Promise.all([
    readVars(session, ["INSUNITS", "MEASUREMENT"]),
    session.runCommand("plottermanager", { action: "list" }),
    session.runCommand("pagesetup", { action: "list" }),
  ]);
  const parsed = parseSetupList(list);
  return {
    list: parsed,
    devices: parseDevices(devices),
    // The plot style tables the drawing can use: its own, then the built-in ones.
    tables: parsed.tables,
    units: { insunits: Math.trunc(num(vars.INSUNITS, 0)), measurement: Math.trunc(num(vars.MEASUREMENT, 1)) },
    current: parsed.current,
  };
}

/** The page setups of the spaces the manager lists: every layout, then model space. */
function spacesOf(list: SetupList): LayoutPage[] {
  return [...list.layouts, { layout: MODEL_SPACE, page: list.model }];
}

/**
 * Page Setup Manager (PAGESETUP, File > Page Setup Manager…): the page setup of every layout and of model
 * space, the drawing's named page setups (save one from a layout, set one current, rename, delete, import
 * from another drawing) and "Modify…" for one space, a form whose OK sends one `pagesetup` command. A
 * layout's setup can also be copied from another layout. `layout` opens the form of that space at once.
 */
export function PageSetupDialog({ onClose, layout }: { onClose: () => void; layout?: string | undefined }) {
  const layoutInfo = useEngineState((s) => s.layouts);
  const names = [...layoutInfo]
    .sort((a, b) => a.tabOrder - b.tabOrder)
    .map((l) => l.name)
    .filter((n) => !isModelSpace(n));
  const key = names.join("\n");
  const { state, reload } = useEngineLoad(loadSetup, key);
  const [editing, setEditing] = useState<string | null>(layout ?? null);
  /** The space selected in the list, kept while its form is open. */
  const [picked, setPicked] = useState<string | null>(null);
  const cameFromList = layout === undefined;
  const data = state.status === "ready" ? state.data : null;
  const entry = data === null ? undefined : spacesOf(data.list).find((l) => l.layout === editing);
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
      picked={picked}
      onPick={setPicked}
      onModify={(space) => {
        setPicked(space);
        setEditing(space);
      }}
      onClose={onClose}
      onChanged={reload}
    />
  );
}

// ---------- the list ----------

type Naming = { kind: "new" | "rename"; text: string } | null;

function PageSetupList({
  data,
  problem,
  picked,
  onPick,
  onModify,
  onClose,
  onChanged,
}: {
  /** `null` while the engine has not answered. */
  data: SetupData | null;
  problem: string | null;
  picked: string | null;
  onPick: (space: string) => void;
  onModify: (space: string) => void;
  onClose: () => void;
  onChanged: () => void;
}) {
  const { t } = useI18n();
  const session = useEngineSession();
  const spaces = data === null ? [] : spacesOf(data.list);
  const named = data?.list.named ?? [];
  const current = data?.list.current ?? MODEL_SPACE;
  const first =
    spaces.find((l) => l.layout.toLowerCase() === current.toLowerCase())?.layout ?? spaces[0]?.layout;
  const selected = picked !== null && spaces.some((l) => l.layout === picked) ? picked : (first ?? null);
  const [pickedNamed, setPickedNamed] = useState<string | null>(null);
  const selectedNamed = named.find((n) => n.name === pickedNamed) ?? named[0] ?? null;
  const [source, setSource] = useState("");
  const [naming, setNaming] = useState<Naming>(null);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [replaceImported, setReplaceImported] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const spacesId = useId();
  const namedId = useId();
  const sourceId = useId();
  const nameId = useId();
  const fileInput = useRef<HTMLInputElement>(null);
  const units = (page: Page): UnitContext => ({ ...(data?.units ?? DEFAULT_UNITS), paperMm: page.paperMm });
  const selectedIsModel = selected !== null && isModelSpace(selected);
  const layoutsOnly = spaces.filter((l) => !isModelSpace(l.layout));
  const others = layoutsOnly.filter((l) => l.layout !== selected);
  const sourceName = others.some((l) => l.layout === source) ? source : (others[0]?.layout ?? "");

  const run = async (work: () => Promise<string | null>) => {
    if (busy) return;
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      const message = await work();
      if (message !== null) setNotice(message);
      onChanged();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  const copy = () => {
    const from = layoutsOnly.find((l) => l.layout === sourceName);
    if (from === undefined || selected === null || selectedIsModel) return;
    void run(async () => {
      await session.runCommand("pagesetup", { layout: selected, ...importParams(from.page) });
      return t("Copied the page setup of {from} to {to}.", { from: from.layout, to: selected });
    });
  };

  const nameTaken = (text: string, except?: string) =>
    named.some(
      (n) =>
        n.name.toLowerCase() === text.trim().toLowerCase() && n.name.toLowerCase() !== except?.toLowerCase(),
    );

  const confirmNaming = () => {
    if (naming === null || !validSetupName(naming.text)) return;
    const text = naming.text.trim();
    if (naming.kind === "new") {
      if (selected === null) return;
      const replace = nameTaken(text);
      void run(async () => {
        await session.runCommand("pagesetup", { action: "save", name: text, layout: selected, replace });
        setNaming(null);
        setPickedNamed(text);
        return t("Saved the page setup of {space} as {name}.", {
          space: selectedIsModel ? t("Model space") : selected,
          name: text,
        });
      });
    } else if (selectedNamed !== null) {
      const from = selectedNamed.name;
      void run(async () => {
        await session.runCommand("pagesetup", { action: "rename", name: from, to: text });
        setNaming(null);
        setPickedNamed(text);
        return t("Renamed {from} to {to}.", { from, to: text });
      });
    }
  };

  const setCurrent = () => {
    if (selectedNamed === null || selected === null) return;
    const name = selectedNamed.name;
    void run(async () => {
      await session.runCommand("pagesetup", { action: "apply", name, layout: selected });
      return t("{name} is now the page setup of {space}.", {
        name,
        space: selectedIsModel ? t("model space") : selected,
      });
    });
  };

  const deleteNamed = () => {
    if (selectedNamed === null) return;
    const name = selectedNamed.name;
    void run(async () => {
      await session.runCommand("pagesetup", { action: "delete", name });
      setConfirmDelete(false);
      setPickedNamed(null);
      return t("Deleted the page setup {name}.", { name });
    });
  };

  const importFile = (event: ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0];
    event.target.value = "";
    if (file === undefined) return;
    void run(async () => {
      const data64 = base64Of(await file.arrayBuffer());
      const answer = asObject(
        await session.runCommand("pagesetup", {
          action: "import",
          data: data64,
          fileName: file.name,
          replace: replaceImported,
        }),
      );
      const imported = asArray(answer.imported).length;
      const skipped = asArray(answer.skipped).length;
      return skipped === 0
        ? t("Imported {count} page setups from {file}.", { count: imported, file: file.name })
        : t("Imported {count} page setups from {file}; {skipped} already existed.", {
            count: imported,
            file: file.name,
            skipped,
          });
    });
  };

  const options: SelectOption[] = others.map((l) => ({ value: l.layout, label: l.layout }));
  const mismatch =
    selectedNamed !== null && selected !== null && selectedNamed.model !== selectedIsModel
      ? selectedNamed.model
        ? t("This page setup is for model space.")
        : t("This page setup is for layouts.")
      : null;
  const spaceLabel = (name: string) => (isModelSpace(name) ? t("Model space") : name);
  const rowClass = (on: boolean) =>
    cx(
      "flex min-h-(--bc-control-height) flex-col items-start gap-px px-3 py-1.5 text-start text-ui",
      on ? "bg-accent text-text-on-accent" : "hover:bg-control-hover",
    );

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
        ) : (
          <>
            <div className="flex flex-col gap-1">
              <span id={`${spacesId}-label`} className="text-ui text-text-dim">
                {t("Current page setup of each space")}
              </span>
              <div
                role="listbox"
                aria-labelledby={`${spacesId}-label`}
                className="flex max-h-56 flex-col overflow-auto rounded-bc border border-panel-border bg-field"
              >
                {spaces.map((l) => {
                  const on = l.layout === selected;
                  return (
                    <button
                      key={l.layout}
                      type="button"
                      role="option"
                      aria-selected={on}
                      onClick={() => onPick(l.layout)}
                      onDoubleClick={() => onModify(l.layout)}
                      className={rowClass(on)}
                    >
                      <span className="font-medium">
                        {spaceLabel(l.layout)}
                        {l.layout.toLowerCase() === current.toLowerCase() ? ` ${t("(current)")}` : ""}
                        {l.page.name === "" ? "" : ` — ${l.page.name}`}
                      </span>
                      <span className={cx("text-xs", on ? "" : "text-text-dim")}>
                        {describePage(l.page, units(l.page), t)}
                      </span>
                    </button>
                  );
                })}
              </div>
            </div>
            <div className="flex flex-col gap-1">
              <span id={`${namedId}-label`} className="text-ui text-text-dim">
                {t("Named page setups")}
              </span>
              {named.length === 0 ? (
                <p
                  role="status"
                  className="rounded-bc border border-panel-border bg-field px-3 py-2 text-ui text-text-dim"
                >
                  {t("No named page setups yet. Save the page setup of a layout under a name to reuse it.")}
                </p>
              ) : (
                <div
                  role="listbox"
                  aria-labelledby={`${namedId}-label`}
                  className="flex max-h-44 flex-col overflow-auto rounded-bc border border-panel-border bg-field"
                >
                  {named.map((n: NamedSetup) => {
                    const on = n.name === selectedNamed?.name;
                    return (
                      <button
                        key={n.name}
                        type="button"
                        role="option"
                        aria-selected={on}
                        onClick={() => {
                          setPickedNamed(n.name);
                          setConfirmDelete(false);
                        }}
                        className={rowClass(on)}
                      >
                        <span className="font-medium">
                          {n.name}
                          {n.model ? ` (${t("model space")})` : ""}
                        </span>
                        <span className={cx("text-xs", on ? "" : "text-text-dim")}>
                          {describePage(n.page, units(n.page), t)}
                        </span>
                      </button>
                    );
                  })}
                </div>
              )}
              <div className="flex flex-wrap gap-2">
                <Button
                  disabled={busy || selected === null}
                  onClick={() => setNaming({ kind: "new", text: "" })}
                >
                  {t("New…")}
                </Button>
                <Button
                  disabled={busy || selectedNamed === null || selected === null || mismatch !== null}
                  onClick={setCurrent}
                >
                  {t("Set Current")}
                </Button>
                <Button
                  disabled={busy || selectedNamed === null}
                  onClick={() => setNaming({ kind: "rename", text: selectedNamed?.name ?? "" })}
                >
                  {t("Rename…")}
                </Button>
                {confirmDelete ? (
                  <>
                    <Button variant="primary" disabled={busy} onClick={deleteNamed}>
                      {t("Delete the Page Setup")}
                    </Button>
                    <Button onClick={() => setConfirmDelete(false)}>{t("Keep It")}</Button>
                  </>
                ) : (
                  <Button disabled={busy || selectedNamed === null} onClick={() => setConfirmDelete(true)}>
                    {t("Delete")}
                  </Button>
                )}
                <Button disabled={busy} onClick={() => fileInput.current?.click()}>
                  {t("Import…")}
                </Button>
                <input
                  ref={fileInput}
                  type="file"
                  accept=".dxf"
                  hidden
                  aria-label={t("Drawing file with page setups")}
                  onChange={importFile}
                />
              </div>
              {mismatch === null ? null : <p className="text-ui text-text-dim">{mismatch}</p>}
              <Checkbox checked={replaceImported} onCheckedChange={(c) => setReplaceImported(c === true)}>
                {t("Replace page setups with the same name when importing")}
              </Checkbox>
            </div>
            {naming === null ? null : (
              <FieldGroup
                legend={
                  naming.kind === "new"
                    ? t("Save the page setup of {space} as", { space: spaceLabel(selected ?? "") })
                    : t("Rename the page setup")
                }
              >
                <Field
                  label={t("Page setup name")}
                  htmlFor={nameId}
                  error={
                    naming.text.trim() !== "" && !validSetupName(naming.text)
                      ? t("Use a name without slashes, colons, quotes or * ? < > | , = characters.")
                      : naming.kind === "rename" && nameTaken(naming.text, selectedNamed?.name)
                        ? t("A page setup with this name already exists.")
                        : null
                  }
                >
                  <Input
                    id={nameId}
                    value={naming.text}
                    spellCheck={false}
                    onChange={(e) => setNaming({ ...naming, text: e.target.value })}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") {
                        e.preventDefault();
                        confirmNaming();
                      }
                    }}
                  />
                </Field>
                <div className="flex gap-2">
                  <Button
                    variant="primary"
                    disabled={
                      busy ||
                      !validSetupName(naming.text) ||
                      (naming.kind === "rename" && nameTaken(naming.text, selectedNamed?.name))
                    }
                    onClick={confirmNaming}
                  >
                    {naming.kind === "new" && nameTaken(naming.text) ? t("Replace") : t("Save")}
                  </Button>
                  <Button onClick={() => setNaming(null)}>{t("Cancel")}</Button>
                </div>
              </FieldGroup>
            )}
            {others.length === 0 || selected === null || selectedIsModel ? null : (
              <FieldGroup legend={t("Use another layout's page setup")}>
                <Field label={t("Copy from")} htmlFor={sourceId}>
                  <Select id={sourceId} value={sourceName} onValueChange={setSource} options={options} />
                </Field>
                <div>
                  <Button disabled={busy} onClick={copy}>
                    {t("Copy to {name}", { name: selected })}
                  </Button>
                </div>
              </FieldGroup>
            )}
          </>
        )}
      </div>
    </Dialog>
  );
}
