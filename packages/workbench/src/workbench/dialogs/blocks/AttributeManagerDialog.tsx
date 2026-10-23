import { Button, Checkbox, cx, Field, FieldGroup, Input, Select } from "@bidcad/ui-kit";
import { useId, useState } from "react";
import { type EngineSession, useEngineSession, useEngineState } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { errorText } from "../common/errors.ts";
import { Loaded } from "../common/Loaded.tsx";
import { NumberInput } from "../common/NumberInput.tsx";
import { useEngineLoad } from "../common/useEngineLoad.ts";
import {
  type AttributeListing,
  type AttributeRow,
  attributeOperations,
  blocksFromEngine,
  listingFromEngine,
  referenceFromProperties,
  rowsFromListing,
} from "./model.ts";

interface ManagerData {
  /** Every block of the drawing. */
  blocks: string[];
  /** The block to start on. */
  initial: string;
}

async function loadManager(session: EngineSession): Promise<ManagerData> {
  const blocks = blocksFromEngine(await session.runCommand("blocks.list", {})).map((b) => b.name);
  const selection = session.store.getState().selection;
  let initial = "";
  if (selection.length > 0) {
    const reference = referenceFromProperties(
      await session.runCommand("properties", { handles: [...selection] }).catch(() => null),
    );
    initial = reference?.block ?? "";
  }
  // Otherwise the first block that has attribute definitions.
  for (const name of initial === "" ? blocks : []) {
    const listing = listingFromEngine(await session.runCommand("battman", { name }).catch(() => null));
    if (listing.attributes.length > 0) {
      initial = name;
      break;
    }
  }
  return { blocks, initial: initial || (blocks[0] ?? "") };
}

async function loadListing(session: EngineSession, name: string): Promise<AttributeListing> {
  if (name === "") return { block: "", attributes: [], references: 0 };
  return listingFromEngine(await session.runCommand("battman", { name }));
}

/**
 * Block Attribute Manager: the attribute definitions of a block (tag, prompt, default value, modes,
 * height, layer), edited, removed and reordered. OK sends one `battman` call per change; the existing
 * references follow unless that is turned off, and Sync brings them in line on demand.
 */
export function AttributeManagerDialog({ onClose }: { onClose: () => void }) {
  const { t } = useI18n();
  const { state } = useEngineLoad(loadManager);
  return (
    <Loaded
      state={state}
      frame={{
        title: t("Block Attribute Manager"),
        description: t("Edit the attribute definitions of a block."),
        size: "lg",
        onClose,
      }}
    >
      {(data) => <ManagerShell data={data} onClose={onClose} />}
    </Loaded>
  );
}

function ManagerShell({ data, onClose }: { data: ManagerData; onClose: () => void }) {
  const { t } = useI18n();
  const session = useEngineSession();
  const [name, setName] = useState(data.initial);
  const [version, setVersion] = useState(0);
  // The definitions as they are after an OK or Apply, which replace the ones loaded for the block.
  const [fresh, setFresh] = useState<AttributeListing | null>(null);
  const { state } = useEngineLoad(loadListing, name);
  const frame = {
    title: t("Block Attribute Manager"),
    description: t("Edit the attribute definitions of a block."),
    size: "lg" as const,
    onClose,
  };
  const choose = (next: string) => {
    setFresh(null);
    setName(next);
  };
  return (
    <Loaded state={state} frame={frame}>
      {(loaded) => {
        const listing = fresh !== null && fresh.block.toLowerCase() === name.toLowerCase() ? fresh : loaded;
        return listing.block.toLowerCase() === name.toLowerCase() || name === "" ? (
          <ManagerForm
            key={`${name}#${version}`}
            blocks={data.blocks}
            name={name}
            listing={listing}
            onBlock={choose}
            onApplied={async () => {
              setFresh(await loadListing(session, name));
              setVersion((v) => v + 1);
            }}
            onClose={onClose}
          />
        ) : (
          <DialogFrame {...frame} disabled showApply={false} onApply={async () => undefined}>
            <p role="status" className="text-text-dim">
              {t("Loading…")}
            </p>
          </DialogFrame>
        );
      }}
    </Loaded>
  );
}

function ManagerForm({
  blocks,
  name,
  listing,
  onBlock,
  onApplied,
  onClose,
}: {
  blocks: readonly string[];
  name: string;
  listing: AttributeListing;
  onBlock: (name: string) => void;
  onApplied: () => Promise<void>;
  onClose: () => void;
}) {
  const { t, tp } = useI18n();
  const session = useEngineSession();
  const layers = useEngineState((s) => s.layers);
  const [rows, setRows] = useState<AttributeRow[]>(() => rowsFromListing(listing));
  const [selected, setSelected] = useState<string | null>(() => listing.attributes[0]?.tag ?? null);
  const [follow, setFollow] = useState(true);
  const [notice, setNotice] = useState<string | null>(null);
  const ids = {
    block: useId(),
    tag: useId(),
    prompt: useId(),
    value: useId(),
    height: useId(),
    layer: useId(),
  };

  const row = rows.find((r) => r.origin === selected);
  const index = rows.findIndex((r) => r.origin === selected);
  const ops = attributeOperations(name, listing.attributes, rows, follow);
  const tagProblem =
    row === undefined
      ? false
      : row.tag.trim() === "" ||
        /\s/.test(row.tag) ||
        rows.some((r) => r.origin !== row.origin && r.tag.toLowerCase() === row.tag.toLowerCase());

  const edit = (patch: Partial<AttributeRow>) =>
    setRows((all) => all.map((r) => (r.origin === selected ? { ...r, ...patch } : r)));
  const move = (by: -1 | 1) =>
    setRows((all) => {
      const at = all.findIndex((r) => r.origin === selected);
      const to = at + by;
      const a = all[at];
      const b = all[to];
      if (a === undefined || b === undefined) return all;
      const next = [...all];
      next[at] = b;
      next[to] = a;
      return next;
    });
  const remove = () => {
    if (row === undefined) return;
    const next = rows.filter((r) => r.origin !== row.origin);
    setRows(next);
    setSelected(next[Math.min(index, next.length - 1)]?.origin ?? null);
  };

  const apply = async () => {
    for (const op of ops) await session.runCommand("battman", op);
    await onApplied();
  };

  const sync = async () => {
    try {
      await session.runCommand("battman", { name, action: "sync" });
      setNotice(t("The references of {name} now match its attribute definitions.", { name }));
    } catch (e) {
      setNotice(errorText(e));
    }
  };

  return (
    <DialogFrame
      title={t("Block Attribute Manager")}
      description={t("Edit the attribute definitions of a block.")}
      size="lg"
      bodyClassName="h-[460px] max-h-[75vh] px-5 py-4"
      onClose={onClose}
      onApply={apply}
      unchanged={ops.length === 0}
      disabled={tagProblem}
      extraButtons={
        <Button disabled={name === "" || rows.length === 0} onClick={() => void sync()}>
          {t("Sync")}
        </Button>
      }
    >
      <div className="flex min-h-0 flex-1 flex-col gap-3">
        <Field label={t("Block")} htmlFor={ids.block}>
          <Select
            id={ids.block}
            value={name === "" ? "" : name}
            onValueChange={onBlock}
            options={blocks.map((b) => ({ value: b, label: b }))}
          />
        </Field>
        <p className="text-ui text-text-dim" aria-live="polite">
          {tp("{n} reference of this block|{n} references of this block", listing.references)}
        </p>
        {rows.length === 0 ? (
          <p role="status" className="text-text-dim">
            {t("This block has no attribute definitions.")}
          </p>
        ) : (
          <div className="grid min-h-0 flex-1 grid-cols-[1fr_220px] gap-3">
            <div className="flex min-h-0 flex-col gap-2">
              <div className="min-h-0 flex-1 overflow-auto rounded-bc border border-field-border bg-field">
                <table aria-label={t("Attribute definitions")} className="w-full border-collapse text-ui">
                  <thead className="sticky top-0 bg-chrome-alt text-start text-xs text-text-dim">
                    <tr>
                      <th scope="col" className="px-2 py-1 text-start font-semibold">
                        {t("Tag")}
                      </th>
                      <th scope="col" className="px-2 py-1 text-start font-semibold">
                        {t("Prompt")}
                      </th>
                      <th scope="col" className="px-2 py-1 text-start font-semibold">
                        {t("Default")}
                      </th>
                      <th scope="col" className="px-2 py-1 text-start font-semibold">
                        {t("Modes")}
                      </th>
                    </tr>
                  </thead>
                  <tbody>
                    {rows.map((r) => (
                      <tr
                        key={r.origin}
                        aria-selected={r.origin === selected}
                        className={cx(r.origin === selected ? "bg-control-active" : "hover:bg-control-hover")}
                      >
                        <th scope="row" className="p-0 text-start font-normal">
                          <button
                            type="button"
                            aria-pressed={r.origin === selected}
                            onClick={() => setSelected(r.origin)}
                            className="block w-full px-2 py-1 text-start"
                          >
                            {r.tag}
                          </button>
                        </th>
                        <td className="max-w-32 truncate px-2 py-1">{r.prompt}</td>
                        <td className="max-w-32 truncate px-2 py-1">{r.default}</td>
                        <td className="px-2 py-1 text-text-dim">{modes(r, t)}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
              <div className="flex gap-2">
                <Button disabled={index <= 0} onClick={() => move(-1)}>
                  {t("Move up")}
                </Button>
                <Button disabled={index < 0 || index >= rows.length - 1} onClick={() => move(1)}>
                  {t("Move down")}
                </Button>
                <Button disabled={row === undefined} onClick={remove}>
                  {t("Remove")}
                </Button>
              </div>
            </div>
            {row === undefined ? null : (
              <FieldGroup legend={t("Attribute")}>
                <Field
                  label={t("Tag")}
                  htmlFor={ids.tag}
                  error={tagProblem ? t("Enter a tag without spaces that no other attribute has.") : null}
                >
                  <Input
                    id={ids.tag}
                    value={row.tag}
                    aria-invalid={tagProblem ? true : undefined}
                    onChange={(event) => edit({ tag: event.target.value })}
                  />
                </Field>
                <Field label={t("Prompt")} htmlFor={ids.prompt}>
                  <Input
                    id={ids.prompt}
                    value={row.prompt}
                    onChange={(event) => edit({ prompt: event.target.value })}
                  />
                </Field>
                <Field label={t("Default")} htmlFor={ids.value}>
                  <Input
                    id={ids.value}
                    value={row.default}
                    onChange={(event) => edit({ default: event.target.value })}
                  />
                </Field>
                <Field label={t("Text height")} htmlFor={ids.height}>
                  <NumberInput
                    id={ids.height}
                    value={row.height}
                    min={Number.MIN_VALUE}
                    onValueChange={(height) => edit({ height })}
                  />
                </Field>
                <Field label={t("Layer")} htmlFor={ids.layer}>
                  <Select
                    id={ids.layer}
                    value={row.layer}
                    onValueChange={(layer) => edit({ layer })}
                    options={[...new Set([row.layer, ...layers.map((l) => l.name)])].map((l) => ({
                      value: l,
                      label: l,
                    }))}
                  />
                </Field>
                <Checkbox checked={row.invisible} onCheckedChange={(c) => edit({ invisible: c === true })}>
                  {t("Invisible")}
                </Checkbox>
                <Checkbox checked={row.constant} onCheckedChange={(c) => edit({ constant: c === true })}>
                  {t("Constant")}
                </Checkbox>
              </FieldGroup>
            )}
          </div>
        )}
        <Checkbox checked={follow} onCheckedChange={(c) => setFollow(c === true)}>
          {t("Apply changes to the existing references")}
        </Checkbox>
        {notice === null ? null : (
          <p role="status" className="text-ui text-text-dim">
            {notice}
          </p>
        )}
      </div>
    </DialogFrame>
  );
}

function modes(r: AttributeRow, t: ReturnType<typeof useI18n>["t"]): string {
  const out: string[] = [];
  if (r.invisible) out.push(t("Invisible"));
  if (r.constant) out.push(t("Constant"));
  return out.join(", ");
}
