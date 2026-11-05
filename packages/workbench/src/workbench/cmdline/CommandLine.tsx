import { IconButton } from "@bidcad/ui-kit";
import { type KeyboardEvent, useEffect, useId, useRef, useState } from "react";
import { takesFreeText, useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { CommandHint } from "../onboarding/CommandHint.tsx";
import { isPrintable } from "../shortcuts/keymap.ts";
import { COMMAND_LINE_ATTRIBUTE } from "../shortcuts/useWorkbenchKeys.ts";
import { type Suggestion, suggest, suggestible } from "./autocomplete.ts";
import { History } from "./History.tsx";
import { PromptLine } from "./PromptLine.tsx";

const LIVE_LINES = 3;

export interface CommandLineProps {
  /**
   * One docked row: the history stays hidden until it is expanded (small screens and short viewports). The
   * command line is always docked below the drawing, never over it, and never wider than 960 px.
   */
  compact?: boolean;
}

/**
 * The docked command line: history, the prompt with clickable keywords, and the input. What is
 * typed goes to the engine as text (`cmd.line`); coordinates, keywords and options are parsed there.
 * Enter or Space submits (empty: Enter, which repeats the last command at `Command:`); Space is typed
 * at free-text prompts. Esc cancels. Up/Down recall earlier inputs, or move through the command
 * suggestions while they are open (Tab completes). F2 expands the history.
 */
export function CommandLine({ compact = false }: CommandLineProps) {
  const { t } = useI18n();
  const session = useEngineSession();
  const prompt = useEngineState((s) => s.prompt);
  const running = useEngineState((s) => s.running);
  const commands = useEngineState((s) => s.commands);
  const recall = useEngineState((s) => s.recall);
  const expanded = useEngineState((s) => s.historyExpanded);
  const status = useEngineState((s) => s.status);
  const [value, setValue] = useState("");
  const [highlight, setHighlight] = useState(-1);
  const [recallIndex, setRecallIndex] = useState<number | null>(null);
  const [closedFor, setClosedFor] = useState<string | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const valueRef = useRef("");
  const listId = useId();

  const suggestions: Suggestion[] =
    closedFor !== value && suggestible(value, running !== null) ? suggest(value, commands) : [];
  const open = suggestions.length > 0;
  const active = open && highlight >= 0 ? suggestions[highlight] : undefined;

  const update = (next: string) => {
    valueRef.current = next;
    setValue(next);
    setHighlight(-1);
  };

  const submit = (text: string) => {
    update("");
    setRecallIndex(null);
    setClosedFor(null);
    void session.submit(text);
  };

  // Other parts of the workbench type into the command line (the focus model) or submit it.
  useEffect(() => {
    session.registerCommandLine({
      focus: () => inputRef.current?.focus({ preventScroll: true }),
      type: (text) => {
        update(valueRef.current + text);
        setRecallIndex(null);
        inputRef.current?.focus({ preventScroll: true });
      },
      submit: () => submit(valueRef.current),
      hasText: () => valueRef.current !== "",
    });
    return () => session.registerCommandLine(null);
  });

  const handleKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    // With dynamic input showing fields beside the cursor, what is typed into an empty command line
    // goes there (as at the desktop, where typed input follows the cursor while DYN is on).
    if (value === "" && event.key !== " " && isPrintable(event)) {
      const dynamic = session.dynamicInput;
      if (dynamic !== null) {
        event.preventDefault();
        dynamic.type(event.key);
        return;
      }
    }
    switch (event.key) {
      case "Enter":
        event.preventDefault();
        submit(active ? active.text : value);
        return;
      case " ":
        if (takesFreeText(prompt)) return;
        event.preventDefault();
        submit(active ? active.text : value);
        return;
      case "Tab": {
        const pick = active ?? suggestions[0];
        if (pick === undefined) return;
        event.preventDefault();
        update(pick.text);
        setClosedFor(pick.text);
        return;
      }
      case "Escape":
        event.preventDefault();
        update("");
        setRecallIndex(null);
        void session.escape();
        return;
      case "ArrowUp":
      case "ArrowDown": {
        event.preventDefault();
        const down = event.key === "ArrowDown";
        if (open) {
          const n = suggestions.length;
          setHighlight((h) => (down ? (h + 1) % n : h <= 0 ? n - 1 : h - 1));
          return;
        }
        if (recall.length === 0) return;
        const from = recallIndex ?? recall.length;
        const next = down ? from + 1 : Math.max(0, from - 1);
        if (next >= recall.length) {
          update("");
          setRecallIndex(null);
        } else {
          const text = recall[next] ?? "";
          update(text);
          setClosedFor(text);
          setRecallIndex(next);
        }
        return;
      }
    }
  };

  const tools = (
    <>
      <IconButton
        icon="copy"
        label={t("Copy history")}
        iconSize={12}
        onClick={() => {
          const text = session.store
            .getState()
            .history.map((l) => l.text)
            .join("\n");
          void navigator.clipboard?.writeText(text).catch(() => undefined);
        }}
      />
      <IconButton
        icon={expanded ? "chevron-down" : "chevron-up"}
        label={expanded ? t("Collapse history (F2)") : t("Expand history (F2)")}
        aria-expanded={expanded}
        iconSize={12}
        onClick={() => session.store.setState({ historyExpanded: !expanded })}
      />
    </>
  );

  return (
    <div className="relative min-w-0 border-t border-cmd-border bg-cmd-bg font-mono text-cmd-text">
      <div className="mx-auto w-full min-w-0 max-w-[960px]">
        <div className="relative">
          <History expanded={expanded} compact={compact} />
          {compact ? null : <div className="absolute end-1 top-1 flex gap-1">{tools}</div>}
        </div>
        {/*
         * One row high, always: a long prompt wraps upwards over the history instead of making the row (and so
         * the drawing above it) taller, so the canvas never resizes while a command asks for points.
         */}
        <div className="relative h-[calc(var(--bc-control-height)+1px)]">
          <div className="absolute inset-x-0 bottom-0 z-1 flex flex-wrap items-center gap-x-2 border-t border-cmd-border bg-cmd-bg px-3 py-1">
            <PromptLine />
            <input
              ref={inputRef}
              {...{ [COMMAND_LINE_ATTRIBUTE]: "" }}
              aria-label={t("Command line")}
              aria-autocomplete="list"
              aria-controls={open ? listId : undefined}
              aria-activedescendant={active ? `${listId}-${active.command.id}` : undefined}
              autoComplete="off"
              autoCapitalize="off"
              autoCorrect="off"
              spellCheck={false}
              placeholder={status === "ready" ? t("Type a command") : undefined}
              value={value}
              onChange={(event) => {
                update(event.currentTarget.value);
                setRecallIndex(null);
                setClosedFor(null);
              }}
              onKeyDown={handleKeyDown}
              className="min-h-[max(1rem,calc(var(--bc-control-height)-0.5rem))] min-w-24 flex-1 bg-transparent text-cmd-text outline-none placeholder:text-text-faint"
            />
            {compact ? <div className="flex shrink-0 gap-1">{tools}</div> : null}
            <CommandHint idle={value === "" && running === null} compact={compact} />
            {open ? (
              <div
                id={listId}
                role="listbox"
                aria-label={t("Matching commands")}
                className="absolute bottom-full start-2 mb-1 max-h-64 min-w-64 overflow-auto rounded-bc border border-field-border bg-chrome-alt py-1 shadow-lg"
              >
                {suggestions.map((s, i) => (
                  // biome-ignore lint/a11y/useKeyWithClickEvents: options are chosen from the input with the arrow keys and Enter (aria-activedescendant); the click is the pointer path.
                  <div
                    key={s.command.id}
                    id={`${listId}-${s.command.id}`}
                    role="option"
                    aria-selected={i === highlight}
                    tabIndex={-1}
                    className={
                      i === highlight
                        ? "flex cursor-default gap-3 bg-accent px-3 text-text-on-accent"
                        : "flex cursor-default gap-3 px-3 text-text hover:bg-control-hover"
                    }
                    onMouseDown={(event) => event.preventDefault()}
                    onClick={() => submit(s.text)}
                  >
                    <span className="font-semibold">{s.text.toUpperCase()}</span>
                    {s.alias === null ? null : (
                      <span className="text-text-dim">({s.alias.toUpperCase()})</span>
                    )}
                    <span className="ms-auto truncate font-sans">{s.command.label}</span>
                  </div>
                ))}
              </div>
            ) : null}
          </div>
        </div>
      </div>
      <LiveRegion />
    </div>
  );
}

/** Mirrors the prompt and the newest history lines for screen readers (polite, additions only). */
function LiveRegion() {
  const { t } = useI18n();
  const promptText = useEngineState((s) => s.promptText);
  const history = useEngineState((s) => s.history);
  const recent = history.slice(-LIVE_LINES);
  return (
    <div role="log" aria-label={t("Command prompt")} aria-live="polite" className="sr-only">
      {recent.map((line) => (
        <p key={line.id}>{line.text}</p>
      ))}
      <p key={`prompt-${history.length}`}>{promptText}</p>
    </div>
  );
}
