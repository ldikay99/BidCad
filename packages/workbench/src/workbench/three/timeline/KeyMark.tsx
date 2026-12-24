import { cx } from "@bidcad/ui-kit";
import { useI18n } from "../../../i18n/index.ts";
import { momentText } from "../tourData.ts";

/**
 * A key on its row: a diamond in a button that is easier to hit. Pressing and dragging are handled by the
 * rows, which know it by its mark.
 */
export function KeyMark({
  mark,
  x,
  chosen,
  current,
  hovered = false,
  small = false,
  gone = false,
  name,
  time,
}: {
  mark: string;
  x: number;
  chosen: boolean;
  /** The one the Tab key comes to. */
  current: boolean;
  hovered?: boolean;
  small?: boolean;
  /** Being taken away: out of sight, but it still has the keyboard. */
  gone?: boolean;
  /** "Key 3" */
  name: string;
  time: number;
}) {
  const { t, locale } = useI18n();
  return (
    <button
      type="button"
      data-mark={mark}
      aria-label={t("{name}, at {time}", { name, time: momentText(time, locale) })}
      aria-pressed={chosen}
      tabIndex={current ? 0 : -1}
      style={{ transform: `translateX(${x.toFixed(2)}px)` }}
      className={cx(
        "group absolute inset-y-0 -left-2.5 flex w-5 cursor-ew-resize touch-none items-center justify-center outline-none pointer-coarse:-left-4 pointer-coarse:w-8",
        chosen ? "z-2" : "z-1",
        gone && "pointer-events-none opacity-0",
      )}
    >
      <span
        className={cx(
          "rotate-45 rounded-[1.5px] border group-focus-visible:outline-2 group-focus-visible:outline-offset-1 group-focus-visible:outline-focus-ring",
          small ? "size-2" : "size-2.75",
          chosen
            ? "border-accent bg-accent"
            : "border-text-dim bg-chrome group-hover:border-hover group-hover:bg-hover",
          hovered && !chosen && "border-hover bg-hover",
          hovered && "outline-2 outline-offset-2 outline-hover/60",
        )}
      />
    </button>
  );
}
