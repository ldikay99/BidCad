import { Button, cx, Field, Input } from "@bidcad/ui-kit";
import { useId, useState } from "react";
import { type EngineSession, useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { errorText } from "../common/errors.ts";
import { Loaded } from "../common/Loaded.tsx";
import { useEngineLoad } from "../common/useEngineLoad.ts";
import { DimStyleEditor } from "./DimStyleEditor.tsx";
import { styleNamesFromEngine } from "./model.ts";

async function loadStyles(session: EngineSession): Promise<{ current: string; names: string[] }> {
  return styleNamesFromEngine(await session.runCommand("dimstyle.list", {}));
}

type Editing = { kind: "modify"; name: string } | { kind: "new"; base: string } | null;

/**
 * Dimension Style Manager: the drawing's dimension styles. Making one current, renaming and deleting
 * run at once (`dimstyle.current`, `dimstyle.rename`, `dimstyle.delete`); New and Modify open the
 * editor, which saves with `dimstyle`.
 */
export function DimStyleDialog({ onClose }: { onClose: () => void }) {
  const { t } = useI18n();
  const { state, reload } = useEngineLoad(loadStyles);
  return (
    <Loaded
      state={state}
      frame={{
        title: t("Dimension Style Manager"),
        description: t("Create, modify and choose the dimension styles of this drawing."),
        size: "md",
        onClose,
      }}
    >
      {(styles) => <Manager styles={styles} reload={reload} onClose={onClose} />}
    </Loaded>
  );
}

function Manager({
  styles,
  reload,
  onClose,
}: {
  styles: { current: string; names: string[] };
  reload: () => void;
  onClose: () => void;
}) {
  const { t } = useI18n();
  const session = useEngineSession();
  const [selected, setSelected] = useState(styles.current);
  const [editing, setEditing] = useState<Editing>(null);
  const [error, setError] = useState<string | null>(null);
  const [renaming, setRenaming] = useState<string | null>(null);
  const renameId = useId();
  const isStandard = selected.toLowerCase() === "standard";

  const run = async (id: string, params: Record<string, string>, then?: () => void) => {
    try {
      await session.runCommand(id, params);
      setError(null);
      await session.refreshTables();
      then?.();
      reload();
    } catch (e) {
      setError(errorText(e));
    }
  };

  return (
    <>
      <DialogFrame
        title={t("Dimension Style Manager")}
        description={t("Create, modify and choose the dimension styles of this drawing.")}
        size="md"
        bodyClassName="h-[340px] max-h-[75vh] px-5 py-4"
        onClose={onClose}
        onApply={async () => undefined}
        closeOnly
      >
        <div className="grid min-h-0 flex-1 grid-cols-[1fr_140px] gap-3">
          <ul
            aria-label={t("Dimension styles")}
            className="m-0 min-h-0 list-none overflow-auto rounded-bc border border-field-border bg-field p-1"
          >
            {styles.names.map((name) => (
              <li key={name}>
                <button
                  type="button"
                  aria-pressed={name === selected}
                  onClick={() => setSelected(name)}
                  onDoubleClick={() => setEditing({ kind: "modify", name })}
                  className={cx(
                    "flex h-6 w-full items-center gap-2 rounded-sm px-2 text-start text-ui",
                    name === selected ? "bg-control-active" : "hover:bg-control-hover",
                  )}
                >
                  <span className="truncate">{name}</span>
                  {name === styles.current ? (
                    <span className="ms-auto text-xs text-accent">{t("Current")}</span>
                  ) : null}
                </button>
              </li>
            ))}
          </ul>
          <div className="flex flex-col gap-2">
            <Button
              disabled={selected === styles.current}
              onClick={() => void run("dimstyle.current", { name: selected })}
            >
              {t("Set current")}
            </Button>
            <Button onClick={() => setEditing({ kind: "new", base: selected })}>{t("New…")}</Button>
            <Button onClick={() => setEditing({ kind: "modify", name: selected })}>{t("Modify…")}</Button>
            <Button disabled={isStandard} onClick={() => setRenaming(selected)}>
              {t("Rename")}
            </Button>
            <Button
              disabled={isStandard || selected === styles.current}
              onClick={() =>
                void run("dimstyle.delete", { name: selected }, () => setSelected(styles.current))
              }
            >
              {t("Delete")}
            </Button>
          </div>
        </div>
        {renaming === null ? null : (
          <Field label={t("New name for {name}", { name: renaming })} htmlFor={renameId}>
            <Input
              id={renameId}
              autoFocus
              defaultValue={renaming}
              onKeyDown={(event) => {
                if (event.key === "Escape") {
                  event.stopPropagation();
                  setRenaming(null);
                } else if (event.key === "Enter") {
                  event.preventDefault();
                  event.stopPropagation();
                  const to = event.currentTarget.value.trim();
                  if (to !== "" && to !== renaming) {
                    void run("dimstyle.rename", { from: renaming, to }, () => setSelected(to));
                  }
                  setRenaming(null);
                }
              }}
            />
          </Field>
        )}
        {error === null ? null : (
          <p role="alert" className="text-ui text-danger">
            {error}
          </p>
        )}
      </DialogFrame>
      {editing === null ? null : (
        <DimStyleEditor
          base={editing.kind === "modify" ? editing.name : editing.base}
          {...(editing.kind === "new" ? { newName: "" } : {})}
          onSaved={(name) => {
            setSelected(name);
            reload();
          }}
          onClose={() => setEditing(null)}
        />
      )}
    </>
  );
}
