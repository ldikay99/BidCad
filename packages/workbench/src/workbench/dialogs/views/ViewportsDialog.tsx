import {
  Button,
  Field,
  FieldGroup,
  Input,
  Radio,
  RadioGroup,
  RadioTile,
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
} from "@bidcad/ui-kit";
import { useId, useState } from "react";
import { type EngineSession, useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { errorText } from "../common/errors.ts";
import { asArray, asObject } from "../common/json.ts";
import { Loaded } from "../common/Loaded.tsx";
import { useEngineLoad } from "../common/useEngineLoad.ts";
import { useViewLabels } from "./labels.ts";
import { ARRANGEMENTS, arrangementRects, type ConfigRow, configsFromEngine, validViewName } from "./model.ts";

interface Data {
  configs: ConfigRow[];
  /** How many viewports the Model tab shows now. */
  tiles: number;
}

async function loadViewports(session: EngineSession): Promise<Data> {
  const answer = await session.runCommand("-vports", { option: "list" });
  return { configs: configsFromEngine(answer), tiles: asArray(asObject(answer).tiles).length };
}

/**
 * Viewports: arrange the Model tab into tiled viewports (one, two, three or four, as the standard
 * arrangements), or a layout into layout viewports, and keep, restore and delete named viewport
 * configurations. Everything is the engine's `-vports` command, applied at once.
 */
export function ViewportsDialog({ onClose, tab }: { onClose: () => void; tab?: string | undefined }) {
  const { t } = useI18n();
  const { state, reload } = useEngineLoad(loadViewports);
  return (
    <Loaded
      state={state}
      frame={{
        title: t("Viewports"),
        description: t("Choose how the drawing area is divided into viewports, and keep named arrangements."),
        size: "lg",
        onClose,
      }}
    >
      {(data) => <ViewportsForm data={data} reload={reload} onClose={onClose} tab={tab} />}
    </Loaded>
  );
}

function ViewportsForm({
  data,
  reload,
  onClose,
  tab,
}: {
  data: Data;
  reload: () => void;
  onClose: () => void;
  tab: string | undefined;
}) {
  const { t, tp } = useI18n();
  const session = useEngineSession();
  const words = useViewLabels();
  const ids = { name: useId() };
  const [arrangement, setArrangement] = useState("two-vertical");
  const [applyTo, setApplyTo] = useState<"current" | "display">("current");
  const [chosen, setChosen] = useState(data.configs[0]?.name ?? "");
  const [name, setName] = useState("");
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const config = data.configs.find((c) => c.name === chosen) ?? data.configs[0];
  const canName = validViewName(name);

  const run = async (action: () => Promise<string | null>, close = false) => {
    try {
      setNotice(await action());
      setError(null);
      if (close) onClose();
    } catch (e) {
      setError(errorText(e));
    }
    await session.refreshTables();
    reload();
  };

  const create = () =>
    run(async () => {
      const choice = ARRANGEMENTS.find((a) => a.id === arrangement);
      if (choice === undefined) return null;
      await session.runCommand("-vports", {
        option: choice.option,
        ...(choice.arrangement === "" ? {} : { arrangement: choice.arrangement }),
        applyTo,
      });
      return t("The viewports were arranged: {name}.", { name: words.arrangement(choice.id) });
    }, true);

  const save = () =>
    run(async () => {
      await session.runCommand("-vports", { option: "save", name: name.trim() });
      setChosen(name.trim());
      setName("");
      return t("The configuration {name} was saved.", { name: name.trim() });
    });

  const restore = () =>
    run(async () => {
      if (config === undefined) return null;
      await session.runCommand("-vports", { option: "restore", name: config.name });
      return t("The configuration {name} was restored.", { name: config.name });
    }, true);

  const remove = () =>
    run(async () => {
      if (config === undefined) return null;
      await session.runCommand("-vports", { option: "delete", names: [config.name] });
      setChosen("");
      return t("The configuration {name} was deleted.", { name: config.name });
    });

  return (
    <DialogFrame
      title={t("Viewports")}
      description={t("Choose how the drawing area is divided into viewports, and keep named arrangements.")}
      size="lg"
      bodyClassName="h-[480px] max-h-[82vh] px-5 py-4"
      closeOnly
      onClose={onClose}
      onApply={async () => undefined}
    >
      <Tabs defaultValue={tab === "named" ? "named" : "new"} className="flex min-h-0 flex-1 flex-col">
        <TabsList>
          <TabsTrigger value="new">{t("New viewports")}</TabsTrigger>
          <TabsTrigger value="named">{t("Named viewports")}</TabsTrigger>
        </TabsList>
        <TabsContent value="new" className="flex min-h-0 flex-1 flex-col gap-3 overflow-auto pt-3">
          <p role="status" className="text-ui text-text-dim">
            {tp(
              "The Model tab shows {n} viewport.|The Model tab shows {n} viewports.",
              Math.max(1, data.tiles),
            )}
          </p>
          <RadioGroup
            aria-label={t("Standard arrangements")}
            value={arrangement}
            onValueChange={setArrangement}
            className="grid grid-cols-5 gap-2 sm:grid-cols-[repeat(10,auto)]"
          >
            {ARRANGEMENTS.map((a) => (
              <RadioTile key={a.id} value={a.id} aria-label={words.arrangement(a.id)} className="size-12">
                <svg viewBox="0 0 40 40" className="size-9" aria-hidden="true">
                  {arrangementRects(a.id).map(([x0, y0, x1, y1]) => (
                    <rect
                      key={`${x0}-${y0}-${x1}-${y1}`}
                      x={2 + x0 * 36 + 1}
                      y={2 + (1 - y1) * 36 + 1}
                      width={(x1 - x0) * 36 - 2}
                      height={(y1 - y0) * 36 - 2}
                      className="fill-none stroke-current"
                      strokeWidth="1.5"
                    />
                  ))}
                </svg>
              </RadioTile>
            ))}
          </RadioGroup>
          <p className="text-ui text-text">{words.arrangement(arrangement)}</p>
          <FieldGroup legend={t("Apply to")}>
            <RadioGroup
              aria-label={t("Apply to")}
              value={applyTo}
              onValueChange={(v) => setApplyTo(v === "display" ? "display" : "current")}
              className="flex flex-wrap gap-4"
            >
              <Radio value="current">{t("The current viewport")}</Radio>
              <Radio value="display">{t("The whole display")}</Radio>
            </RadioGroup>
          </FieldGroup>
          <div>
            <Button variant="primary" onClick={() => void create()}>
              {t("Create viewports")}
            </Button>
          </div>
        </TabsContent>
        <TabsContent value="named" className="flex min-h-0 flex-1 flex-col gap-2 overflow-auto pt-3">
          <div className="min-h-24 flex-1 overflow-auto rounded-bc border border-field-border bg-field p-2">
            {data.configs.length === 0 ? (
              <p role="status" className="text-text-dim">
                {t("No named configurations yet. Save the current arrangement below.")}
              </p>
            ) : (
              <RadioGroup
                aria-label={t("Named configurations")}
                value={config?.name ?? ""}
                onValueChange={setChosen}
                className="gap-1"
              >
                {data.configs.map((c) => (
                  <span key={c.name} className="grid grid-cols-[1fr_auto] items-baseline gap-3">
                    <Radio value={c.name}>{c.name}</Radio>
                    <span className="text-xs text-text-dim">
                      {tp("{n} viewport|{n} viewports", c.viewports)}
                    </span>
                  </span>
                ))}
              </RadioGroup>
            )}
          </div>
          <div className="flex flex-wrap gap-2">
            <Button variant="primary" disabled={config === undefined} onClick={() => void restore()}>
              {t("Restore")}
            </Button>
            <Button disabled={config === undefined} onClick={() => void remove()}>
              {t("Delete")}
            </Button>
          </div>
          <FieldGroup legend={t("Save the current arrangement")}>
            <Field label={t("Name")} htmlFor={ids.name}>
              <Input
                id={ids.name}
                value={name}
                aria-invalid={name !== "" && !canName ? true : undefined}
                onChange={(event) => setName(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === "Enter") {
                    // Enter saves; it never closes the dialog.
                    event.preventDefault();
                    if (canName) void save();
                  }
                }}
              />
            </Field>
            <div>
              <Button disabled={!canName} onClick={() => void save()}>
                {t("Save")}
              </Button>
            </div>
          </FieldGroup>
        </TabsContent>
      </Tabs>
      {notice === null ? null : (
        <p role="status" className="text-ui text-text-dim">
          {notice}
        </p>
      )}
      {error === null ? null : (
        <p role="alert" className="text-ui text-danger">
          {error}
        </p>
      )}
    </DialogFrame>
  );
}
