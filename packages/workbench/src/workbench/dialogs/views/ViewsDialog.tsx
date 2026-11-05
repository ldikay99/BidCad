import { Button, Checkbox, Field, FieldGroup, Input, Radio, RadioGroup } from "@bidcad/ui-kit";
import { useId, useState } from "react";
import { type EngineSession, useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { errorText } from "../common/errors.ts";
import { asObject, bool } from "../common/json.ts";
import { Loaded } from "../common/Loaded.tsx";
import { usePick } from "../common/pick.tsx";
import { useEngineLoad } from "../common/useEngineLoad.ts";
import { useViewLabels } from "./labels.ts";
import { hasView, type ViewRow, validViewName, viewsFromEngine, windowParams } from "./model.ts";

interface Data {
  views: ViewRow[];
  snapshot: boolean;
}

async function loadViews(session: EngineSession): Promise<Data> {
  const views = viewsFromEngine(await session.runCommand("view", { option: "list" }));
  const settings = asObject(await session.runCommand("view", { option: "settings" }));
  return { views, snapshot: bool(settings.layerSnapshot) };
}

/**
 * View Manager: the named views of the drawing. Save the view on screen or a window picked on the drawing,
 * restore one (the drawing shows it and the dialog closes), rename or delete one, and see its properties.
 * Each action is its own engine command (`view`, `rename`), applied at once.
 */
export function ViewsDialog({ onClose }: { onClose: () => void }) {
  const { t } = useI18n();
  const { state, reload } = useEngineLoad(loadViews);
  return (
    <Loaded
      state={state}
      frame={{
        title: t("View Manager"),
        description: t("Save, restore, rename and delete the named views of this drawing."),
        size: "lg",
        onClose,
      }}
    >
      {(data) => <ViewsForm data={data} reload={reload} onClose={onClose} />}
    </Loaded>
  );
}

function ViewsForm({ data, reload, onClose }: { data: Data; reload: () => void; onClose: () => void }) {
  const { t } = useI18n();
  const session = useEngineSession();
  const words = useViewLabels();
  const pick = usePick();
  const ids = { name: useId(), rename: useId() };
  const [chosen, setChosen] = useState(data.views[0]?.name ?? "");
  const [name, setName] = useState("");
  const [renameTo, setRenameTo] = useState<{ view: string; text: string } | null>(null);
  const [snapshot, setSnapshot] = useState(data.snapshot);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const current = data.views.find((v) => v.name === chosen) ?? data.views[0];
  const newName =
    renameTo !== null && renameTo.view === current?.name ? renameTo.text : (current?.name ?? "");
  const replaces = hasView(data.views, name);

  const run = async (action: () => Promise<string | null>) => {
    try {
      setNotice(await action());
      setError(null);
    } catch (e) {
      setError(errorText(e));
    }
    await session.refreshTables();
    reload();
  };

  const save = () =>
    run(async () => {
      await session.runCommand("view", { option: "save", name: name.trim(), layerSnapshot: snapshot });
      const saved = name.trim();
      setChosen(saved);
      setName("");
      return t("The view {name} was saved.", { name: saved });
    });

  const saveWindow = async () => {
    const first = (await pick.start({ mode: "point", message: t("Pick the first corner of the view.") }))
      ?.points[0];
    if (first === undefined) return;
    const second = (await pick.start({ mode: "point", message: t("Pick the opposite corner.") }))?.points[0];
    if (second === undefined) return;
    await run(async () => {
      await session.runCommand("view", windowParams(name, snapshot, first, second));
      const saved = name.trim();
      setChosen(saved);
      setName("");
      return t("The view {name} was saved.", { name: saved });
    });
  };

  const restore = async () => {
    if (current === undefined) return;
    try {
      await session.runCommand("view", { option: "restore", name: current.name });
      onClose();
    } catch (e) {
      setError(errorText(e));
    }
  };

  const rename = () =>
    run(async () => {
      if (current === undefined) return null;
      await session.runCommand("rename", { table: "view", from: current.name, to: newName.trim() });
      setChosen(newName.trim());
      setRenameTo(null);
      return t("The view {name} was renamed.", { name: newName.trim() });
    });

  const remove = () =>
    run(async () => {
      if (current === undefined) return null;
      await session.runCommand("view", { option: "delete", names: [current.name] });
      setChosen("");
      return t("The view {name} was deleted.", { name: current.name });
    });

  const changeSnapshot = (on: boolean) => {
    setSnapshot(on);
    // Only the setting of new views: kept for the next time the dialog opens.
    void session.runCommand("view", { option: "settings", layerSnapshot: on }).catch(() => undefined);
  };

  const canName = validViewName(name);
  return (
    <>
      {pick.bar}
      {pick.picking ? null : (
        <DialogFrame
          title={t("View Manager")}
          description={t("Save, restore, rename and delete the named views of this drawing.")}
          size="lg"
          bodyClassName="h-[500px] max-h-[82vh] px-5 py-4"
          closeOnly
          onClose={onClose}
          onApply={async () => undefined}
        >
          <div className="grid min-h-0 flex-1 grid-cols-1 gap-3 overflow-auto sm:grid-cols-[1fr_16rem]">
            <div className="flex min-h-0 flex-col gap-2">
              <div className="min-h-32 flex-1 overflow-auto rounded-bc border border-field-border bg-field p-2">
                {data.views.length === 0 ? (
                  <p role="status" className="text-text-dim">
                    {t("No named views yet. Save the view on screen below.")}
                  </p>
                ) : (
                  <RadioGroup
                    aria-label={t("Named views")}
                    value={current?.name ?? ""}
                    onValueChange={setChosen}
                    className="gap-1"
                  >
                    {data.views.map((view) => (
                      <span key={view.name} className="grid grid-cols-[1fr_auto] items-baseline gap-3">
                        <Radio value={view.name}>{view.name}</Radio>
                        <span className="text-xs text-text-dim">{words.space(view.space)}</span>
                      </span>
                    ))}
                  </RadioGroup>
                )}
              </div>
              <div className="flex flex-wrap gap-2">
                <Button variant="primary" disabled={current === undefined} onClick={() => void restore()}>
                  {t("Restore")}
                </Button>
                <Button disabled={current === undefined} onClick={() => void remove()}>
                  {t("Delete")}
                </Button>
              </div>
              <FieldGroup legend={t("Rename")}>
                <Field label={t("New name")} htmlFor={ids.rename}>
                  <Input
                    id={ids.rename}
                    value={newName}
                    disabled={current === undefined}
                    aria-invalid={newName !== "" && !validViewName(newName) ? true : undefined}
                    onChange={(event) =>
                      current && setRenameTo({ view: current.name, text: event.target.value })
                    }
                    onKeyDown={(event) => {
                      if (event.key === "Enter") {
                        // Enter renames; it never closes the dialog.
                        event.preventDefault();
                        if (validViewName(newName) && newName.trim() !== current?.name) void rename();
                      }
                    }}
                  />
                </Field>
                <div>
                  <Button
                    disabled={
                      current === undefined || !validViewName(newName) || newName.trim() === current.name
                    }
                    onClick={() => void rename()}
                  >
                    {t("Rename")}
                  </Button>
                </div>
              </FieldGroup>
            </div>
            <div className="flex min-h-0 flex-col gap-2">
              <FieldGroup legend={t("Properties")}>
                {current === undefined ? (
                  <p className="text-ui text-text-dim">{t("Choose a view.")}</p>
                ) : (
                  <dl
                    aria-label={t("Properties of {name}", { name: current.name })}
                    className="m-0 grid grid-cols-[auto_1fr] gap-x-3 gap-y-0.5 text-ui"
                  >
                    <dt className="text-text-dim">{t("Space")}</dt>
                    <dd className="m-0 truncate">{words.space(current.space)}</dd>
                    <dt className="text-text-dim">{t("Center")}</dt>
                    <dd className="m-0 truncate font-mono">
                      {current.center[0]}, {current.center[1]}
                    </dd>
                    <dt className="text-text-dim">{t("Width")}</dt>
                    <dd className="m-0 truncate font-mono">{current.width}</dd>
                    <dt className="text-text-dim">{t("Height")}</dt>
                    <dd className="m-0 truncate font-mono">{current.height}</dd>
                    <dt className="text-text-dim">{t("Layers")}</dt>
                    <dd className="m-0">
                      {current.layerSnapshot ? t("Saved with the view") : t("Not saved")}
                    </dd>
                  </dl>
                )}
              </FieldGroup>
              <FieldGroup legend={t("Save a view")}>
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
                <Checkbox checked={snapshot} onCheckedChange={(c) => changeSnapshot(c === true)}>
                  {t("Save the layer settings with the view")}
                </Checkbox>
                <div className="flex flex-wrap gap-2">
                  <Button disabled={!canName} onClick={() => void save()}>
                    {replaces ? t("Replace with the current view") : t("Save the current view")}
                  </Button>
                  <Button disabled={!canName} onClick={() => void saveWindow()}>
                    {t("Save a window…")}
                  </Button>
                </div>
              </FieldGroup>
            </div>
          </div>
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
      )}
    </>
  );
}
