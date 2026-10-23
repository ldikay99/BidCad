import { Button, Checkbox, cx, Field, FieldGroup, Input } from "@bidcad/ui-kit";
import { useId, useRef, useState } from "react";
import { type EngineSession, useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { Loaded } from "../common/Loaded.tsx";
import { NumberInput } from "../common/NumberInput.tsx";
import { useEngineLoad } from "../common/useEngineLoad.ts";
import {
  draftsFromStyles,
  newStyleDraft,
  type StyleDraft,
  styleCalls,
  type TableStyleList,
  tableStylesFromEngine,
  uniqueStyleName,
} from "./model.ts";

async function loadStyles(session: EngineSession): Promise<TableStyleList> {
  return tableStylesFromEngine(await session.runCommand("tablestyle", {}));
}

/**
 * Table Style: the table styles of the drawing with their text height, cell margin and whether new
 * tables get a title and a header row. OK sends a `tablestyle` call per new or changed style.
 */
export function TableStyleDialog({ onClose }: { onClose: () => void }) {
  const { t } = useI18n();
  const { state } = useEngineLoad(loadStyles);
  return (
    <Loaded
      state={state}
      frame={{
        title: t("Table Style"),
        description: t("Create and edit the table styles of this drawing."),
        size: "lg",
        onClose,
      }}
    >
      {(list) => <TableStyleForm list={list} onClose={onClose} />}
    </Loaded>
  );
}

function TableStyleForm({ list, onClose }: { list: TableStyleList; onClose: () => void }) {
  const { t } = useI18n();
  const session = useEngineSession();
  const [engine, setEngine] = useState(list);
  const [drafts, setDrafts] = useState<StyleDraft[]>(() => draftsFromStyles(list.styles));
  const [currentKey, setCurrentKey] = useState(list.current);
  const [selectedKey, setSelectedKey] = useState(list.current);
  const nextNew = useRef(1);
  const ids = { name: useId(), height: useId(), margin: useId() };
  const selected = drafts.find((d) => d.key === selectedKey) ?? drafts[0];
  const calls = styleCalls(drafts, engine.current, currentKey);
  const nameClash =
    selected !== undefined &&
    drafts.some((d) => d.key !== selected.key && d.name.toLowerCase() === selected.name.trim().toLowerCase());
  const nameBad = selected !== undefined && (selected.name.trim() === "" || nameClash);

  const edit = (patch: Partial<StyleDraft>) =>
    setDrafts((all) => all.map((d) => (d.key === selected?.key ? { ...d, ...patch } : d)));

  const addStyle = () => {
    const base = selected ?? drafts[0];
    if (base === undefined) return;
    const key = `new:${nextNew.current++}`;
    setDrafts((all) => [...all, newStyleDraft(key, uniqueStyleName(all), base)]);
    setSelectedKey(key);
  };

  const apply = async () => {
    for (const call of calls) await session.runCommand("tablestyle", call);
    const fresh = await loadStyles(session);
    setEngine(fresh);
    setDrafts(draftsFromStyles(fresh.styles));
    setCurrentKey(fresh.current);
    setSelectedKey(selected === undefined ? fresh.current : selected.name);
  };

  return (
    <DialogFrame
      title={t("Table Style")}
      description={t("Create and edit the table styles of this drawing.")}
      size="lg"
      bodyClassName="h-[360px] max-h-[75vh] px-5 py-4"
      onClose={onClose}
      onApply={apply}
      unchanged={calls.length === 0}
      disabled={nameBad}
    >
      <div className="grid min-h-0 flex-1 grid-cols-[200px_1fr] gap-4">
        <div className="flex min-h-0 flex-col gap-2">
          <ul
            aria-label={t("Table styles")}
            className="m-0 min-h-0 flex-1 list-none overflow-auto rounded-bc border border-field-border bg-field p-1"
          >
            {drafts.map((d) => (
              <li key={d.key}>
                <button
                  type="button"
                  aria-pressed={d.key === selected?.key}
                  onClick={() => setSelectedKey(d.key)}
                  className={cx(
                    "flex h-6 w-full items-center gap-2 rounded-sm px-2 text-start text-ui",
                    d.key === selected?.key ? "bg-control-active" : "hover:bg-control-hover",
                  )}
                >
                  <span className="truncate">{d.name}</span>
                  {d.key === currentKey ? (
                    <span className="ms-auto text-xs text-accent">{t("Current")}</span>
                  ) : null}
                </button>
              </li>
            ))}
          </ul>
          <div className="flex flex-wrap gap-2">
            <Button onClick={addStyle}>{t("New")}</Button>
            <Button
              disabled={selected === undefined || selected.key === currentKey}
              onClick={() => selected && setCurrentKey(selected.key)}
            >
              {t("Set current")}
            </Button>
          </div>
        </div>
        {selected === undefined ? null : (
          <div className="flex min-h-0 flex-col gap-3 overflow-auto">
            <FieldGroup legend={t("Style")}>
              <Field
                label={t("Style name")}
                htmlFor={ids.name}
                error={nameBad ? t("Enter a name no other style has.") : null}
              >
                <Input
                  id={ids.name}
                  value={selected.name}
                  // A style keeps its name once it exists: the engine has no rename for table styles.
                  disabled={selected.original !== null}
                  aria-invalid={nameBad ? true : undefined}
                  onChange={(event) => edit({ name: event.target.value })}
                />
              </Field>
              <Field label={t("Text height")} htmlFor={ids.height}>
                <NumberInput
                  id={ids.height}
                  value={selected.textHeight}
                  min={Number.MIN_VALUE}
                  onValueChange={(textHeight) => edit({ textHeight })}
                />
              </Field>
              <Field label={t("Cell margin")} htmlFor={ids.margin}>
                <NumberInput
                  id={ids.margin}
                  value={selected.margin}
                  min={0}
                  onValueChange={(margin) => edit({ margin })}
                />
              </Field>
            </FieldGroup>
            <FieldGroup legend={t("New tables")}>
              <Checkbox checked={selected.title} onCheckedChange={(c) => edit({ title: c === true })}>
                {t("Title row")}
              </Checkbox>
              <Checkbox checked={selected.header} onCheckedChange={(c) => edit({ header: c === true })}>
                {t("Header row")}
              </Checkbox>
            </FieldGroup>
          </div>
        )}
      </div>
    </DialogFrame>
  );
}
