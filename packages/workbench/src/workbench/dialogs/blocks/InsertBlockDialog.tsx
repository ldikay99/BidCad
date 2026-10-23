import { Button, Checkbox, cx, Field, FieldGroup, Input } from "@bidcad/ui-kit";
import { useId, useState } from "react";
import { type EngineSession, useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { errorText } from "../common/errors.ts";
import { asObject, num } from "../common/json.ts";
import { Loaded } from "../common/Loaded.tsx";
import { NumberInput } from "../common/NumberInput.tsx";
import { PointFields } from "../common/PointFields.tsx";
import { usePick } from "../common/pick.tsx";
import { useEngineLoad } from "../common/useEngineLoad.ts";
import { readVar } from "../common/vars.ts";
import { BlockThumb } from "./BlockThumb.tsx";
import {
  type BlockEntry,
  blocksFromEngine,
  DEFAULT_INSERT,
  filterBlocks,
  type InsertSettings,
  insertParams,
  scaleValid,
} from "./model.ts";

interface InsertData {
  blocks: BlockEntry[];
  /** The block used last (`INSNAME`), when the drawing still has it. */
  last: string;
}

async function loadInsert(session: EngineSession): Promise<InsertData> {
  const blocks = blocksFromEngine(await session.runCommand("blocks.list", {}));
  const last = await readVar(session, "INSNAME");
  return { blocks, last: typeof last === "string" ? last : "" };
}

export interface InsertBlockDialogProps {
  onClose: () => void;
  /** A block to start on (a double click in the Blocks palette). */
  name?: string | undefined;
}

/** Insert: the drawing's blocks with the insertion point, scale and rotation. OK sends INSERT. */
export function InsertBlockDialog({ onClose, name }: InsertBlockDialogProps) {
  const { t } = useI18n();
  const { state } = useEngineLoad(loadInsert);
  return (
    <Loaded
      state={state}
      frame={{
        title: t("Insert Block"),
        description: t("Choose a block of this drawing and where to place it."),
        size: "lg",
        onClose,
      }}
    >
      {(data) => <InsertForm data={data} name={name} onClose={onClose} />}
    </Loaded>
  );
}

function InsertForm({
  data,
  name,
  onClose,
}: {
  data: InsertData;
  name: string | undefined;
  onClose: () => void;
}) {
  const { t, tp } = useI18n();
  const session = useEngineSession();
  const pick = usePick();
  const known = (n: string) => data.blocks.some((b) => b.name.toLowerCase() === n.toLowerCase());
  const first =
    [name, data.last].find((n): n is string => n !== undefined && known(n)) ?? data.blocks[0]?.name ?? "";
  const [settings, setSettings] = useState<InsertSettings>({ ...DEFAULT_INSERT, name: first });
  const [filter, setFilter] = useState("");
  const [notice, setNotice] = useState<string | null>(null);
  const ids = { filter: useId(), sx: useId(), sy: useId(), rot: useId() };
  const edit = (patch: Partial<InsertSettings>) => setSettings((s) => ({ ...s, ...patch }));
  const shown = filterBlocks(data.blocks, filter);
  const selected = data.blocks.find((b) => b.name === settings.name);
  const valid = selected !== undefined && scaleValid(settings);

  /**
   * Scale and rotation on-screen: a point on the drawing, measured from the insertion point by the engine
   * (`dist`: the distance is the scale factor, the angle is the rotation).
   */
  const pickFromBase = async (what: "scale" | "rotation") => {
    const outcome = await pick.start({
      mode: "point",
      message:
        what === "scale"
          ? t("Specify a point as far from the insertion point as the scale factor.")
          : t("Specify a point in the direction of the rotation."),
    });
    const point = outcome?.points[0];
    if (point === undefined) return;
    try {
      const measured = asObject(
        await session.runCommand("dist", { p1: [...settings.point], p2: [point[0], point[1]] }),
      );
      const round = (n: number) => Math.round(n * 1e6) / 1e6;
      if (what === "rotation") edit({ rotation: round(num(measured.angle, 0)) });
      else {
        const factor = round(num(measured.distance, 1));
        edit({ scaleX: factor, ...(settings.uniform ? { scaleY: factor } : {}) });
      }
      setNotice(null);
    } catch (e) {
      setNotice(errorText(e));
    }
  };

  const apply = async () => {
    try {
      let at: readonly [number, number] = settings.point;
      if (settings.onScreen) {
        const outcome = await pick.start({ mode: "point", message: t("Specify the insertion point.") });
        const point = outcome?.points[0];
        if (point === undefined) throw new Error(t("The insertion was cancelled."));
        at = point;
      }
      await session.runCommand("insert", insertParams(settings, at));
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
          title={t("Insert Block")}
          description={t("Choose a block of this drawing and where to place it.")}
          size="lg"
          bodyClassName="h-[430px] max-h-[75vh] px-5 py-4"
          onClose={onClose}
          onApply={apply}
          disabled={!valid}
        >
          <div className="grid min-h-0 flex-1 grid-cols-[1fr_240px] gap-4">
            <div className="flex min-h-0 flex-col gap-2">
              <Field label={t("Name")} htmlFor={ids.filter}>
                <Input
                  id={ids.filter}
                  value={filter}
                  placeholder={t("Filter the blocks")}
                  onChange={(event) => setFilter(event.target.value)}
                />
              </Field>
              {data.blocks.length === 0 ? (
                <p role="status" className="text-text-dim">
                  {t("This drawing has no blocks. Make one with the Block command first.")}
                </p>
              ) : (
                <div
                  role="listbox"
                  aria-label={t("Blocks")}
                  className="min-h-0 flex-1 overflow-auto rounded-bc border border-field-border bg-field p-1"
                >
                  {shown.map((b) => (
                    <BlockRow
                      key={b.name}
                      block={b}
                      selected={b.name === settings.name}
                      onSelect={() => edit({ name: b.name })}
                    />
                  ))}
                </div>
              )}
              {selected === undefined ? null : (
                <p className="truncate text-ui text-text-dim" aria-live="polite">
                  {tp("{n} object|{n} objects", selected.entities)}
                  {selected.description === "" ? "" : ` — ${selected.description}`}
                </p>
              )}
              {notice === null ? null : (
                <p role="alert" className="text-danger">
                  {notice}
                </p>
              )}
            </div>
            <div className="flex min-h-0 flex-col gap-3 overflow-auto">
              <FieldGroup legend={t("Insertion point")}>
                <Checkbox checked={settings.onScreen} onCheckedChange={(c) => edit({ onScreen: c === true })}>
                  {t("Specify on-screen")}
                </Checkbox>
                <PointFields
                  label={t("Insertion point coordinates")}
                  value={settings.point}
                  disabled={settings.onScreen}
                  onChange={(point) => edit({ point })}
                  pick={pick}
                  message={t("Specify the insertion point.")}
                />
              </FieldGroup>
              <FieldGroup legend={t("Scale")}>
                <Field label="X" htmlFor={ids.sx}>
                  <NumberInput
                    id={ids.sx}
                    value={settings.scaleX}
                    onValueChange={(scaleX) =>
                      edit({ scaleX, ...(settings.uniform ? { scaleY: scaleX } : {}) })
                    }
                  />
                </Field>
                <Field label="Y" htmlFor={ids.sy}>
                  <NumberInput
                    id={ids.sy}
                    value={settings.scaleY}
                    disabled={settings.uniform}
                    onValueChange={(scaleY) => edit({ scaleY })}
                  />
                </Field>
                <Checkbox
                  checked={settings.uniform}
                  onCheckedChange={(c) =>
                    edit({ uniform: c === true, ...(c === true ? { scaleY: settings.scaleX } : {}) })
                  }
                >
                  {t("Uniform scale")}
                </Checkbox>
                <Button disabled={settings.onScreen} onClick={() => void pickFromBase("scale")}>
                  {t("Pick scale")}
                </Button>
              </FieldGroup>
              <FieldGroup legend={t("Rotation")}>
                <Field label={t("Angle")} htmlFor={ids.rot}>
                  <NumberInput
                    id={ids.rot}
                    value={settings.rotation}
                    onValueChange={(rotation) => edit({ rotation })}
                  />
                </Field>
                <Button disabled={settings.onScreen} onClick={() => void pickFromBase("rotation")}>
                  {t("Pick angle")}
                </Button>
              </FieldGroup>
              <Checkbox checked={settings.explode} onCheckedChange={(c) => edit({ explode: c === true })}>
                {t("Explode")}
              </Checkbox>
            </div>
          </div>
        </DialogFrame>
      )}
    </>
  );
}

/** One block of the list: its picture (a generic one, the engine has no block renders yet), name and size. */
function BlockRow({
  block,
  selected,
  onSelect,
}: {
  block: BlockEntry;
  selected: boolean;
  onSelect: () => void;
}) {
  return (
    <button
      type="button"
      role="option"
      aria-selected={selected}
      onClick={onSelect}
      className={cx(
        "flex h-9 w-full items-center gap-2 rounded-sm px-2 text-start text-ui",
        selected ? "bg-control-active" : "hover:bg-control-hover",
      )}
    >
      <BlockThumb block={block} />
      <span className="truncate">{block.name}</span>
    </button>
  );
}
