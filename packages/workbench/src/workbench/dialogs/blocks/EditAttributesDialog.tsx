import { Button, Input, Tabs, TabsContent, TabsList, TabsTrigger, Tooltip } from "@bidcad/ui-kit";
import { useState } from "react";
import { type EngineSession, useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { Loaded } from "../common/Loaded.tsx";
import { usePick } from "../common/pick.tsx";
import { useEngineLoad } from "../common/useEngineLoad.ts";
import {
  type AttributeDef,
  attributeValues,
  listingFromEngine,
  type ReferenceAttribute,
  type ReferenceInfo,
  referenceFromProperties,
} from "./model.ts";

interface EditData {
  reference: ReferenceInfo | null;
  definitions: AttributeDef[];
}

async function describe(session: EngineSession, handles: readonly string[]): Promise<EditData> {
  if (handles.length === 0) return { reference: null, definitions: [] };
  const reference = referenceFromProperties(
    await session.runCommand("properties", { handles: [...handles] }).catch(() => null),
  );
  if (reference === null) return { reference: null, definitions: [] };
  const listing = listingFromEngine(
    await session.runCommand("battman", { name: reference.block }).catch(() => null),
  );
  return { reference, definitions: listing.attributes };
}

async function loadSelected(session: EngineSession): Promise<EditData> {
  return describe(session, session.store.getState().selection);
}

/**
 * Enhanced Attribute Editor: the attributes of one block reference with the prompt of each definition and
 * its value, which OK sends with `attedit`. The text options and properties of each attribute are shown
 * (the engine changes values only; the rest is edited with the Properties palette or ATTEDIT's
 * command-line form).
 */
export function EditAttributesDialog({ onClose }: { onClose: () => void }) {
  const { t } = useI18n();
  const { state } = useEngineLoad(loadSelected);
  return (
    <Loaded
      state={state}
      frame={{
        title: t("Edit Attributes"),
        description: t("Change the attribute values of a block reference."),
        size: "lg",
        onClose,
      }}
    >
      {(data) => <EditForm data={data} onClose={onClose} />}
    </Loaded>
  );
}

function EditForm({ data, onClose }: { data: EditData; onClose: () => void }) {
  const { t } = useI18n();
  const session = useEngineSession();
  const pick = usePick();
  const [current, setCurrent] = useState(data);
  const reference = current.reference;

  const choose = async () => {
    const outcome = await pick.start({
      mode: "objects",
      message: t("Select a block reference with attributes."),
    });
    if (outcome === null) return;
    const found = await describe(session, outcome.handles).catch(() => null);
    if (found?.reference) setCurrent(found);
  };

  return (
    <>
      {pick.bar}
      {pick.picking ? null : reference === null ? (
        <DialogFrame
          title={t("Edit Attributes")}
          description={t("Change the attribute values of a block reference.")}
          size="md"
          onClose={onClose}
          onApply={async () => undefined}
          showApply={false}
          disabled
          extraButtons={<Button onClick={() => void choose()}>{t("Select block")}</Button>}
        >
          <p role="status" className="text-text-dim">
            {t("Select a block reference with attributes.")}
          </p>
        </DialogFrame>
      ) : (
        <AttributeValues
          key={reference.handle}
          reference={reference}
          definitions={current.definitions}
          onSelect={() => void choose()}
          onClose={onClose}
        />
      )}
    </>
  );
}

function AttributeValues({
  reference,
  definitions,
  onSelect,
  onClose,
}: {
  reference: ReferenceInfo;
  definitions: readonly AttributeDef[];
  onSelect: () => void;
  onClose: () => void;
}) {
  const { t, locale } = useI18n();
  const session = useEngineSession();
  const [attributes, setAttributes] = useState<ReferenceAttribute[]>(reference.attributes);
  const [saved, setSaved] = useState<readonly ReferenceAttribute[]>(reference.attributes);
  const call = attributeValues(reference.handle, saved, attributes);
  const number = new Intl.NumberFormat(locale, { maximumFractionDigits: 4, useGrouping: false });

  const apply = async () => {
    if (call !== null) await session.runCommand("attedit", call);
    setSaved(attributes);
  };
  const promptOf = (tag: string) =>
    definitions.find((d) => d.tag.toLowerCase() === tag.toLowerCase())?.prompt ?? "";

  return (
    <DialogFrame
      title={t("Edit Attributes")}
      description={t("Change the attribute values of a block reference.")}
      size="lg"
      bodyClassName="h-[380px] max-h-[75vh] px-5 py-4"
      onClose={onClose}
      onApply={apply}
      unchanged={call === null}
      extraButtons={<Button onClick={onSelect}>{t("Select block")}</Button>}
    >
      <p className="text-ui text-text-dim">{t("Block: {name}", { name: reference.block })}</p>
      <Tabs defaultValue="attribute" className="flex min-h-0 flex-1 flex-col">
        <TabsList>
          <TabsTrigger value="attribute">{t("Attribute")}</TabsTrigger>
          <TabsTrigger value="text">{t("Text Options")}</TabsTrigger>
          <TabsTrigger value="properties">{t("Properties")}</TabsTrigger>
        </TabsList>
        <TabsContent value="attribute" className="min-h-0 flex-1 overflow-auto pt-3">
          <div className="grid grid-cols-[minmax(80px,25%)_minmax(80px,30%)_1fr] items-center gap-x-3 gap-y-1">
            <span className="text-xs font-semibold text-text-dim">{t("Tag")}</span>
            <span className="text-xs font-semibold text-text-dim">{t("Prompt")}</span>
            <span className="text-xs font-semibold text-text-dim">{t("Value")}</span>
            {attributes.map((a) => (
              <AttributeRowView
                key={a.tag}
                attribute={a}
                prompt={promptOf(a.tag)}
                onValue={(value) =>
                  setAttributes((all) => all.map((x) => (x.tag === a.tag ? { ...x, value } : x)))
                }
              />
            ))}
          </div>
        </TabsContent>
        <TabsContent value="text" className="min-h-0 flex-1 overflow-auto pt-3">
          <table aria-label={t("Text options")} className="w-full border-collapse text-ui">
            <thead className="text-xs text-text-dim">
              <tr>
                <th scope="col" className="px-2 py-1 text-start font-semibold">
                  {t("Tag")}
                </th>
                <th scope="col" className="px-2 py-1 text-start font-semibold">
                  {t("Text style")}
                </th>
                <th scope="col" className="px-2 py-1 text-start font-semibold">
                  {t("Text height")}
                </th>
                <th scope="col" className="px-2 py-1 text-start font-semibold">
                  {t("Rotation")}
                </th>
                <th scope="col" className="px-2 py-1 text-start font-semibold">
                  {t("Width factor")}
                </th>
                <th scope="col" className="px-2 py-1 text-start font-semibold">
                  {t("Oblique angle")}
                </th>
              </tr>
            </thead>
            <tbody>
              {attributes.map((a) => (
                <tr key={a.tag}>
                  <th scope="row" className="px-2 py-1 text-start font-normal">
                    {a.tag}
                  </th>
                  <td className="px-2 py-1">{a.style}</td>
                  <td className="px-2 py-1">{number.format(a.height)}</td>
                  <td className="px-2 py-1">{number.format(a.rotation)}</td>
                  <td className="px-2 py-1">{number.format(a.widthFactor)}</td>
                  <td className="px-2 py-1">{number.format(a.oblique)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </TabsContent>
        <TabsContent value="properties" className="min-h-0 flex-1 overflow-auto pt-3">
          <table aria-label={t("Attribute properties")} className="w-full border-collapse text-ui">
            <thead className="text-xs text-text-dim">
              <tr>
                <th scope="col" className="px-2 py-1 text-start font-semibold">
                  {t("Tag")}
                </th>
                <th scope="col" className="px-2 py-1 text-start font-semibold">
                  {t("Layer")}
                </th>
                <th scope="col" className="px-2 py-1 text-start font-semibold">
                  {t("Modes")}
                </th>
              </tr>
            </thead>
            <tbody>
              {attributes.map((a) => (
                <tr key={a.tag}>
                  <th scope="row" className="px-2 py-1 text-start font-normal">
                    {a.tag}
                  </th>
                  <td className="px-2 py-1">{a.layer === "" ? t("Follows the block") : a.layer}</td>
                  <td className="px-2 py-1 text-text-dim">
                    {[a.invisible ? t("Invisible") : "", a.constant ? t("Constant") : ""]
                      .filter((m) => m !== "")
                      .join(", ")}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </TabsContent>
      </Tabs>
    </DialogFrame>
  );
}

function AttributeRowView({
  attribute,
  prompt,
  onValue,
}: {
  attribute: ReferenceAttribute;
  prompt: string;
  onValue: (value: string) => void;
}) {
  const { t } = useI18n();
  return (
    <>
      <span className="truncate text-ui">{attribute.tag}</span>
      <Tooltip content={prompt} onlyWhenTruncated>
        <span className="truncate text-ui text-text-dim">{prompt}</span>
      </Tooltip>
      <Input
        aria-label={t("Value of {tag}", { tag: attribute.tag })}
        value={attribute.value}
        disabled={attribute.constant}
        onChange={(event) => onValue(event.target.value)}
      />
    </>
  );
}
