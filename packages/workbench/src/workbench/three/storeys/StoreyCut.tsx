import { cx, Icon } from "@bidcad/ui-kit";
import {
  Fragment,
  type KeyboardEvent,
  type PointerEvent,
  type ReactNode,
  useEffect,
  useRef,
  useState,
} from "react";
import { useI18n } from "../../../i18n/index.ts";
import type { Area, Storey } from "./data.ts";
import type { Lengths } from "./lengths.ts";

/** The order from the bottom up after the storey `id` went to the place `to` counted from the top. */
export function reordered(fromTop: readonly Storey[], id: number, to: number): readonly number[] | null {
  const ids = fromTop.map((s) => s.id);
  const from = ids.indexOf(id);
  if (from < 0 || to < 0 || to >= ids.length || to === from) return null;
  ids.splice(from, 1);
  ids.splice(to, 0, id);
  return ids.reverse();
}

/** The height of a band: a high storey looks higher, within what a list can afford. */
const band = (metres: number) => `${Math.min(5, Math.max(2.75, metres * 0.95))}rem`;

/**
 * The storeys as a cut through the building: from the top down, each on its floor line with its level,
 * the ground line under the ground floor and the basements below it. A storey is moved by dragging its
 * grip, or with the arrow keys while the grip has the focus.
 */
export function StoreyCut({
  storeys,
  len,
  open,
  busy,
  onOpen,
  onReorder,
  onHover,
  editor,
}: {
  /** From the top down. */
  storeys: readonly Storey[];
  len: Lengths;
  open: number | null;
  busy: boolean;
  onOpen: (id: number | null) => void;
  /** The ids of all storeys from the bottom up. */
  onReorder: (ids: readonly number[]) => void;
  onHover: (area: Area | null) => void;
  editor: (storey: Storey) => ReactNode;
}) {
  const { t, tp } = useI18n();
  const list = useRef<HTMLOListElement>(null);
  const grips = useRef(new Map<number, HTMLButtonElement>());
  const [drag, setDrag] = useState<{ id: number; to: number } | null>(null);
  // The grip keeps the focus while the storeys are put in their new order around it.
  const moved = useRef<number | null>(null);
  // biome-ignore lint/correctness/useExhaustiveDependencies: a new list is when the rows have moved.
  useEffect(() => {
    if (moved.current !== null && !busy) {
      grips.current.get(moved.current)?.focus();
      moved.current = null;
    }
  }, [busy, storeys]);

  const move = (id: number, to: number) => {
    const ids = reordered(storeys, id, to);
    if (ids === null) return;
    moved.current = id;
    onReorder(ids);
  };

  const handleKey = (event: KeyboardEvent, id: number, index: number) => {
    if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
    event.preventDefault();
    if (!busy) move(id, index + (event.key === "ArrowUp" ? -1 : 1));
  };

  /** The place a pointer at `y` would move to: before the first row whose middle is below it. */
  const placeAt = (y: number, from: number) => {
    const rows = [...(list.current?.querySelectorAll<HTMLElement>("[data-storey-row]") ?? [])];
    let to = rows.length - 1;
    for (const [i, row] of rows.entries()) {
      const box = row.getBoundingClientRect();
      if (y < box.top + box.height / 2) {
        to = i > from ? i - 1 : i;
        break;
      }
    }
    return to;
  };

  const down = (event: PointerEvent<HTMLButtonElement>, id: number, index: number) => {
    if (busy || event.button !== 0) return;
    event.currentTarget.setPointerCapture(event.pointerId);
    setDrag({ id, to: index });
  };
  const over = (event: PointerEvent, index: number) => {
    if (drag === null) return;
    const to = placeAt(event.clientY, index);
    if (to !== drag.to) setDrag({ id: drag.id, to });
  };
  const drop = (id: number) => {
    if (drag === null) return;
    setDrag(null);
    move(id, drag.to);
  };

  const ground = storeys.findIndex((s) => s.order === 0);
  return (
    <ol ref={list} aria-label={t("Storeys from top to bottom")} className="flex flex-col">
      {storeys.map((s, index) => {
        const expanded = open === s.id;
        const from = storeys.findIndex((x) => x.id === drag?.id);
        const target = drag !== null && drag.to === index && drag.id !== s.id;
        return (
          <Fragment key={s.id}>
            <li
              data-storey-row
              data-storey={s.id}
              className={cx(
                "flex flex-col border-b-2 border-text-dim",
                index === 0 && "border-t border-t-panel-border",
                drag?.id === s.id && "opacity-60",
                target &&
                  (from > index ? "shadow-[0_-3px_0_var(--bc-accent)]" : "shadow-[0_3px_0_var(--bc-accent)]"),
              )}
              onPointerEnter={() => onHover(s.area)}
              onPointerLeave={() => onHover(null)}
              onFocus={() => onHover(s.area)}
              onBlur={() => onHover(null)}
            >
              <div className="flex items-stretch" style={{ minHeight: band(s.height) }}>
                <span className="flex w-18 shrink-0 items-end justify-end pe-1.5 pb-0.5 text-xs tabular-nums text-text-dim">
                  {len.level(s.floor)}
                </span>
                <button
                  ref={(node) => {
                    if (node === null) grips.current.delete(s.id);
                    else grips.current.set(s.id, node);
                  }}
                  type="button"
                  aria-label={t("Move {name} (arrow keys)", { name: s.name })}
                  aria-keyshortcuts="ArrowUp ArrowDown"
                  disabled={storeys.length < 2}
                  className="flex w-6 shrink-0 cursor-grab touch-none items-center justify-center border-s border-panel-border text-text-dim outline-none focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-focus-ring hover:bg-control-hover disabled:opacity-40"
                  onKeyDown={(e) => handleKey(e, s.id, index)}
                  onPointerDown={(e) => down(e, s.id, index)}
                  onPointerMove={(e) => over(e, index)}
                  onPointerUp={() => drop(s.id)}
                  onPointerCancel={() => setDrag(null)}
                >
                  <Icon name="move" size={16} />
                </button>
                <button
                  type="button"
                  aria-expanded={expanded}
                  className={cx(
                    "flex min-w-0 flex-1 cursor-default items-center gap-2 border-s border-panel-border px-2 text-start outline-none focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-focus-ring hover:bg-control-hover",
                    expanded && "bg-control",
                  )}
                  onClick={() => onOpen(expanded ? null : s.id)}
                >
                  <span className="min-w-0 flex-1">
                    <span className="block break-words font-semibold">{s.name}</span>
                    <span className="block text-xs text-text-dim">
                      {t("{height} floor to floor", { height: len.length(s.height) })}
                    </span>
                  </span>
                  {s.order === 0 ? (
                    <span className="shrink-0 rounded-sm border border-accent px-1 text-xs">
                      {t("Ground floor")}
                    </span>
                  ) : null}
                  {s.repeat > 1 ? (
                    <span
                      className="shrink-0 text-xs font-semibold"
                      title={tp("{n} equal storey|{n} equal storeys", s.repeat)}
                    >
                      <span aria-hidden="true">×{s.repeat}</span>
                      <span className="sr-only">{tp("{n} equal storey|{n} equal storeys", s.repeat)}</span>
                    </span>
                  ) : null}
                  <Icon name={expanded ? "chevron-up" : "chevron-down"} size={16} />
                </button>
              </div>
              {expanded ? editor(s) : null}
            </li>
            {index === ground ? (
              <li aria-label={t("Ground line")} className="flex flex-col">
                {/* Earth is drawn hatched on a section. */}
                <span
                  aria-hidden="true"
                  className="h-2 border-t-2 border-text bg-[repeating-linear-gradient(135deg,var(--bc-text-dim)_0_1px,transparent_1px_5px)]"
                />
              </li>
            ) : null}
          </Fragment>
        );
      })}
    </ol>
  );
}
