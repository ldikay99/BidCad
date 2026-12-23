import type { CommandInfo } from "@bidcad/engine-client";
import { Button, Combobox, cx, Field, FieldGroup, Input } from "@bidcad/ui-kit";
import { type KeyboardEvent, useId, useMemo, useState } from "react";
import { useEngineSession, useEngineState } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { useMenuText } from "../../menus/useMenuText.ts";
import {
  type BindingProblem,
  buildKeymap,
  checkBinding,
  chordOf,
  findConflicts,
  listShortcuts,
  type ShortcutRow,
} from "../../shortcuts/keymap.ts";
import { shortcutStoreOf, useShortcuts } from "../../shortcuts/store.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import {
  type ActionKind,
  commandFromInput,
  describeAction,
  type FixedActionLabel,
  filterRows,
} from "./model.ts";

/** Keys that only hold a modifier: pressing one is not yet a shortcut. */
const MODIFIER_KEYS = new Set(["Control", "Shift", "Alt", "Meta", "AltGraph", "OS"]);

/**
 * Keyboard Shortcuts: every shortcut of the workbench (the built-in keys, those of the engine's commands
 * and the person's own) and the way to change them. A shortcut is typed by pressing its keys; one that
 * already runs something else asks before it takes the key over. Changes are kept at once.
 */
export function KeyboardShortcutsDialog({ onClose }: { onClose: () => void }) {
  const { t } = useI18n();
  const session = useEngineSession();
  const commands = useEngineState((s) => s.commands);
  const overrides = useShortcuts(session, (s) => s.overrides);
  const store = shortcutStoreOf(session);
  const [filter, setFilter] = useState("");
  const [selected, setSelected] = useState<string | null>(null);
  const [action, setAction] = useState("");
  /** The action of the row chosen from the list: it names things a typed command name cannot (a mode). */
  const [pickedAction, setPickedAction] = useState<string | null>(null);
  const [chord, setChord] = useState("");
  const [problem, setProblem] = useState<BindingProblem | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const ids = { filter: useId(), action: useId(), chord: useId() };
  const { options: commandOptions, haystack } = useMemo(() => commandChoices(commands), [commands]);

  const text = useMenuText();
  /** The name typed into the Command field: the English registry name, which the command lookup accepts. */
  const label = (row: ShortcutRow): string => actionText(describeAction(row.action, commands), t);
  /** The name shown in the list: command names in the language in force. */
  const shownLabel = (row: ShortcutRow): string => actionText(describeAction(row.action, commands), t, text);
  const rows = listShortcuts(commands, overrides);
  const shown = filterRows(rows, filter, (row) => `${label(row)} ${shownLabel(row)}`);
  const conflicts = new Set(findConflicts(commands, overrides).map((r) => r.chord));
  const command = commandFromInput(action, commands);
  const actionId = pickedAction ?? (command === undefined ? null : `command:${command.id}`);

  const select = (row: ShortcutRow) => {
    setSelected(row.chord);
    setPickedAction(row.action);
    setAction(label(row));
    setChord(row.chord);
    setProblem(null);
    setNotice(null);
  };

  const capture = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Tab" || event.key === "Escape") return;
    event.preventDefault();
    event.stopPropagation();
    if (MODIFIER_KEYS.has(event.key)) return;
    setChord(chordOf(event));
    setProblem(null);
    setNotice(null);
  };

  const problemText = (p: BindingProblem): string => {
    switch (p.kind) {
      case "conflict":
        return t("{chord} already runs {action}.", {
          chord: p.chord,
          action: actionText(describeAction(p.existing.action, commands), t),
        });
      case "reserved":
        return t("{chord} belongs to the browser or the command line.", { chord: p.chord });
      case "typing":
        return t("{chord} would type at the command line: use a function key or Ctrl or Alt with it.", {
          chord: p.chord,
        });
      case "unknown":
        return t("Choose a command for the shortcut.");
    }
  };

  const assign = (replace: boolean) => {
    if (actionId === null || chord === "") {
      setNotice(t("Choose a command and press its keys."));
      return;
    }
    const failed = store.getState().bind(commands, chord, actionId, replace);
    setProblem(failed);
    setNotice(
      failed === null ? t("{chord} now runs {action}.", { chord, action: action || actionId }) : null,
    );
  };

  const check =
    actionId === null || chord === ""
      ? null
      : checkBinding(buildKeymap(commands, overrides), chord, actionId);
  const shownProblem = problem ?? check;
  const selectedRow = rows.find((r) => r.chord === selected);

  return (
    <DialogFrame
      title={t("Keyboard Shortcuts")}
      description={t("See and change the keys that run commands.")}
      size="lg"
      bodyClassName="h-[520px] max-h-[80vh] px-5 py-4"
      onClose={onClose}
      onApply={async () => undefined}
      closeOnly
      extraButtons={
        <Button disabled={Object.keys(overrides).length === 0} onClick={() => store.getState().resetAll()}>
          {t("Reset all")}
        </Button>
      }
    >
      <Field label={t("Search")} htmlFor={ids.filter}>
        <Input
          id={ids.filter}
          value={filter}
          placeholder={t("Command or key")}
          onChange={(event) => setFilter(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter") event.preventDefault();
          }}
        />
      </Field>
      <div className="min-h-0 flex-1 overflow-auto rounded-bc border border-field-border bg-field">
        <table aria-label={t("Shortcuts")} className="w-full border-collapse text-ui">
          <thead className="sticky top-0 bg-chrome-alt text-xs text-text-dim">
            <tr>
              <th scope="col" className="px-2 py-1 text-start font-semibold">
                {t("Command")}
              </th>
              <th scope="col" className="px-2 py-1 text-start font-semibold">
                {t("Shortcut")}
              </th>
              <th scope="col" className="px-2 py-1 text-start font-semibold">
                {t("Source")}
              </th>
            </tr>
          </thead>
          <tbody>
            {shown.map((row) => (
              <tr
                key={row.chord}
                className={cx(row.chord === selected ? "bg-control-active" : "hover:bg-control-hover")}
              >
                <th scope="row" className="p-0 text-start font-normal">
                  <button
                    type="button"
                    aria-pressed={row.chord === selected}
                    onClick={() => select(row)}
                    className="block w-full px-2 py-1 text-start"
                  >
                    {shownLabel(row)}
                  </button>
                </th>
                <td className="px-2 py-1 font-mono">{row.chord}</td>
                <td className="px-2 py-1 text-text-dim">
                  {sourceText(row, t)}
                  {conflicts.has(row.chord) ? ` · ${t("Replaces another action")}` : ""}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <FieldGroup legend={t("Assign a shortcut")}>
        <Field label={t("Command")} htmlFor={ids.action}>
          <Combobox
            id={ids.action}
            value={action}
            placeholder={t("Command name")}
            options={commandOptions}
            filter={(option, query) =>
              (haystack.get(option.value) ?? "").includes(query.trim().toLowerCase())
            }
            emptyText={t("No command matches.")}
            toggleLabel={t("List")}
            onValueChange={(value) => {
              setAction(value);
              setPickedAction(null);
              setNotice(null);
              setProblem(null);
            }}
            // Enter never submits the dialog from here.
            onKeyDown={(event) => {
              if (event.key === "Enter") event.preventDefault();
            }}
          />
        </Field>
        <Field label={t("Press the keys")} htmlFor={ids.chord}>
          <Input
            id={ids.chord}
            readOnly
            value={chord}
            placeholder={t("Press the keys")}
            onKeyDown={capture}
          />
        </Field>
        <div className="flex flex-wrap items-center gap-2">
          <Button
            disabled={actionId === null || chord === "" || (check !== null && check.kind !== "conflict")}
            onClick={() => assign(false)}
          >
            {t("Assign")}
          </Button>
          {check?.kind === "conflict" || problem?.kind === "conflict" ? (
            <Button onClick={() => assign(true)}>{t("Replace")}</Button>
          ) : null}
          <Button
            disabled={selectedRow === undefined}
            onClick={() => {
              if (selectedRow !== undefined) store.getState().unbind(selectedRow.chord);
              setSelected(null);
            }}
          >
            {t("Remove")}
          </Button>
          <Button
            disabled={selectedRow === undefined || selectedRow.source !== "user"}
            onClick={() => {
              if (selectedRow !== undefined) store.getState().reset(selectedRow.chord);
            }}
          >
            {t("Restore")}
          </Button>
        </div>
        {shownProblem === null ? null : (
          <p role="alert" className="text-ui text-danger">
            {problemText(shownProblem)}
          </p>
        )}
        {notice === null ? null : (
          <p role="status" className="text-ui text-text-dim">
            {notice}
          </p>
        )}
      </FieldGroup>
    </DialogFrame>
  );
}

/**
 * The suggestions of the Command field: one per command name (the first of a repeated name, as the lookup
 * of a typed name finds it), and the lower-case text each one is searched in (id, name and aliases).
 */
function commandChoices(commands: readonly CommandInfo[]) {
  const seen = new Set<string>();
  const options: { value: string; description: string }[] = [];
  const haystack = new Map<string, string>();
  for (const c of commands) {
    if (seen.has(c.label)) continue;
    seen.add(c.label);
    options.push({ value: c.label, description: c.id });
    haystack.set(c.label, [c.label, c.id, ...c.aliases].join("\n").toLowerCase());
  }
  return { options, haystack };
}

function sourceText(row: ShortcutRow, t: ReturnType<typeof useI18n>["t"]): string {
  switch (row.source) {
    case "default":
      return t("Built in");
    case "registry":
      return t("Command");
    case "user":
      return t("Custom");
  }
}

/** `translate` (the menu table) turns a registry command name into the language in force; without it the name stays English. */
function actionText(
  kind: ActionKind,
  t: ReturnType<typeof useI18n>["t"],
  translate?: (name: string) => string,
): string {
  switch (kind.kind) {
    case "mode":
      return t("Toggle {mode}", { mode: kind.mode });
    case "command":
      return translate === undefined ? kind.label : translate(kind.label);
    case "fixed":
      return fixedText(kind.label, t);
  }
}

function fixedText(label: FixedActionLabel, t: ReturnType<typeof useI18n>["t"]): string {
  switch (label) {
    case "Command history":
      return t("Command history");
    case "Cycle through overlapping objects":
      return t("Cycle through overlapping objects");
    case "New drawing":
      return t("New drawing");
    case "Open a drawing":
      return t("Open a drawing");
    case "Save":
      return t("Save");
    case "Save As":
      return t("Save As");
    case "Only the drawing":
      return t("Only the drawing");
  }
}
