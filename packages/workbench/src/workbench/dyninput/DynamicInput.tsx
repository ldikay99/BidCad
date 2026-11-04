import type { Point, Prompt } from "@bidcad/engine-client";
import { type KeyboardEvent, useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { useCursorState, useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { DYNAMIC_INPUT_ATTRIBUTE } from "../shortcuts/useWorkbenchKeys.ts";
import {
  acceptsDynamicInput,
  BUBBLE_OFFSET,
  composeEntry,
  type DynContext,
  type DynField,
  dynFields,
  formatLive,
  liveValues,
  nextField,
  placeBubble,
  separatorTarget,
  type Typed,
} from "./model.ts";

/**
 * Dynamic input (DYN, F12): beside the cursor while a command asks for a point it shows the prompt and
 * input fields (X and Y for the first point; distance and angle from the base point after that). Typing
 * goes into the focused field, Tab moves between fields, Enter sends the entry to the engine, Down
 * opens the prompt's options. Off when DYN is off.
 */
export function DynamicInput() {
  const dynmode = useEngineState((s) => s.drafting?.dynmode ?? false);
  const cartesian = useEngineState((s) => s.drafting?.dynpiCartesian ?? false);
  const absolute = useEngineState((s) => s.drafting?.dynpiAbsolute ?? false);
  const showPrompt = useEngineState((s) => s.drafting?.dynprompt ?? true);
  const prompt = useEngineState((s) => s.prompt);
  const running = useEngineState((s) => s.running);
  const serial = useEngineState((s) => s.promptSerial);
  const pointer = useCursorState((s) => s.pointer);
  const snapped = useCursorState((s) => s.cursor?.snapped ?? null);
  if (!dynmode || running === null || !acceptsDynamicInput(prompt) || pointer === null || snapped === null) {
    return null;
  }
  const ctx: DynContext = { base: prompt.base, cartesian, absolute };
  return (
    <DynamicFields
      key={serial}
      ctx={ctx}
      prompt={prompt}
      showPrompt={showPrompt}
      pointer={pointer}
      cursor={snapped}
    />
  );
}

interface DynamicFieldsProps {
  ctx: DynContext;
  prompt: Prompt;
  showPrompt: boolean;
  pointer: Point;
  cursor: Point;
}

function DynamicFields({ ctx, prompt, showPrompt, pointer, cursor }: DynamicFieldsProps) {
  const { t } = useI18n();
  const session = useEngineSession();
  const fields = dynFields(ctx);
  const live = liveValues(ctx, cursor);
  const [typed, setTyped] = useState<Typed>({});
  const [options, setOptions] = useState<number | null>(null);
  const inputs = useRef(new Map<DynField, HTMLInputElement>());
  const typedRef = useRef<Typed>({});
  const listId = useId();
  const boxRef = useRef<HTMLFieldSetElement>(null);
  const first = fields[0] ?? "x";

  // Inside the canvas: flipped to the left of or above the pointer near the right or bottom edge. Measured
  // after every render (the prompt, the options list and the values change the size), before paint.
  useLayoutEffect(() => {
    const box = boxRef.current;
    const area = box?.offsetParent;
    if (box === null || !(area instanceof HTMLElement)) return;
    const at = placeBubble(
      pointer,
      { width: box.offsetWidth, height: box.offsetHeight },
      { width: area.clientWidth, height: area.clientHeight },
    );
    box.style.left = `${at.x}px`;
    box.style.top = `${at.y}px`;
  });

  const update = (next: Typed) => {
    typedRef.current = next;
    setTyped(next);
  };

  const focusField = (field: DynField) => {
    const el = inputs.current.get(field);
    if (el === undefined) return;
    // A field gets typed into once it has the focus: its live value becomes the hint.
    if (typedRef.current[field] === undefined) update({ ...typedRef.current, [field]: "" });
    el.focus({ preventScroll: true });
  };

  // The workbench sends typing here while the fields show.
  useEffect(() => {
    session.registerDynamicInput({
      active: () => true,
      type: (text) => {
        const focused = [...inputs.current.entries()].find(([, el]) => el === document.activeElement)?.[0];
        const field = focused ?? first;
        const target = separatorTarget(field, text);
        if (target !== null) {
          focusField(target);
          return;
        }
        update({ ...typedRef.current, [field]: (typedRef.current[field] ?? "") + text });
        inputs.current.get(field)?.focus({ preventScroll: true });
      },
    });
    return () => session.registerDynamicInput(null);
  });

  const done = () => {
    update({});
    session.commandLine?.focus();
  };

  const submit = () => {
    const entry = composeEntry(ctx, typedRef.current, live);
    done();
    void session.submit(entry ?? "");
  };

  const handleKeyDown = (field: DynField, event: KeyboardEvent<HTMLInputElement>) => {
    const keywords = prompt.keywords;
    if (options !== null) {
      if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        event.preventDefault();
        const n = keywords.length;
        setOptions((i) => ((i ?? 0) + (event.key === "ArrowDown" ? 1 : n - 1)) % n);
        return;
      }
      if (event.key === "Enter") {
        event.preventDefault();
        const k = keywords[options];
        setOptions(null);
        if (k !== undefined) {
          done();
          void session.answerKeyword(k);
        }
        return;
      }
      if (event.key === "Escape") {
        event.preventDefault();
        setOptions(null);
        return;
      }
    }
    const target = separatorTarget(field, event.key);
    if (target !== null) {
      event.preventDefault();
      focusField(target);
      return;
    }
    switch (event.key) {
      case "Tab":
        event.preventDefault();
        focusField(nextField(fields, field, event.shiftKey));
        return;
      case "Enter":
      case " ":
        event.preventDefault();
        submit();
        return;
      case "Escape":
        event.preventDefault();
        done();
        void session.escape();
        return;
      case "ArrowDown":
        if (keywords.length > 0) {
          event.preventDefault();
          setOptions(0);
        }
        return;
    }
  };

  const label: Record<DynField, string> = {
    x: t("X"),
    y: t("Y"),
    distance: t("Distance"),
    angle: t("Angle"),
  };

  return (
    <fieldset
      aria-label={t("Dynamic input")}
      data-testid="dynamic-input"
      ref={boxRef}
      className="pointer-events-auto absolute z-(--bc-z-overlay) m-0 flex min-w-0 flex-col gap-1 border-0 p-0 font-mono text-xs"
      style={{ left: pointer.x + BUBBLE_OFFSET, top: pointer.y + BUBBLE_OFFSET }}
    >
      {showPrompt ? (
        <div className="max-w-80 truncate rounded-sm border border-field-border bg-chrome-alt px-2 py-0.5 text-text shadow">
          {prompt.message}
          {prompt.keywords.length > 0 ? (
            <button
              type="button"
              tabIndex={-1}
              aria-expanded={options !== null}
              aria-controls={options !== null ? listId : undefined}
              className="ms-2 cursor-pointer text-cmd-keyword hover:underline"
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => setOptions(options === null ? 0 : null)}
            >
              {t("Options")}
            </button>
          ) : null}
        </div>
      ) : null}
      <div className="flex items-center gap-1">
        {fields.map((field, i) => (
          <span key={field} className="flex items-center gap-1">
            {i > 0 ? (
              <span aria-hidden="true" className="text-text-dim">
                {fields.includes("angle") ? "<" : ","}
              </span>
            ) : null}
            <input
              ref={(el) => {
                if (el === null) inputs.current.delete(field);
                else inputs.current.set(field, el);
              }}
              {...{ [DYNAMIC_INPUT_ATTRIBUTE]: "" }}
              aria-label={label[field]}
              data-field={field}
              data-locked={typed[field] !== undefined && typed[field] !== "" ? "" : undefined}
              autoComplete="off"
              spellCheck={false}
              value={typed[field] ?? formatLive(field, live[field])}
              placeholder={formatLive(field, live[field])}
              onFocus={() => {
                if (typedRef.current[field] === undefined) update({ ...typedRef.current, [field]: "" });
              }}
              onChange={(event) => update({ ...typedRef.current, [field]: event.currentTarget.value })}
              onKeyDown={(event) => handleKeyDown(field, event)}
              className="w-24 rounded-sm border border-field-border bg-field px-1 text-text tabular-nums outline-none placeholder:text-text-dim focus:border-accent data-locked:border-accent"
            />
          </span>
        ))}
      </div>
      {options !== null ? (
        <div
          id={listId}
          role="listbox"
          aria-label={t("Options")}
          className="w-max rounded-sm border border-field-border bg-chrome-alt py-0.5 shadow-lg"
        >
          {prompt.keywords.map((k, i) => (
            // biome-ignore lint/a11y/useKeyWithClickEvents: the options are chosen from the field with the arrow keys and Enter; the click is the pointer path.
            <div
              key={k}
              role="option"
              tabIndex={-1}
              aria-selected={i === options}
              className={
                i === options
                  ? "cursor-default bg-accent px-2 text-text-on-accent"
                  : "cursor-default px-2 text-text hover:bg-control-hover"
              }
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => {
                setOptions(null);
                done();
                void session.answerKeyword(k);
              }}
            >
              {k}
            </div>
          ))}
        </div>
      ) : null}
    </fieldset>
  );
}
