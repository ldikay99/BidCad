import {
  Button,
  Field,
  FieldGroup,
  Input,
  Radio,
  RadioGroup,
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
} from "@bidcad/ui-kit";
import { useId, useRef, useState } from "react";
import { type EngineSession, useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { errorText } from "../common/errors.ts";
import { Loaded } from "../common/Loaded.tsx";
import { NumberInput } from "../common/NumberInput.tsx";
import { usePick } from "../common/pick.tsx";
import { useEngineLoad } from "../common/useEngineLoad.ts";
import { useXrefLabels } from "./labels.ts";
import {
  type AttachValues,
  attachParams,
  mountPath,
  validAttach,
  type XrefAction,
  type XrefRow,
  xrefCall,
  xrefNameFor,
  xrefsFromEngine,
} from "./model.ts";

async function loadXrefs(session: EngineSession): Promise<XrefRow[]> {
  return xrefsFromEngine(await session.runCommand("xref", {}));
}

const NO_FILE: AttachValues = { name: "", path: "", overlay: false, at: [0, 0], scale: 1, rotation: 0 };

/**
 * External References: the drawings attached to this one, with their status, and the actions on them
 * (reload, unload, detach, bind, change path, switch between Attach and Overlay), plus attaching a new one
 * from a file of this computer (mounted in the engine's file system) or from a path. Each action is its
 * own engine command, applied at once.
 */
export function XrefsDialog({ onClose, tab }: { onClose: () => void; tab?: string | undefined }) {
  const { t } = useI18n();
  const { state, reload } = useEngineLoad(loadXrefs);
  return (
    <Loaded
      state={state}
      frame={{
        title: t("External References"),
        description: t("See, reload, bind and attach the drawings this one refers to."),
        size: "lg",
        onClose,
      }}
    >
      {(rows) => <XrefsForm rows={rows} reload={reload} onClose={onClose} tab={tab} />}
    </Loaded>
  );
}

function XrefsForm({
  rows,
  reload,
  onClose,
  tab,
}: {
  rows: readonly XrefRow[];
  reload: () => void;
  onClose: () => void;
  tab: string | undefined;
}) {
  const { t, tp } = useI18n();
  const session = useEngineSession();
  const words = useXrefLabels();
  const pick = usePick();
  const fileInput = useRef<HTMLInputElement>(null);
  const ids = {
    name: useId(),
    path: useId(),
    newPath: useId(),
    scale: useId(),
    rotation: useId(),
    x: useId(),
    y: useId(),
  };

  const [view, setView] = useState(tab === "attach" ? "attach" : "list");
  const [chosen, setChosen] = useState(rows[0]?.name ?? "");
  const [pathDraft, setPathDraft] = useState<{ name: string; text: string } | null>(null);
  const [attach, setAttach] = useState<AttachValues>(NO_FILE);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const current = rows.find((row) => row.name === chosen) ?? rows[0];
  const path =
    pathDraft !== null && pathDraft.name === current?.name ? pathDraft.text : (current?.path ?? "");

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

  const act = (action: XrefAction, value = "") =>
    run(async () => {
      if (current === undefined) return null;
      const call = xrefCall(action, current.name, value);
      await session.runCommand(call.id, call.params);
      return words.done(action, current.name);
    });

  /** Mounts a file of this computer in the engine's file system and returns where. */
  const mount = async (file: File): Promise<string> => {
    const engine = session.engine;
    if (engine === null) throw new Error(t("The engine is not ready."));
    const where = mountPath(file.name);
    await engine.vfsPut(where, await file.arrayBuffer());
    return where;
  };

  const chooseForAttach = async (file: File | undefined) => {
    if (file === undefined) return;
    try {
      const where = await mount(file);
      setAttach((a) => ({ ...a, path: where, name: a.name === "" ? xrefNameFor(file.name) : a.name }));
      setError(null);
    } catch (e) {
      setError(errorText(e));
    }
  };

  const chooseForPath = async (file: File | undefined) => {
    if (file === undefined || current === undefined) return;
    try {
      setPathDraft({ name: current.name, text: await mount(file) });
      setError(null);
    } catch (e) {
      setError(errorText(e));
    }
  };

  const doAttach = () =>
    run(async () => {
      await session.runCommand("xattach", attachParams(attach));
      setView("list");
      setChosen(attach.name);
      setAttach(NO_FILE);
      return words.done("attach", attach.name);
    });

  const pickPoint = async () => {
    const outcome = await pick.start({
      mode: "point",
      message: t("Specify the insertion point of the reference."),
    });
    const point = outcome?.points[0];
    if (point !== undefined) setAttach((a) => ({ ...a, at: [point[0], point[1]] }));
  };

  const [kind, setKind] = useState<"file" | "path">("file");
  // The input that chooses a file is shared by the two tabs: what it was opened for decides what happens.
  const choosing = useRef<"attach" | "path">("attach");
  const openChooser = (purpose: "attach" | "path") => {
    choosing.current = purpose;
    fileInput.current?.click();
  };

  return (
    <>
      {pick.bar}
      {pick.picking ? null : (
        <DialogFrame
          title={t("External References")}
          description={t("See, reload, bind and attach the drawings this one refers to.")}
          size="lg"
          bodyClassName="h-[500px] max-h-[82vh] px-5 py-4"
          closeOnly
          onClose={onClose}
          onApply={async () => undefined}
        >
          <input
            ref={fileInput}
            type="file"
            accept=".dxf,.dwg"
            hidden
            aria-label={t("Reference file")}
            onChange={(event) => {
              const file = event.target.files?.[0];
              event.target.value = "";
              void (choosing.current === "attach" ? chooseForAttach(file) : chooseForPath(file));
            }}
          />
          <Tabs value={view} onValueChange={setView} className="flex min-h-0 flex-1 flex-col">
            <TabsList>
              <TabsTrigger value="list">{t("References")}</TabsTrigger>
              <TabsTrigger value="attach">{t("Attach")}</TabsTrigger>
            </TabsList>
            <TabsContent value="list" className="flex min-h-0 flex-1 flex-col gap-2 pt-3">
              <div className="min-h-0 flex-1 overflow-auto rounded-bc border border-field-border bg-field p-2">
                {rows.length === 0 ? (
                  <p role="status" className="text-text-dim">
                    {t("No references are attached. Use Attach to add one.")}
                  </p>
                ) : (
                  <RadioGroup
                    aria-label={t("Attached references")}
                    value={current?.name ?? ""}
                    onValueChange={setChosen}
                    className="gap-1"
                  >
                    {rows.map((row) => (
                      <span
                        key={row.name}
                        className="grid grid-cols-1 items-baseline gap-x-3 sm:grid-cols-[minmax(8rem,26%)_9rem_1fr]"
                      >
                        <Radio value={row.name}>{row.name}</Radio>
                        <span className="text-ui text-text-dim">
                          {words.status(row.status)} · {words.type(row.type)}
                        </span>
                        <span className="truncate font-mono text-xs text-text-dim">
                          {row.path}
                          {" · "}
                          {tp("{n} reference|{n} references", row.references)}
                        </span>
                      </span>
                    ))}
                  </RadioGroup>
                )}
              </div>
              <div className="flex flex-wrap gap-2">
                <Button disabled={current === undefined} onClick={() => void act("reload")}>
                  {t("Reload")}
                </Button>
                <Button disabled={current === undefined} onClick={() => void act("unload")}>
                  {t("Unload")}
                </Button>
                <Button disabled={current === undefined} onClick={() => void act("detach")}>
                  {t("Detach")}
                </Button>
                <Button disabled={current === undefined} onClick={() => void act("bind")}>
                  {t("Bind")}
                </Button>
                <Button disabled={current === undefined} onClick={() => void act("bindInsert")}>
                  {t("Bind as insert")}
                </Button>
                <Button
                  disabled={current === undefined}
                  onClick={() => void act("type", current?.type === "Attach" ? "Overlay" : "Attach")}
                >
                  {current?.type === "Overlay" ? t("Make it an attachment") : t("Make it an overlay")}
                </Button>
              </div>
              <FieldGroup legend={t("Saved path")}>
                <Field label={t("Path")} htmlFor={ids.path}>
                  <Input
                    id={ids.path}
                    value={path}
                    disabled={current === undefined}
                    spellCheck={false}
                    className="font-mono"
                    onChange={(event) =>
                      current && setPathDraft({ name: current.name, text: event.target.value })
                    }
                    onKeyDown={(event) => {
                      if (event.key === "Enter") {
                        // Enter sets the path; it never closes the dialog.
                        event.preventDefault();
                        if (path.trim() !== "" && path !== current?.path) void act("path", path.trim());
                      }
                    }}
                  />
                </Field>
                {current?.foundAt === undefined || current.foundAt === "" ? null : (
                  <p className="truncate text-xs text-text-dim">
                    {t("Found at {where}", { where: current.foundAt })}
                  </p>
                )}
                <div className="flex gap-2">
                  <Button
                    disabled={current === undefined || path.trim() === "" || path === current?.path}
                    onClick={() => void act("path", path.trim())}
                  >
                    {t("Change path")}
                  </Button>
                  <Button disabled={current === undefined} onClick={() => openChooser("path")}>
                    {t("Choose a file…")}
                  </Button>
                </div>
              </FieldGroup>
            </TabsContent>
            <TabsContent value="attach" className="flex min-h-0 flex-1 flex-col gap-2 overflow-auto pt-3">
              <FieldGroup legend={t("File")}>
                <RadioGroup
                  aria-label={t("Where the file is")}
                  value={kind}
                  onValueChange={(v) => setKind(v === "path" ? "path" : "file")}
                  className="flex flex-wrap gap-4"
                >
                  <Radio value="file">{t("A file from this computer")}</Radio>
                  <Radio value="path">{t("A path the drawing keeps")}</Radio>
                </RadioGroup>
                {kind === "file" ? (
                  <div className="flex flex-wrap items-center gap-2">
                    <Button onClick={() => openChooser("attach")}>{t("Choose a file…")}</Button>
                    <span className="min-w-0 truncate font-mono text-ui text-text-dim">
                      {attach.path === "" ? t("No file chosen") : attach.path}
                    </span>
                  </div>
                ) : (
                  <Field label={t("Path")} htmlFor={ids.newPath}>
                    <Input
                      id={ids.newPath}
                      value={attach.path}
                      spellCheck={false}
                      className="font-mono"
                      onChange={(event) => {
                        const text = event.target.value;
                        // The name follows the path until the person gives it one of their own.
                        setAttach((a) => ({
                          ...a,
                          path: text,
                          name: a.name === "" || a.name === xrefNameFor(a.path) ? xrefNameFor(text) : a.name,
                        }));
                      }}
                    />
                  </Field>
                )}
              </FieldGroup>
              <FieldGroup legend={t("Reference")}>
                <Field label={t("Name")} htmlFor={ids.name}>
                  <Input
                    id={ids.name}
                    value={attach.name}
                    spellCheck={false}
                    onChange={(event) => setAttach((a) => ({ ...a, name: event.target.value }))}
                  />
                </Field>
                <RadioGroup
                  aria-label={t("Reference type")}
                  value={attach.overlay ? "overlay" : "attach"}
                  onValueChange={(v) => setAttach((a) => ({ ...a, overlay: v === "overlay" }))}
                  className="flex flex-wrap gap-4"
                >
                  <Radio value="attach">{t("Attachment")}</Radio>
                  <Radio value="overlay">{t("Overlay")}</Radio>
                </RadioGroup>
              </FieldGroup>
              <FieldGroup legend={t("Placement")}>
                <div className="grid grid-cols-2 gap-x-4">
                  <Field label={t("X")} htmlFor={ids.x}>
                    <NumberInput
                      id={ids.x}
                      value={attach.at[0]}
                      onValueChange={(x) => setAttach((a) => ({ ...a, at: [x, a.at[1]] }))}
                    />
                  </Field>
                  <Field label={t("Y")} htmlFor={ids.y}>
                    <NumberInput
                      id={ids.y}
                      value={attach.at[1]}
                      onValueChange={(y) => setAttach((a) => ({ ...a, at: [a.at[0], y] }))}
                    />
                  </Field>
                  <Field label={t("Scale")} htmlFor={ids.scale}>
                    <NumberInput
                      id={ids.scale}
                      value={attach.scale}
                      min={Number.MIN_VALUE}
                      onValueChange={(scale) => setAttach((a) => ({ ...a, scale }))}
                    />
                  </Field>
                  <Field label={t("Rotation")} htmlFor={ids.rotation}>
                    <NumberInput
                      id={ids.rotation}
                      value={attach.rotation}
                      onValueChange={(rotation) => setAttach((a) => ({ ...a, rotation }))}
                    />
                  </Field>
                </div>
                <div>
                  <Button onClick={() => void pickPoint()}>{t("Pick the insertion point")}</Button>
                </div>
              </FieldGroup>
              <div>
                <Button variant="primary" disabled={!validAttach(attach)} onClick={() => void doAttach()}>
                  {t("Attach reference")}
                </Button>
              </div>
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
      )}
    </>
  );
}
