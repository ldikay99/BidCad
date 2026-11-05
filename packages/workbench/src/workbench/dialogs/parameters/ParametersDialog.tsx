import { Button, Input } from "@bidcad/ui-kit";
import { useState } from "react";
import { type EngineSession, useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { Loaded } from "../common/Loaded.tsx";
import { useEngineLoad } from "../common/useEngineLoad.ts";
import {
  type EditRow,
  editRows,
  formatValue,
  newRow,
  type ParameterRow,
  parameterCalls,
  type RowProblem,
  rowProblems,
  rowsFromEngine,
} from "./model.ts";

async function loadParameters(session: EngineSession): Promise<ParameterRow[]> {
  return rowsFromEngine(await session.runCommand("parameters", {}));
}

/**
 * Parameters Manager: the dimensional constraints' names and the user parameters, each with an expression
 * the engine evaluates (`width/2 + 1`, other parameters, functions). OK sends one `parameters` command per
 * change; the engine re-solves the drawing and refuses an expression that does not evaluate.
 */
export function ParametersDialog({ onClose }: { onClose: () => void }) {
  const { t } = useI18n();
  const { state } = useEngineLoad(loadParameters);
  return (
    <Loaded
      state={state}
      frame={{
        title: t("Parameters Manager"),
        description: t(
          "Name the values that drive the constraints of this drawing and write them as expressions.",
        ),
        size: "lg",
        onClose,
      }}
    >
      {(rows) => <ParametersForm initial={rows} onClose={onClose} />}
    </Loaded>
  );
}

function ParametersForm({ initial, onClose }: { initial: readonly ParameterRow[]; onClose: () => void }) {
  const { t } = useI18n();
  const session = useEngineSession();
  const [saved, setSaved] = useState(initial);
  const [rows, setRows] = useState(() => editRows(initial));
  const [nextId, setNextId] = useState(initial.length);

  const problems = rowProblems(rows);
  const calls = parameterCalls(saved, rows);
  const edit = (id: number, patch: Partial<EditRow>) =>
    setRows((all) => all.map((row) => (row.id === id ? { ...row, ...patch } : row)));
  const problemText = (problem: RowProblem | undefined): string | undefined => {
    if (problem === "name") return t("A name starts with a letter or _ and holds letters, digits and _.");
    if (problem === "duplicate") return t("Another parameter has this name.");
    if (problem === "expression") return t("Write the expression.");
    return undefined;
  };

  const apply = async () => {
    let done = 0;
    try {
      for (const call of calls) {
        await session.runCommand(call.id, call.params);
        done += 1;
      }
    } finally {
      // What was applied before a refusal is in the drawing: show what the engine holds now. A refusal of
      // the first change leaves the edits as typed, so they can be corrected.
      if (done > 0) {
        const fresh = await loadParameters(session).catch(() => null);
        if (fresh !== null) {
          setSaved(fresh);
          setRows(editRows(fresh));
          setNextId(fresh.length);
        }
        await session.refreshTables();
      }
    }
  };

  const shown = rows.filter((row) => !row.removed);
  return (
    <DialogFrame
      title={t("Parameters Manager")}
      description={t(
        "Name the values that drive the constraints of this drawing and write them as expressions.",
      )}
      size="lg"
      bodyClassName="h-[480px] max-h-[80vh] px-5 py-4"
      onClose={onClose}
      onApply={apply}
      unchanged={calls.length === 0}
      disabled={problems.size > 0}
      extraButtons={
        <Button
          onClick={() => {
            setRows((all) => [...all, newRow(nextId)]);
            setNextId((n) => n + 1);
          }}
        >
          {t("New parameter")}
        </Button>
      }
    >
      <div className="min-h-0 flex-1 overflow-auto rounded-bc border border-field-border bg-field">
        {shown.length === 0 ? (
          <p role="status" className="p-3 text-text-dim">
            {t("No parameters yet. Add one, or add a dimensional constraint to the drawing.")}
          </p>
        ) : (
          <ul aria-label={t("Parameters")} className="m-0 flex list-none flex-col p-0">
            <li
              aria-hidden="true"
              className="sticky top-0 hidden grid-cols-[9rem_1fr_7rem_1fr_5.5rem] gap-2 bg-chrome-alt px-2 py-1 text-xs font-semibold text-text-dim sm:grid"
            >
              <span>{t("Name")}</span>
              <span>{t("Expression")}</span>
              <span>{t("Value")}</span>
              <span>{t("Note")}</span>
              <span />
            </li>
            {shown.map((row) => (
              <ParameterLine
                key={row.id}
                row={row}
                problem={problemText(problems.get(row.id))}
                onEdit={(patch) => edit(row.id, patch)}
              />
            ))}
          </ul>
        )}
      </div>
      <p className="text-xs text-text-dim">
        {t(
          "Expressions use numbers, parameter names, + - * / ^, parentheses and functions such as sqrt, sin and max.",
        )}
      </p>
    </DialogFrame>
  );
}

function ParameterLine({
  row,
  problem,
  onEdit,
}: {
  row: EditRow;
  problem: string | undefined;
  onEdit: (patch: Partial<EditRow>) => void;
}) {
  const { t } = useI18n();
  const dimensional = row.kind === "dimensional";
  const label = row.name === "" ? t("New parameter") : row.name;
  const value =
    row.originalName === null || row.error !== null
      ? null
      : row.value === null
        ? null
        : formatValue(row.value);
  return (
    <li className="grid grid-cols-2 items-center gap-2 border-b border-panel-border px-2 py-1.5 sm:grid-cols-[9rem_1fr_7rem_1fr_5.5rem]">
      <Input
        value={row.name}
        spellCheck={false}
        aria-label={t("Name of {name}", { name: label })}
        aria-invalid={problem === undefined ? undefined : true}
        className="font-mono"
        onChange={(event) => onEdit({ name: event.target.value })}
      />
      <Input
        value={row.expr}
        spellCheck={false}
        aria-label={t("Expression of {name}", { name: label })}
        aria-invalid={problem === undefined ? undefined : true}
        className="font-mono"
        onChange={(event) => onEdit({ expr: event.target.value })}
      />
      <output
        aria-label={t("Value of {name}", { name: label })}
        className={
          row.error === null ? "truncate font-mono text-ui text-text" : "truncate text-ui text-danger"
        }
      >
        {row.error ?? value ?? t("Not evaluated yet")}
      </output>
      {dimensional ? (
        <span className="truncate text-ui text-text-dim">{row.description}</span>
      ) : (
        <Input
          value={row.description}
          aria-label={t("Note of {name}", { name: label })}
          onChange={(event) => onEdit({ description: event.target.value })}
        />
      )}
      {dimensional ? (
        <span className="text-xs text-text-faint">{t("Constraint")}</span>
      ) : (
        <Button aria-label={t("Delete {name}", { name: label })} onClick={() => onEdit({ removed: true })}>
          {t("Delete")}
        </Button>
      )}
      {problem === undefined ? null : (
        <p role="alert" className="col-span-full text-xs text-danger">
          {problem}
        </p>
      )}
    </li>
  );
}
