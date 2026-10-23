import { cx, Input } from "@bidcad/ui-kit";
import { useVirtualizer } from "@tanstack/react-virtual";
import { type DragEvent, type KeyboardEvent, useEffect, useRef, useState } from "react";
import { activeDocument, useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { BlockThumb } from "../dialogs/blocks/BlockThumb.tsx";
import { type BlockEntry, blocksFromEngine, filterBlocks } from "../dialogs/blocks/model.ts";
import { useDialogs } from "../dialogs/index.ts";
import { PanelFrame } from "../shell/PanelFrame.tsx";

/** What a block dragged from the palette carries (dropped on the drawing it inserts the block there). */
export const BLOCK_DRAG_TYPE = "application/x-bidcad-block";

const ROW_HEIGHT = 32;

/**
 * The blocks palette: the blocks of the active drawing (read again whenever its tables change). A block is
 * dragged onto the drawing to insert it where it is dropped (the workbench's drop target runs INSERT), or
 * opened in the Insert dialog with a double click or Enter.
 */
export function BlocksPanel({ className }: { className?: string }) {
  "use no memo"; // `useVirtualizer` returns a stable object that changes inside: memoized rows would not scroll.
  const { t, tp } = useI18n();
  const session = useEngineSession();
  const dialogs = useDialogs();
  const ready = useEngineState((s) => s.status === "ready");
  const hasDoc = useEngineState((s) => activeDocument(s) !== null);
  const epoch = useEngineState((s) => s.tablesEpoch);
  const [blocks, setBlocks] = useState<readonly BlockEntry[]>([]);
  const [filter, setFilter] = useState("");
  const [selected, setSelected] = useState<string | null>(null);
  const scrollRef = useRef<HTMLDivElement>(null);

  // Syncs with the engine (an external system): the block table, whenever the tables changed.
  // biome-ignore lint/correctness/useExhaustiveDependencies: `epoch` is the trigger.
  useEffect(() => {
    if (!ready || !hasDoc) {
      setBlocks([]);
      return;
    }
    let current = true;
    session.runCommand("blocks.list", {}).then(
      (answer) => {
        if (current) setBlocks(blocksFromEngine(answer));
      },
      () => {
        if (current) setBlocks([]);
      },
    );
    return () => {
      current = false;
    };
  }, [session, ready, hasDoc, epoch]);

  const shown = filterBlocks(blocks, filter);
  const virtualizer = useVirtualizer({
    count: shown.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => ROW_HEIGHT,
    overscan: 8,
  });

  const open = (name: string) => dialogs.open({ kind: "insertBlock", block: name });

  const handleKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const at = shown.findIndex((b) => b.name === selected);
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const next = Math.min(shown.length - 1, Math.max(0, at + (event.key === "ArrowDown" ? 1 : -1)));
      const block = shown[next];
      if (block !== undefined) {
        setSelected(block.name);
        virtualizer.scrollToIndex(next);
      }
    } else if (event.key === "Enter" && selected !== null) {
      event.preventDefault();
      open(selected);
    }
  };

  return (
    <PanelFrame title={t("Blocks")} flush {...(className === undefined ? {} : { className })}>
      <div className="border-b border-panel-border p-1">
        <Input
          aria-label={t("Filter the blocks")}
          placeholder={t("Filter the blocks")}
          value={filter}
          onChange={(event) => setFilter(event.target.value)}
        />
      </div>
      {!hasDoc || blocks.length === 0 ? (
        <p role="status" className="p-3 text-text-dim">
          {hasDoc ? t("This drawing has no blocks.") : t("No drawing is open.")}
        </p>
      ) : (
        <>
          <p className="px-3 py-1 text-xs text-text-dim" aria-live="polite">
            {tp("{n} block|{n} blocks", shown.length)}
          </p>
          <div
            ref={scrollRef}
            role="listbox"
            aria-label={t("Blocks of this drawing")}
            tabIndex={0}
            aria-activedescendant={selected === null ? undefined : optionId(selected)}
            onKeyDown={handleKeyDown}
            className="min-h-0 flex-1 overflow-auto outline-none focus-visible:outline-2 focus-visible:outline-focus-ring"
          >
            <div style={{ height: virtualizer.getTotalSize() }} className="relative w-full">
              {virtualizer.getVirtualItems().map((item) => {
                const block = shown[item.index];
                if (block === undefined) return null;
                return (
                  <BlockItem
                    key={block.name}
                    block={block}
                    top={item.start}
                    selected={block.name === selected}
                    onSelect={() => setSelected(block.name)}
                    onOpen={() => open(block.name)}
                  />
                );
              })}
            </div>
          </div>
        </>
      )}
    </PanelFrame>
  );
}

function optionId(name: string): string {
  return `bc-block-${name.replace(/[^A-Za-z0-9_-]/g, "_")}`;
}

function BlockItem({
  block,
  top,
  selected,
  onSelect,
  onOpen,
}: {
  block: BlockEntry;
  top: number;
  selected: boolean;
  onSelect: () => void;
  onOpen: () => void;
}) {
  const handleDragStart = (event: DragEvent<HTMLDivElement>) => {
    event.dataTransfer.setData(BLOCK_DRAG_TYPE, block.name);
    event.dataTransfer.setData("text/plain", block.name);
    event.dataTransfer.effectAllowed = "copy";
  };
  return (
    // biome-ignore lint/a11y/useKeyWithClickEvents: the listbox handles the keys (arrows, Enter) for every row.
    <div
      id={optionId(block.name)}
      role="option"
      tabIndex={-1}
      aria-selected={selected}
      draggable
      data-block={block.name}
      onClick={onSelect}
      onDoubleClick={onOpen}
      onDragStart={handleDragStart}
      style={{ top, height: ROW_HEIGHT }}
      className={cx(
        "absolute inset-x-0 flex items-center gap-2 px-2 text-ui select-none",
        selected ? "bg-control-active" : "hover:bg-control-hover",
      )}
    >
      <BlockThumb block={block} size={24} />
      <span className="truncate">{block.name}</span>
      <span className="ms-auto text-xs text-text-faint">{block.entities}</span>
    </div>
  );
}
