import { CoordinatesReadout } from "./CoordinatesReadout.tsx";
import { LayoutTabs } from "./LayoutTabs.tsx";

/**
 * The status that stays on a phone, where the bottom bar replaces the status bar: the layout tabs and the
 * cursor coordinates in the canvas corner. It never takes space from the drawing and only its tabs take
 * pointer input.
 */
export function CornerStatus() {
  return (
    <div className="pointer-events-none absolute start-1 bottom-1 z-(--bc-z-overlay) flex max-w-[calc(100%-0.5rem)] flex-col items-start rounded-bc bg-chrome-alt/80 px-1">
      <CoordinatesReadout />
      <div className="pointer-events-auto flex max-w-full min-w-0">
        <LayoutTabs />
      </div>
    </div>
  );
}
