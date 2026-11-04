import { Button, Checkbox, Combobox, cx, Field, FieldGroup, Input } from "@bidcad/ui-kit";
import { useId, useMemo, useRef, useState } from "react";
import { type EngineSession, useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { Loaded } from "../common/Loaded.tsx";
import { NumberInput } from "../common/NumberInput.tsx";
import { useEngineLoad } from "../common/useEngineLoad.ts";
import {
  draftsFromStyles,
  type FontGroup,
  type FontList,
  fontListFromEngine,
  fontOptions,
  newStyleDraft,
  type StyleDraft,
  type StyleList,
  styleOperations,
  stylesFromEngine,
  uniqueStyleName,
} from "./model.ts";

async function loadStyles(session: EngineSession): Promise<StyleList> {
  return stylesFromEngine(await session.runCommand("style.list", {}));
}

/** What the dialog opens on: the styles and the fonts the engine offers (a failed font list is not fatal). */
interface Opened {
  list: StyleList;
  fonts: FontList | null;
}

async function loadOpened(session: EngineSession): Promise<Opened> {
  const [list, fonts] = await Promise.all([
    loadStyles(session),
    session.runCommand("fonts.list", {}).then(fontListFromEngine, () => null),
  ]);
  return { list, fonts };
}

/**
 * Text Style: the drawing's text styles with their font, height, width factor and slant, and a preview.
 * OK sends `style`, `style.rename`, `style.delete` and `style.current` commands for what changed.
 */
export function TextStyleDialog({ onClose }: { onClose: () => void }) {
  const { t } = useI18n();
  const { state } = useEngineLoad(loadOpened);
  return (
    <Loaded
      state={state}
      frame={{
        title: t("Text Style"),
        description: t("Create and edit the text styles of this drawing."),
        size: "lg",
        onClose,
      }}
    >
      {({ list, fonts }) => <TextStyleForm list={list} fonts={fonts} onClose={onClose} />}
    </Loaded>
  );
}

function TextStyleForm({
  list,
  fonts,
  onClose,
}: {
  list: StyleList;
  fonts: FontList | null;
  onClose: () => void;
}) {
  const { t } = useI18n();
  const session = useEngineSession();
  const [engine, setEngine] = useState(list);
  const [drafts, setDrafts] = useState<StyleDraft[]>(() => draftsFromStyles(list.styles));
  const [currentKey, setCurrentKey] = useState(list.current);
  const [selectedKey, setSelectedKey] = useState(list.current);
  const nextNew = useRef(1);
  const ids = {
    name: useId(),
    font: useId(),
    big: useId(),
    height: useId(),
    width: useId(),
    oblique: useId(),
  };
  const live = drafts.filter((d) => !d.deleted);
  const selected = live.find((d) => d.key === selectedKey) ?? live[0];
  // The font suggestions only change with the font list or the fonts the styles name, not on every keystroke.
  const usedFonts = live.map((d) => d.font).join("\n");
  // biome-ignore lint/correctness/useExhaustiveDependencies: `usedFonts` stands for the fonts of `live`.
  const fontSuggestions = useMemo(() => {
    const groupText: Record<FontGroup, string> = {
      stroke: t("Built-in stroke font"),
      registered: t("Registered font"),
      system: t("System font"),
      drawing: t("Used in this drawing"),
    };
    return fontOptions(fonts, live).map((font) => ({ value: font.name, description: groupText[font.group] }));
  }, [fonts, usedFonts, t]);
  const ops = styleOperations(drafts, engine.current, currentKey);
  const isStandard = selected?.original?.name.toLowerCase() === "standard";
  const nameClash =
    selected !== undefined &&
    live.some((d) => d.key !== selected.key && d.name.toLowerCase() === selected.name.trim().toLowerCase());
  const nameBad = selected !== undefined && (selected.name.trim() === "" || nameClash);

  const edit = (patch: Partial<StyleDraft>) =>
    setDrafts((all) => all.map((d) => (d.key === selected?.key ? { ...d, ...patch } : d)));

  const addStyle = () => {
    const base = selected ?? live[0];
    if (base === undefined) return;
    const key = `new:${nextNew.current++}`;
    setDrafts((all) => [...all, newStyleDraft(key, uniqueStyleName(all), base)]);
    setSelectedKey(key);
  };

  const removeStyle = () => {
    if (selected === undefined || isStandard || selected.key === currentKey) return;
    setDrafts((all) =>
      selected.original === null
        ? all.filter((d) => d.key !== selected.key)
        : all.map((d) => (d.key === selected.key ? { ...d, deleted: true } : d)),
    );
    setSelectedKey(currentKey);
  };

  const apply = async () => {
    for (const op of ops) await session.runCommand(op.id, op.params);
    await session.refreshTables();
    const fresh = await loadStyles(session);
    setEngine(fresh);
    setDrafts(draftsFromStyles(fresh.styles));
    setCurrentKey(fresh.current);
    setSelectedKey(selected === undefined ? fresh.current : selected.name);
  };

  return (
    <DialogFrame
      title={t("Text Style")}
      description={t("Create and edit the text styles of this drawing.")}
      size="lg"
      bodyClassName="h-[420px] max-h-[75vh] px-5 py-4"
      onClose={onClose}
      onApply={apply}
      unchanged={ops.length === 0}
      disabled={nameBad}
    >
      <div className="grid min-h-0 flex-1 grid-cols-[200px_1fr] gap-4">
        <div className="flex min-h-0 flex-col gap-2">
          <ul
            aria-label={t("Text styles")}
            className="m-0 min-h-0 flex-1 list-none overflow-auto rounded-bc border border-field-border bg-field p-1"
          >
            {live.map((d) => (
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
              disabled={selected === undefined || isStandard || selected.key === currentKey}
              onClick={removeStyle}
            >
              {t("Delete")}
            </Button>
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
                  disabled={isStandard}
                  aria-invalid={nameBad ? true : undefined}
                  onChange={(event) => edit({ name: event.target.value })}
                />
              </Field>
              <Field label={t("Font")} htmlFor={ids.font}>
                <Combobox
                  id={ids.font}
                  value={selected.font}
                  options={fontSuggestions}
                  aria-invalid={selected.font.trim() === ""}
                  toggleLabel={t("List")}
                  onValueChange={(font) => edit({ font })}
                />
              </Field>
              <Field label={t("Big font")} htmlFor={ids.big}>
                <Input
                  id={ids.big}
                  value={selected.bigFont}
                  onChange={(event) => edit({ bigFont: event.target.value })}
                />
              </Field>
              <Checkbox
                checked={selected.annotative}
                onCheckedChange={(c) => edit({ annotative: c === true })}
              >
                {t("Annotative")}
              </Checkbox>
            </FieldGroup>
            <FieldGroup legend={t("Size and shape")}>
              <Field label={t("Text height (0 asks each time)")} htmlFor={ids.height}>
                <NumberInput
                  id={ids.height}
                  value={selected.height}
                  min={0}
                  onValueChange={(height) => edit({ height })}
                />
              </Field>
              <Field label={t("Width factor")} htmlFor={ids.width}>
                <NumberInput
                  id={ids.width}
                  value={selected.widthFactor}
                  min={Number.MIN_VALUE}
                  max={100}
                  onValueChange={(widthFactor) => edit({ widthFactor })}
                />
              </Field>
              <Field label={t("Oblique angle")} htmlFor={ids.oblique}>
                <NumberInput
                  id={ids.oblique}
                  value={selected.oblique}
                  min={-85}
                  max={85}
                  onValueChange={(oblique) => edit({ oblique })}
                />
              </Field>
              <div className="flex gap-4">
                <Checkbox
                  checked={selected.upsideDown}
                  onCheckedChange={(c) => edit({ upsideDown: c === true })}
                >
                  {t("Upside down")}
                </Checkbox>
                <Checkbox
                  checked={selected.backwards}
                  onCheckedChange={(c) => edit({ backwards: c === true })}
                >
                  {t("Backwards")}
                </Checkbox>
                <Checkbox checked={selected.vertical} onCheckedChange={(c) => edit({ vertical: c === true })}>
                  {t("Vertical")}
                </Checkbox>
              </div>
            </FieldGroup>
            <Preview style={selected} />
          </div>
        )}
      </div>
    </DialogFrame>
  );
}

/** A sample of the style: the font family, slant, width and mirroring as the browser can draw them. */
function Preview({ style }: { style: StyleDraft }) {
  const { t } = useI18n();
  const transform = [
    `scale(${style.backwards ? -style.widthFactor : style.widthFactor}, ${style.upsideDown ? -1 : 1})`,
    `skewX(${-style.oblique}deg)`,
  ].join(" ");
  return (
    <FieldGroup legend={t("Preview")}>
      <div
        role="img"
        aria-label={t("Preview of the style {name}", { name: style.name })}
        className="flex h-16 items-center justify-center overflow-hidden rounded-bc border border-field-border bg-canvas text-2xl text-text"
      >
        <span
          style={{
            fontFamily: `"${style.font.replace(/\.(ttf|otf|ttc)$/i, "")}", system-ui, sans-serif`,
            transform,
            writingMode: style.vertical ? "vertical-rl" : undefined,
          }}
        >
          {t("AaBbCc 123")}
        </span>
      </div>
    </FieldGroup>
  );
}
