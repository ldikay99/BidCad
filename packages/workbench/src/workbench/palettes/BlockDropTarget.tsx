import type { DragEvent, ReactNode } from "react";
import { useEngineSession } from "../../engine/index.ts";
import { pushHistory } from "../../engine/store.ts";
import { modifiersOf } from "../canvas/forwarder.ts";
import { errorText } from "../dialogs/common/errors.ts";
import { pointAtPixel } from "../dialogs/common/pick.tsx";
import { BLOCK_DRAG_TYPE } from "./BlocksPanel.tsx";

/**
 * The drawing area as the place a block from the Blocks palette is dropped: the engine says where the
 * drop lands (its snapped cursor for that pixel) and INSERT places the block there.
 */
export function BlockDropTarget({ className, children }: { className?: string; children: ReactNode }) {
  const session = useEngineSession();

  const handleDragOver = (event: DragEvent<HTMLElement>) => {
    if (!event.dataTransfer.types.includes(BLOCK_DRAG_TYPE)) return;
    event.preventDefault();
    event.dataTransfer.dropEffect = "copy";
  };

  const handleDrop = (event: DragEvent<HTMLElement>) => {
    const name = event.dataTransfer.getData(BLOCK_DRAG_TYPE);
    if (name === "") return;
    event.preventDefault();
    const canvas = event.currentTarget.querySelector("canvas");
    if (canvas === null) return;
    const box = canvas.getBoundingClientRect();
    const modifiers = modifiersOf(event);
    const x = event.clientX - box.left;
    const y = event.clientY - box.top;
    const time = event.timeStamp;
    void (async () => {
      try {
        const at = await pointAtPixel(session, { x, y, modifiers, time });
        if (at !== null) await session.runCommand("insert", { name, at: [at[0], at[1]] });
      } catch (error) {
        pushHistory(session.store, [{ text: errorText(error), kind: "error" }]);
      }
    })();
  };

  return (
    <main className={className} onDragOver={handleDragOver} onDrop={handleDrop}>
      {children}
    </main>
  );
}
