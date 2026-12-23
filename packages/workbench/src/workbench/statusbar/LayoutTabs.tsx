import { cx, IconButton, Popover, Tabs, TabsList, TabsTrigger } from "@bidcad/ui-kit";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { activeDocument, useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";

/** The engine's name for model space in `layout.set` (not translated; the tab label is). */
const MODEL = "Model";

/**
 * Model and layout tabs of the active drawing; switching runs `layout.set`. Where they do not all fit the row
 * scrolls to the open one, and a button beside it lists them all.
 */
export function LayoutTabs() {
  const { t } = useI18n();
  const session = useEngineSession();
  const layouts = useEngineState((s) => s.layouts);
  const current = useEngineState((s) => activeDocument(s)?.layout ?? MODEL);
  const hasDoc = useEngineState((s) => activeDocument(s) !== null);
  const row = useRef<HTMLDivElement>(null);
  const [more, setMore] = useState(false);
  const [listed, setListed] = useState(false);
  const paper = layouts.filter((l) => l.name.toLowerCase() !== MODEL.toLowerCase());
  const names = [MODEL, ...paper.map((l) => l.name)];
  const all = names.join("\n");

  useLayoutEffect(() => {
    const el = row.current;
    if (el === null || all === "") return;
    const read = () => {
      // The button takes room too: with it gone the tabs may fit, and it would come and go.
      const room = (el.parentElement?.clientWidth ?? el.clientWidth) + 1;
      const last = el.lastElementChild as HTMLElement | null;
      const first = el.firstElementChild as HTMLElement | null;
      if (last && first) setMore(last.offsetLeft + last.offsetWidth - first.offsetLeft > room);
    };
    read();
    const sizes = new ResizeObserver(read);
    if (el.parentElement) sizes.observe(el.parentElement);
    return () => sizes.disconnect();
  }, [all]);
  // biome-ignore lint/correctness/useExhaustiveDependencies: the open tab comes into sight when it, or the row, is another.
  useEffect(() => {
    row.current
      ?.querySelector("[data-state=active]")
      ?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [current, all, more]);

  if (!hasDoc) return null;
  const open = (name: string) => {
    if (name !== current) void session.executeCommand("layout.set", { name });
  };
  const label = (name: string) => (name === MODEL ? t("Model") : name);
  return (
    <Tabs
      value={current}
      activationMode="manual"
      onValueChange={open}
      className={cx("flex shrink items-center", more ? "min-w-28" : "min-w-0")}
    >
      <TabsList
        ref={row}
        aria-label={t("Model and layouts")}
        className="min-w-0 gap-1 overflow-x-auto [scrollbar-width:none]"
      >
        {names.map((name) => (
          <TabsTrigger key={name} value={name} className="h-5 shrink-0 px-2 whitespace-nowrap">
            {label(name)}
          </TabsTrigger>
        ))}
      </TabsList>
      {more ? (
        <Popover
          title={t("Model and layouts")}
          closeLabel={t("Close")}
          side="top"
          align="start"
          open={listed}
          onOpenChange={setListed}
          className="max-h-[min(70dvh,30rem)] w-60 overflow-auto"
          trigger={<IconButton icon="chevron-up" iconSize={14} label={t("All the layouts")} />}
        >
          <ul className="flex flex-col p-1">
            {names.map((name) => (
              <li key={name}>
                <button
                  type="button"
                  aria-current={name === current}
                  onClick={() => {
                    setListed(false);
                    open(name);
                  }}
                  className="min-h-(--bc-control-height) w-full cursor-default truncate rounded-bc px-2 text-start text-ui hover:bg-control-hover aria-[current=true]:font-semibold aria-[current=true]:text-accent"
                >
                  {label(name)}
                </button>
              </li>
            ))}
          </ul>
        </Popover>
      ) : null}
    </Tabs>
  );
}
