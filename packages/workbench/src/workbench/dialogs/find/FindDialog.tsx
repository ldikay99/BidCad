import { Button, Checkbox, cx, Field, Input } from "@bidcad/ui-kit";
import { type KeyboardEvent, useId, useState } from "react";
import { useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { errorText } from "../common/errors.ts";
import {
  type FindMatch,
  type FindOptions,
  type FindResult,
  findParams,
  replaceCall,
  resultFromEngine,
  targetFromProperties,
} from "./model.ts";

/**
 * Find and Replace: text in TEXT, MTEXT, attributes, dimension texts, multileaders and table cells.
 * Find lists the objects (and the engine selects them), Next and Previous zoom to one at a time, Replace
 * changes the one shown and Replace All sends FIND with the replacement.
 */
export function FindDialog({ onClose }: { onClose: () => void }) {
  const { t, tp } = useI18n();
  const session = useEngineSession();
  const [find, setFind] = useState("");
  const [replace, setReplace] = useState("");
  const [options, setOptions] = useState<FindOptions>({ matchCase: false, wholeWord: false });
  const [result, setResult] = useState<FindResult | null>(null);
  const [index, setIndex] = useState(0);
  const [message, setMessage] = useState<string | null>(null);
  const [failed, setFailed] = useState(false);
  const ids = { find: useId(), replace: useId() };

  const matches = result?.matches ?? [];
  const current: FindMatch | undefined = matches[index];

  const report = (text: string, error = false) => {
    setMessage(text);
    setFailed(error);
  };

  /** Selects one object and brings it into view. */
  const show = async (match: FindMatch) => {
    await session.call("selection.set", { handles: [match.handle] });
    await session.runCommand("zoom.object", { handles: [match.handle] }).catch(() => undefined);
  };

  const search = async (): Promise<FindResult | null> => {
    if (find === "") return null;
    try {
      const found = resultFromEngine(await session.runCommand("find", findParams(find, null, options)));
      setResult(found);
      setIndex(0);
      const first = found.matches[0];
      if (first === undefined) report(t("No match for {text}.", { text: find }));
      else {
        report(
          t("{occurrences} in {objects}", {
            occurrences: tp("{n} match|{n} matches", found.total),
            objects: tp("{n} object|{n} objects", found.matches.length),
          }),
        );
        await show(first);
      }
      return found;
    } catch (e) {
      report(errorText(e), true);
      return null;
    }
  };

  const step = async (by: 1 | -1) => {
    if (result === null) {
      await search();
      return;
    }
    if (matches.length === 0) return;
    const next = (index + by + matches.length) % matches.length;
    setIndex(next);
    const match = matches[next];
    if (match !== undefined) await show(match).catch((e) => report(errorText(e), true));
  };

  const replaceCurrent = async () => {
    if (current === undefined) return;
    try {
      const target = targetFromProperties(
        await session.runCommand("properties", { handles: [current.handle] }),
      );
      const call = replaceCall(current.handle, target, find, replace, options);
      if (call === null) {
        report(t("This object is changed by Replace All only."));
        return;
      }
      await session.runCommand(call.id, call.params);
      const rest = matches.filter((m) => m.handle !== current.handle);
      setResult({ matches: rest, total: Math.max(0, (result?.total ?? 0) - current.count) });
      setIndex(rest.length === 0 ? 0 : Math.min(index, rest.length - 1));
      report(t("Replaced in {type}.", { type: current.type }));
      const next = rest[Math.min(index, rest.length - 1)];
      if (next !== undefined) await show(next);
    } catch (e) {
      report(errorText(e), true);
    }
  };

  const replaceAll = async () => {
    if (find === "") return;
    try {
      const answer = await session.runCommand("find", findParams(find, replace, options));
      const done = resultFromEngine(answer);
      setResult(null);
      setIndex(0);
      report(
        t("{replacements} in {objects}", {
          replacements: tp("{n} replacement|{n} replacements", done.total),
          objects: tp("{n} object|{n} objects", done.matches.length),
        }),
      );
    } catch (e) {
      report(errorText(e), true);
    }
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key !== "Enter") return;
    // Enter in a field searches (the dialog's own Close button is the form's submit).
    event.preventDefault();
    event.stopPropagation();
    void (event.shiftKey ? step(-1) : result === null ? search() : step(1));
  };

  return (
    <DialogFrame
      title={t("Find and Replace")}
      description={t("Find text in the drawing and replace it.")}
      size="md"
      onClose={onClose}
      onApply={async () => undefined}
      closeOnly
    >
      <Field label={t("Find what")} htmlFor={ids.find}>
        <Input
          id={ids.find}
          value={find}
          onKeyDown={handleKeyDown}
          onChange={(event) => {
            setFind(event.target.value);
            setResult(null);
          }}
        />
      </Field>
      <Field label={t("Replace with")} htmlFor={ids.replace}>
        <Input
          id={ids.replace}
          value={replace}
          onKeyDown={handleKeyDown}
          onChange={(event) => setReplace(event.target.value)}
        />
      </Field>
      <div className="flex gap-4">
        <Checkbox
          checked={options.matchCase}
          onCheckedChange={(c) => {
            setOptions((o) => ({ ...o, matchCase: c === true }));
            setResult(null);
          }}
        >
          {t("Match case")}
        </Checkbox>
        <Checkbox
          checked={options.wholeWord}
          onCheckedChange={(c) => {
            setOptions((o) => ({ ...o, wholeWord: c === true }));
            setResult(null);
          }}
        >
          {t("Find whole words only")}
        </Checkbox>
      </div>
      <div className="flex flex-wrap gap-2">
        <Button disabled={find === ""} onClick={() => void search()}>
          {t("Find")}
        </Button>
        <Button disabled={matches.length === 0} onClick={() => void step(-1)}>
          {t("Previous")}
        </Button>
        <Button disabled={matches.length === 0} onClick={() => void step(1)}>
          {t("Next")}
        </Button>
        <Button disabled={current === undefined} onClick={() => void replaceCurrent()}>
          {t("Replace")}
        </Button>
        <Button disabled={find === ""} onClick={() => void replaceAll()}>
          {t("Replace All")}
        </Button>
      </div>
      {message === null ? null : (
        <p
          role={failed ? "alert" : "status"}
          className={cx("text-ui", failed ? "text-danger" : "text-text-dim")}
        >
          {message}
        </p>
      )}
      {matches.length > 0 ? (
        <ul
          aria-label={t("Matches")}
          className="m-0 max-h-40 list-none overflow-auto rounded-bc border border-field-border bg-field p-1"
        >
          {matches.map((m, i) => (
            <li key={m.handle}>
              <button
                type="button"
                aria-pressed={i === index}
                onClick={() => {
                  setIndex(i);
                  void show(m).catch((e) => report(errorText(e), true));
                }}
                className={cx(
                  "flex h-6 w-full items-center gap-2 rounded-sm px-2 text-start text-ui",
                  i === index ? "bg-control-active" : "hover:bg-control-hover",
                )}
              >
                <span className="truncate">{m.type}</span>
                <span className="ms-auto text-xs text-text-dim">{m.handle}</span>
              </button>
            </li>
          ))}
        </ul>
      ) : null}
    </DialogFrame>
  );
}
