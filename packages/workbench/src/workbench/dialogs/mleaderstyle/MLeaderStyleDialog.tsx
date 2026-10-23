import { Button, Checkbox, cx, Field, FieldGroup, Input, Select } from "@bidcad/ui-kit";
import { useId, useRef, useState } from "react";
import { type EngineSession, useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { Loaded } from "../common/Loaded.tsx";
import { NumberInput } from "../common/NumberInput.tsx";
import { useEngineLoad } from "../common/useEngineLoad.ts";
import {
  draftsFromStyles,
  type MLeaderStyleList,
  newStyleDraft,
  type StyleDraft,
  styleCalls,
  styleListFromEngine,
  textStyleNames,
  uniqueStyleName,
} from "./model.ts";

interface Data {
  list: MLeaderStyleList;
  textStyles: string[];
}

async function loadList(session: EngineSession): Promise<MLeaderStyleList> {
  return styleListFromEngine(await session.runCommand("mleaderstyle", {}));
}

async function load(session: EngineSession): Promise<Data> {
  const [list, texts] = await Promise.all([loadList(session), session.runCommand("style.list", {})]);
  return { list, textStyles: textStyleNames(texts) };
}

/**
 * Multileader Style Manager: the multileader styles of the drawing with the arrow size, text height,
 * landing and text style. OK sends a `mleaderstyle` call per new or changed style.
 */
export function MLeaderStyleDialog({ onClose }: { onClose: () => void }) {
  const { t } = useI18n();
  const { state } = useEngineLoad(load);
  return (
    <Loaded
      state={state}
      frame={{
        title: t("Multileader Style Manager"),
        description: t("Create and edit the multileader styles of this drawing."),
        size: "lg",
        onClose,
      }}
    >
      {(data) => <Form data={data} onClose={onClose} />}
    </Loaded>
  );
}

function Form({ data, onClose }: { data: Data; onClose: () => void }) {
  const { t } = useI18n();
  const session = useEngineSession();
  const [engine, setEngine] = useState(data.list);
  const [drafts, setDrafts] = useState<StyleDraft[]>(() => draftsFromStyles(data.list.styles));
  const [currentKey, setCurrentKey] = useState(data.list.current);
  const [selectedKey, setSelectedKey] = useState(data.list.current);
  const nextNew = useRef(1);
  const ids = {
    name: useId(),
    arrow: useId(),
    height: useId(),
    gap: useId(),
    dogleg: useId(),
    text: useId(),
  };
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
    for (const call of calls) await session.runCommand("mleaderstyle", call);
    const fresh = await loadList(session);
    setEngine(fresh);
    setDrafts(draftsFromStyles(fresh.styles));
    setCurrentKey(fresh.current);
    setSelectedKey(selected === undefined ? fresh.current : selected.name);
  };

  const textOptions = [...new Set([selected?.textStyle ?? "Standard", ...data.textStyles])];

  return (
    <DialogFrame
      title={t("Multileader Style Manager")}
      description={t("Create and edit the multileader styles of this drawing.")}
      size="lg"
      bodyClassName="h-[420px] max-h-[75vh] px-5 py-4"
      onClose={onClose}
      onApply={apply}
      unchanged={calls.length === 0}
      disabled={nameBad}
    >
      <div className="grid min-h-0 flex-1 grid-cols-[200px_1fr] gap-4">
        <div className="flex min-h-0 flex-col gap-2">
          <ul
            aria-label={t("Multileader styles")}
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
                  // A style keeps its name once it exists: the engine has no rename for multileader styles.
                  disabled={selected.original !== null}
                  aria-invalid={nameBad ? true : undefined}
                  onChange={(event) => edit({ name: event.target.value })}
                />
              </Field>
              <Checkbox
                checked={selected.annotative}
                onCheckedChange={(c) => edit({ annotative: c === true })}
              >
                {t("Annotative")}
              </Checkbox>
            </FieldGroup>
            <FieldGroup legend={t("Leader format")}>
              <Field label={t("Arrow size")} htmlFor={ids.arrow}>
                <NumberInput
                  id={ids.arrow}
                  value={selected.arrowSize}
                  min={0}
                  onValueChange={(arrowSize) => edit({ arrowSize })}
                />
              </Field>
              <Field label={t("Landing length")} htmlFor={ids.dogleg}>
                <NumberInput
                  id={ids.dogleg}
                  value={selected.dogleg}
                  min={0}
                  onValueChange={(dogleg) => edit({ dogleg })}
                />
              </Field>
              <Field label={t("Landing gap")} htmlFor={ids.gap}>
                <NumberInput
                  id={ids.gap}
                  value={selected.landingGap}
                  min={0}
                  onValueChange={(landingGap) => edit({ landingGap })}
                />
              </Field>
            </FieldGroup>
            <FieldGroup legend={t("Content")}>
              <Field label={t("Text style")} htmlFor={ids.text}>
                <Select
                  id={ids.text}
                  value={selected.textStyle}
                  onValueChange={(textStyle) => edit({ textStyle })}
                  options={textOptions.map((n) => ({ value: n, label: n }))}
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
            </FieldGroup>
          </div>
        )}
      </div>
    </DialogFrame>
  );
}
