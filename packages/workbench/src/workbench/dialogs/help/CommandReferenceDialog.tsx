// biome-ignore-all lint/a11y/useSemanticElements: a virtualized list cannot be a <select>: its rows are positioned absolutely, so the ARIA listbox roles carry the semantics.
import { cx, Input, Tooltip } from "@bidcad/ui-kit";
import { useVirtualizer } from "@tanstack/react-virtual";
import { type KeyboardEvent, useId, useRef, useState } from "react";
import { useEngineSession, useEngineState } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { useMenuText } from "../../menus/useMenuText.ts";
import { normalizeChord } from "../../shortcuts/keymap.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { useDialogs } from "../DialogsProvider.tsx";
import { runCommandOrDialog } from "../runCommand.ts";
import { filterReference, type ReferenceRow, referenceRows } from "./model.ts";

const ROW_HEIGHT = 40;

/**
 * Command Reference (Help, F1): every command of the registry with its aliases and shortcut, searchable
 * by id, alias, label or menu. Choosing a command closes the dialog and starts it the way the menus do.
 * The search field drives the list (arrows move, Enter starts); the list is virtualized.
 */
export function CommandReferenceDialog({ onClose }: { onClose: () => void }) {
  "use no memo"; // `useVirtualizer` returns a stable object that changes inside: memoized rows would not scroll.
  const { t, tp } = useI18n();
  const session = useEngineSession();
  const dialogs = useDialogs();
  const menuText = useMenuText();
  const commands = useEngineState((s) => s.commands);
  const [query, setQuery] = useState("");
  const [activeIndex, setActiveIndex] = useState(0);
  const scrollRef = useRef<HTMLDivElement>(null);
  const listId = useId();
  const searchId = useId();

  const rows = referenceRows(commands);
  const shown = filterReference(rows, query, menuText);
  const active = Math.min(activeIndex, Math.max(0, shown.length - 1));
  const virtualizer = useVirtualizer({
    count: shown.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => ROW_HEIGHT,
    overscan: 8,
  });
  const optionId = (index: number) => `${listId}-${index}`;

  const start = (row: ReferenceRow | undefined) => {
    if (row === undefined || !row.enabled) return;
    onClose();
    runCommandOrDialog(session, dialogs, row.id, row.interactive);
  };

  const move = (index: number) => {
    if (shown.length === 0) return;
    const next = Math.min(shown.length - 1, Math.max(0, index));
    setActiveIndex(next);
    virtualizer.scrollToIndex(next);
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    switch (event.key) {
      case "ArrowDown":
        event.preventDefault();
        move(active + 1);
        return;
      case "ArrowUp":
        event.preventDefault();
        move(active - 1);
        return;
      case "PageDown":
        event.preventDefault();
        move(active + 8);
        return;
      case "PageUp":
        event.preventDefault();
        move(active - 8);
        return;
      case "Enter":
        // Enter starts the highlighted command; it must not submit the dialog's own form.
        event.preventDefault();
        start(shown[active]);
        return;
    }
  };

  return (
    <DialogFrame
      title={t("Command Reference")}
      description={t("Search the commands, their aliases and shortcuts, and start one.")}
      size="lg"
      bodyClassName="h-[480px] max-h-[75vh] p-0"
      onClose={onClose}
      onApply={async () => undefined}
      unchanged
      closeOnly
    >
      <div className="flex min-h-0 flex-1 flex-col">
        <div className="flex items-center gap-2 border-b border-panel-border px-3 py-2">
          <label htmlFor={searchId} className="shrink-0 text-ui whitespace-nowrap text-text-dim">
            {t("Search commands")}
          </label>
          <Input
            id={searchId}
            type="search"
            role="combobox"
            aria-expanded="true"
            aria-controls={listId}
            aria-autocomplete="list"
            aria-activedescendant={shown.length > 0 ? optionId(active) : undefined}
            autoFocus
            autoComplete="off"
            spellCheck={false}
            value={query}
            onChange={(event) => {
              setQuery(event.target.value);
              setActiveIndex(0);
            }}
            onKeyDown={handleKeyDown}
          />
          <span aria-live="polite" className="shrink-0 text-xs whitespace-nowrap text-text-dim">
            {tp("{n} command|{n} commands", shown.length)}
          </span>
        </div>
        <div
          aria-hidden="true"
          className="grid grid-cols-[minmax(0,1.5fr)_minmax(0,1fr)_minmax(0,1fr)_96px] gap-2 border-b border-panel-border bg-chrome-alt px-3 py-1 text-xs text-text-dim"
        >
          <span>{t("Name")}</span>
          <span>{t("Command")}</span>
          <span>{t("Aliases")}</span>
          <span>{t("Shortcut")}</span>
        </div>
        <div ref={scrollRef} className="min-h-0 flex-1 overflow-auto">
          <div
            id={listId}
            role="listbox"
            aria-label={t("Commands")}
            className="relative"
            style={{ height: virtualizer.getTotalSize() }}
          >
            {virtualizer.getVirtualItems().map((item) => {
              const row = shown[item.index];
              if (row === undefined) return null;
              const option = (
                // biome-ignore lint/a11y/useKeyWithClickEvents: the search field owns the keyboard (arrows, Enter); an option is a pointer target.
                <div
                  key={row.id}
                  id={optionId(item.index)}
                  role="option"
                  tabIndex={-1}
                  aria-selected={item.index === active}
                  aria-disabled={row.enabled ? undefined : true}
                  aria-description={row.enabled ? undefined : (row.disabledReason ?? undefined)}
                  data-command={row.id}
                  onClick={() => start(row)}
                  onMouseMove={() => item.index !== active && setActiveIndex(item.index)}
                  style={{ transform: `translateY(${item.start}px)`, height: ROW_HEIGHT }}
                  className={cx(
                    "absolute start-0 top-0 grid w-full grid-cols-[minmax(0,1.5fr)_minmax(0,1fr)_minmax(0,1fr)_96px] items-center gap-2 px-3 text-ui",
                    item.index === active ? "bg-control-active" : null,
                    row.enabled ? "cursor-pointer text-text" : "cursor-not-allowed text-text-faint",
                  )}
                >
                  <span className="min-w-0">
                    <span className="block truncate">{menuText(row.label)}</span>
                    {row.menu.length === 0 ? null : (
                      <span className="block truncate text-xs text-text-dim">
                        {row.menu.map(menuText).join(" › ")}
                      </span>
                    )}
                  </span>
                  <code className="truncate font-mono text-xs">{row.id}</code>
                  <span className="truncate font-mono text-xs text-text-dim">{row.aliases.join(", ")}</span>
                  <span className="truncate text-xs text-text-dim">
                    {row.shortcut === null ? "" : normalizeChord(row.shortcut)}
                  </span>
                </div>
              );
              // Only a disabled row that has a reason mounts a tooltip, and only while it is in the window.
              return row.enabled || row.disabledReason === null ? (
                option
              ) : (
                <Tooltip key={row.id} content={row.disabledReason}>
                  {option}
                </Tooltip>
              );
            })}
          </div>
          {shown.length === 0 ? <p className="px-3 py-4 text-text-dim">{t("No command matches.")}</p> : null}
        </div>
      </div>
    </DialogFrame>
  );
}
