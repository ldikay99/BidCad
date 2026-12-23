import type { JsonValue } from "@bidcad/engine-client";
import { Button, Checkbox } from "@bidcad/ui-kit";
import { useI18n } from "../../../i18n/index.ts";
import { CommitField } from "./Commit.tsx";
import type { Storey, ValueName } from "./data.ts";
import type { Lengths } from "./lengths.ts";
import { Said } from "./Said.tsx";
import type { Words } from "./words.ts";

/** What the editor asks its palette to do beyond one value. */
export interface StoreyDoes {
  run: (id: string, params: JsonValue) => Promise<boolean>;
  pickArea: (storey: Storey) => void;
  alignByPoints: (storey: Storey) => void;
}

/** Every value of one storey, with who says it, and what can be done with the storey. */
export function StoreyEditor({
  storey,
  below,
  words,
  len,
  busy,
  does,
  move,
}: {
  storey: Storey;
  /** The storey it stands on; `undefined` for the lowest one. */
  below: Storey | undefined;
  words: Words;
  len: Lengths;
  busy: boolean;
  does: StoreyDoes;
  /** Moves it one step up or down; `null` where there is no step to take. */
  move: { up: (() => void) | null; down: (() => void) | null };
}) {
  const { t } = useI18n();
  const set = (patch: Record<string, JsonValue>) =>
    void does.run("model3d.storeys.set", { storey: storey.id, ...patch });
  const said = (name: ValueName) => (
    <Said stated={storey.stated[name]} words={words} busy={busy} onReset={() => set({ reset: [name] })} />
  );
  const lengthSet = (key: "floor" | "height", text: string) => {
    const value = len.param(text);
    if (value !== null) set({ [key]: value });
  };
  return (
    <div className="flex flex-col gap-2 border-t border-panel-border bg-chrome-alt px-2 py-2">
      <CommitField
        label={t("Name")}
        value={storey.name}
        disabled={busy}
        onCommit={(name) => set({ name: name.trim() })}
      >
        {said("name")}
      </CommitField>
      <CommitField
        label={t("Floor level ({unit})", { unit: len.unit })}
        value={len.input(storey.floor)}
        disabled={busy}
        inputMode={len.imperial ? "text" : "decimal"}
        onCommit={(v) => lengthSet("floor", v)}
      >
        {said("floor")}
      </CommitField>
      <CommitField
        label={t("Floor to floor ({unit})", { unit: len.unit })}
        value={len.input(storey.height)}
        disabled={busy}
        inputMode={len.imperial ? "text" : "decimal"}
        onCommit={(v) => lengthSet("height", v)}
      >
        {said("height")}
      </CommitField>
      <CommitField
        label={t("Equal storeys")}
        value={String(storey.repeat)}
        disabled={busy}
        inputMode="numeric"
        onCommit={(v) => set({ repeat: Number(v.trim()) })}
      >
        {said("repeat")}
      </CommitField>
      <div>
        <Checkbox checked={storey.used} disabled={busy} onCheckedChange={(v) => set({ used: v === true })}>
          {t("In the 3D model")}
        </Checkbox>
        {said("used")}
      </div>
      <div className="flex flex-col gap-1">
        <h4 className="text-xs font-semibold text-text-dim">{t("Place on the sheet")}</h4>
        {storey.stated.area === undefined && storey.area === null ? (
          <p className="text-xs text-warn">{t("This storey has no plan.")}</p>
        ) : null}
        <div className="flex flex-wrap gap-1">
          <Button disabled={busy} onClick={() => does.pickArea(storey)}>
            {t("Choose its plan…")}
          </Button>
          {below === undefined ? null : (
            <>
              <Button
                disabled={busy}
                onClick={() => void does.run("model3d.storeys.align", { storey: storey.id, match: true })}
              >
                {t("Match with “{name}”", { name: below.name })}
              </Button>
              <Button disabled={busy} onClick={() => does.alignByPoints(storey)}>
                {t("Align by two points…")}
              </Button>
            </>
          )}
        </div>
        {said("area")}
        {below === undefined ? null : said("align")}
      </div>
      {storey.stated.order === undefined ? null : (
        <div>
          <h4 className="text-xs font-semibold text-text-dim">{t("Order")}</h4>
          <div className="my-1 flex flex-wrap gap-1">
            <Button disabled={busy || move.up === null} onClick={() => move.up?.()}>
              {t("Move up")}
            </Button>
            <Button disabled={busy || move.down === null} onClick={() => move.down?.()}>
              {t("Move down")}
            </Button>
            {storey.order === 0 || !storey.used ? null : (
              <Button
                disabled={busy}
                onClick={() => void does.run("model3d.storeys.reorder", { ground: storey.id })}
              >
                {t("Make it the ground floor")}
              </Button>
            )}
          </div>
          {said("order")}
        </div>
      )}
      <div className="flex justify-end">
        <Button
          disabled={busy}
          onClick={() => void does.run("model3d.storeys.remove", { storey: storey.id })}
        >
          {t("Remove storey")}
        </Button>
      </div>
    </div>
  );
}
