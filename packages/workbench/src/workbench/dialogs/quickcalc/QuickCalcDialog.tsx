import {
  Button,
  Field,
  FieldGroup,
  Input,
  Select,
  type SelectOption,
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
} from "@bidcad/ui-kit";
import { useEffect, useId, useRef, useState } from "react";
import { type EngineSession, useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { errorText } from "../common/errors.ts";
import { Loaded } from "../common/Loaded.tsx";
import { usePick } from "../common/pick.tsx";
import { useEngineLoad } from "../common/useEngineLoad.ts";
import { useQuickCalcLabels } from "./labels.ts";
import {
  type CalcValue,
  expressionText,
  FUNCTIONS,
  type HistoryEntry,
  KEYPAD,
  PICK_POINTS,
  type PickKind,
  pushHistory,
  UNIT_KINDS,
  type UnitInfo,
  type UnitKind,
  unitsFromEngine,
  valueFromEngine,
  variables,
} from "./model.ts";

async function loadUnits(session: EngineSession) {
  return unitsFromEngine(await session.runCommand("cal", { units: true }));
}

/**
 * QuickCalc: a calculator over the engine's `cal` (arithmetic, trigonometry in degrees, points, distances,
 * angles and intersections), a unit converter, and values read from the drawing. The result can go into
 * the expression, or to the command line, where the running command takes it.
 */
export function QuickCalcDialog({ onClose }: { onClose: () => void }) {
  const { t } = useI18n();
  const { state } = useEngineLoad(loadUnits);
  return (
    <Loaded
      state={state}
      frame={{
        title: t("QuickCalc"),
        description: t("Calculate, convert units and read values from the drawing."),
        size: "lg",
        onClose,
      }}
    >
      {(units) => <QuickCalcForm units={units} onClose={onClose} />}
    </Loaded>
  );
}

function QuickCalcForm({ units, onClose }: { units: Record<UnitKind, UnitInfo[]>; onClose: () => void }) {
  const { t } = useI18n();
  const session = useEngineSession();
  const words = useQuickCalcLabels();
  const pick = usePick();
  const input = useRef<HTMLInputElement>(null);
  const caret = useRef<number | null>(null);
  const ids = { expr: useId(), kind: useId(), value: useId(), from: useId(), to: useId() };

  const [tab, setTab] = useState("calculator");
  const [expr, setExpr] = useState("");
  const [result, setResult] = useState<CalcValue | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [history, setHistory] = useState<readonly HistoryEntry[]>([]);
  const [unitKind, setUnitKind] = useState<UnitKind>("length");
  const [from, setFrom] = useState("mm");
  const [to, setTo] = useState("in");
  const [amount, setAmount] = useState("1");
  const [converted, setConverted] = useState<{ text: string; error: string | null }>({
    text: "",
    error: null,
  });

  // The caret goes after what a key inserted.
  useEffect(() => {
    const at = caret.current;
    if (at === null || input.current === null) return;
    caret.current = null;
    input.current.focus();
    input.current.setSelectionRange(at, at);
  });

  const insert = (text: string) => {
    const el = input.current;
    const start = el?.selectionStart ?? expr.length;
    const end = el?.selectionEnd ?? expr.length;
    setExpr(expr.slice(0, start) + text + expr.slice(end));
    caret.current = start + text.length;
  };
  const backspace = () => {
    const el = input.current;
    const start = el?.selectionStart ?? expr.length;
    const end = el?.selectionEnd ?? expr.length;
    const from = start === end ? Math.max(0, start - 1) : start;
    setExpr(expr.slice(0, from) + expr.slice(end));
    caret.current = from;
  };

  const evaluate = async () => {
    if (expr.trim() === "") return;
    try {
      const value = valueFromEngine(await session.runCommand("cal", { expr, vars: variables(result) }));
      setResult(value);
      setError(null);
      setHistory((h) => pushHistory(h, { expr: expr.trim(), text: value.text }));
    } catch (e) {
      setError(errorText(e));
    }
  };

  // The unit converter follows its fields.
  useEffect(() => {
    if (amount.trim() === "") {
      setConverted({ text: "", error: null });
      return;
    }
    let cancelled = false;
    session
      .runCommand("cal", { convert: { type: unitKind, from, to, value: amount } })
      .then(
        (answer) => ({ text: valueFromEngine(answer).number?.toString() ?? "", error: null }),
        (e: unknown) => ({ text: "", error: errorText(e) }),
      )
      .then((next) => {
        if (!cancelled) setConverted(next);
      });
    return () => {
      cancelled = true;
    };
  }, [session, unitKind, from, to, amount]);

  const changeKind = (kind: UnitKind) => {
    setUnitKind(kind);
    const list = units[kind];
    setFrom(list[0]?.id ?? "");
    setTo(list[1]?.id ?? list[0]?.id ?? "");
  };
  const unitOptions: SelectOption[] = units[unitKind].map((u) => ({ value: u.id, label: u.symbol }));

  const read = async (kind: PickKind) => {
    const points: [number, number][] = [];
    try {
      for (let i = 0; i < PICK_POINTS[kind]; i += 1) {
        const outcome = await pick.start({ mode: "point", message: words.pickMessage(kind, i) });
        const point = outcome?.points[0];
        if (point === undefined) return;
        points.push([point[0], point[1]]);
      }
      const value = valueFromEngine(await session.runCommand("cal", { pick: kind, points }));
      setResult(value);
      setHistory((h) => pushHistory(h, { expr: words.pickName(kind), text: value.text }));
      setError(null);
      insert(expressionText(value));
      setTab("calculator");
    } catch (e) {
      setError(errorText(e));
      setTab("calculator");
    }
  };

  const sendToCommandLine = () => {
    if (result === null) return;
    onClose();
    session.commandLine?.type(result.text);
  };

  return (
    <>
      {pick.bar}
      {pick.picking ? null : (
        <DialogFrame
          title={t("QuickCalc")}
          description={t("Calculate, convert units and read values from the drawing.")}
          size="lg"
          bodyClassName="h-[540px] max-h-[85vh] px-5 py-4"
          closeOnly
          onClose={onClose}
          onApply={async () => undefined}
          extraButtons={
            <Button disabled={result === null} onClick={sendToCommandLine}>
              {t("Send to command line")}
            </Button>
          }
        >
          <Tabs value={tab} onValueChange={setTab} className="flex min-h-0 flex-1 flex-col">
            <TabsList>
              <TabsTrigger value="calculator">{t("Calculator")}</TabsTrigger>
              <TabsTrigger value="units">{t("Units")}</TabsTrigger>
              <TabsTrigger value="drawing">{t("From the drawing")}</TabsTrigger>
            </TabsList>
            <TabsContent value="calculator" className="flex min-h-0 flex-1 flex-col gap-2 overflow-auto pt-3">
              <Field label={t("Expression")} htmlFor={ids.expr}>
                <Input
                  ref={input}
                  id={ids.expr}
                  value={expr}
                  spellCheck={false}
                  autoComplete="off"
                  className="font-mono"
                  onChange={(event) => setExpr(event.target.value)}
                  onKeyDown={(event) => {
                    if (event.key === "Enter") {
                      // Enter calculates; it never closes the dialog.
                      event.preventDefault();
                      void evaluate();
                    }
                  }}
                />
              </Field>
              <output
                aria-label={t("Result")}
                aria-live="polite"
                className="min-h-8 rounded-bc border border-field-border bg-field px-2 py-1 font-mono text-lg text-text"
              >
                {error === null ? (result?.text ?? "") : <span className="text-ui text-danger">{error}</span>}
              </output>
              <div className="grid grid-cols-1 gap-3 sm:grid-cols-[minmax(0,15rem)_1fr]">
                <fieldset className="m-0 grid min-w-0 grid-cols-5 gap-1 border-0 p-0">
                  <legend className="sr-only">{t("Keypad")}</legend>
                  {KEYPAD.flat().map((key) => {
                    if (key.kind === "text") {
                      return (
                        <Button
                          key={key.label}
                          aria-label={words.keyName(key.label)}
                          onClick={() => insert(key.insert)}
                        >
                          {key.label}
                        </Button>
                      );
                    }
                    if (key.kind === "back") {
                      return (
                        <Button key="back" aria-label={t("Delete a character")} onClick={backspace}>
                          {t("Del")}
                        </Button>
                      );
                    }
                    if (key.kind === "clear") {
                      return (
                        <Button
                          key="clear"
                          aria-label={t("Clear the expression")}
                          onClick={() => {
                            setExpr("");
                            setError(null);
                            caret.current = 0;
                          }}
                        >
                          {t("Clear")}
                        </Button>
                      );
                    }
                    return (
                      <Button
                        key="equals"
                        variant="primary"
                        aria-label={t("Calculate")}
                        onClick={() => void evaluate()}
                      >
                        =
                      </Button>
                    );
                  })}
                </fieldset>
                <div className="flex min-w-0 flex-col gap-2">
                  {FUNCTIONS.map((group) => (
                    <FieldGroup key={group.group} legend={words.group(group.group)}>
                      <div className="flex flex-wrap gap-1">
                        {group.names.map((name) => (
                          <Button key={name} className="font-mono" onClick={() => insert(`${name}(`)}>
                            {name}
                          </Button>
                        ))}
                      </div>
                    </FieldGroup>
                  ))}
                </div>
              </div>
              <FieldGroup legend={t("History")}>
                {history.length === 0 ? (
                  <p role="status" className="text-ui text-text-dim">
                    {t("Nothing calculated yet.")}
                  </p>
                ) : (
                  <ul
                    aria-label={t("History")}
                    className="m-0 flex max-h-28 list-none flex-col gap-0.5 overflow-auto p-0"
                  >
                    {history.map((entry) => (
                      <li key={entry.id} className="flex items-center gap-2">
                        <button
                          type="button"
                          aria-label={t("Use {expr} = {result}", { expr: entry.expr, result: entry.text })}
                          className="min-w-0 flex-1 truncate rounded-bc px-1 text-start font-mono text-ui text-text hover:bg-control-hover"
                          onClick={() => {
                            setExpr(entry.expr);
                            caret.current = entry.expr.length;
                          }}
                        >
                          {entry.expr} = {entry.text}
                        </button>
                      </li>
                    ))}
                  </ul>
                )}
                <p className="text-xs text-text-dim">{t("ans stands for the last result.")}</p>
              </FieldGroup>
            </TabsContent>
            <TabsContent value="units" className="flex flex-col gap-2 pt-3">
              <FieldGroup legend={t("Convert")}>
                <Field label={t("Quantity")} htmlFor={ids.kind}>
                  <Select
                    id={ids.kind}
                    value={unitKind}
                    onValueChange={(v) => changeKind(v as UnitKind)}
                    options={UNIT_KINDS.map((kind) => ({ value: kind, label: words.unitKind(kind) }))}
                  />
                </Field>
                <Field label={t("Value")} htmlFor={ids.value}>
                  <Input
                    id={ids.value}
                    value={amount}
                    inputMode="decimal"
                    spellCheck={false}
                    className="font-mono"
                    onChange={(event) => setAmount(event.target.value)}
                  />
                </Field>
                <Field label={t("From")} htmlFor={ids.from}>
                  <Select id={ids.from} value={from} onValueChange={setFrom} options={unitOptions} />
                </Field>
                <Field label={t("To")} htmlFor={ids.to}>
                  <Select id={ids.to} value={to} onValueChange={setTo} options={unitOptions} />
                </Field>
              </FieldGroup>
              <output
                aria-label={t("Converted value")}
                aria-live="polite"
                className="min-h-8 rounded-bc border border-field-border bg-field px-2 py-1 font-mono text-lg text-text"
              >
                {converted.error === null ? (
                  converted.text
                ) : (
                  <span className="text-ui text-danger">{converted.error}</span>
                )}
              </output>
              <div>
                <Button
                  disabled={converted.text === ""}
                  onClick={() => {
                    insert(converted.text);
                    setTab("calculator");
                  }}
                >
                  {t("Put in the expression")}
                </Button>
              </div>
            </TabsContent>
            <TabsContent value="drawing" className="flex flex-col gap-2 pt-3">
              <p className="text-ui text-text-dim">
                {t(
                  "Pick points on the drawing: the value goes into the expression. Snaps and tracking work as usual.",
                )}
              </p>
              <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                {(["point", "distance", "angle", "intersection"] as const).map((kind) => (
                  <Button key={kind} onClick={() => void read(kind)}>
                    {words.pickName(kind)}
                  </Button>
                ))}
              </div>
            </TabsContent>
          </Tabs>
        </DialogFrame>
      )}
    </>
  );
}
