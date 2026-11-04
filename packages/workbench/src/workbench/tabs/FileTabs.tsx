import { IconButton, Tabs, TabsList, TabsTrigger, WithTooltip } from "@bidcad/ui-kit";
import { useEffect, useRef, useState } from "react";
import { useEngineSession, useEngineState, useFileActions } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";

/** How far one chevron press scrolls the strip, as a fraction of its visible width. */
const SCROLL_STEP = 0.6;

/**
 * One tab per open drawing (from the engine's document summaries), with a dot while it has unsaved
 * changes. Closing a changed drawing asks first; the plus button starts a new drawing. The strip scrolls
 * inside its own row, however many drawings are open: the active tab is kept in view, and previous / next
 * buttons appear while tabs are hidden at an edge. It never widens the workbench.
 */
export function FileTabs() {
  const { t } = useI18n();
  const session = useEngineSession();
  const files = useFileActions();
  const docs = useEngineState((s) => s.docs);
  const activeDoc = useEngineState((s) => s.activeDoc);
  const ready = useEngineState((s) => s.status === "ready");
  const active = docs.find((d) => d.index === activeDoc);
  const listRef = useRef<HTMLDivElement>(null);
  const [edges, setEdges] = useState({ start: false, end: false });

  // Which edges hide tabs: re-measured on scroll and on any size change of the strip or its tabs.
  // biome-ignore lint/correctness/useExhaustiveDependencies: the tab count changes the strip's content.
  useEffect(() => {
    const list = listRef.current;
    if (list === null) return;
    const measure = () => {
      const max = list.scrollWidth - list.clientWidth;
      const left = Math.abs(list.scrollLeft);
      const next = { start: left > 1, end: max - left > 1 };
      setEdges((prev) => (prev.start === next.start && prev.end === next.end ? prev : next));
    };
    measure();
    list.addEventListener("scroll", measure, { passive: true });
    const observer = new ResizeObserver(measure);
    observer.observe(list);
    for (const child of list.children) observer.observe(child);
    return () => {
      list.removeEventListener("scroll", measure);
      observer.disconnect();
    };
  }, [docs.length]);

  // The active tab stays visible: scrolled by hand inside the strip, never by scrollIntoView (which would
  // also scroll the page).
  // biome-ignore lint/correctness/useExhaustiveDependencies: runs when the active drawing or the tab count changes.
  useEffect(() => {
    const list = listRef.current;
    const tab = list?.querySelector<HTMLElement>('[role="tab"][data-state="active"]');
    if (list === null || tab === null || tab === undefined) return;
    const listBox = list.getBoundingClientRect();
    const tabBox = tab.getBoundingClientRect();
    if (tabBox.left < listBox.left) list.scrollLeft -= listBox.left - tabBox.left + 8;
    else if (tabBox.right > listBox.right) list.scrollLeft += tabBox.right - listBox.right + 8;
  }, [active?.uid, docs.length]);

  const scrollBy = (direction: 1 | -1) => {
    const list = listRef.current;
    if (list === null) return;
    list.scrollBy({ left: direction * list.clientWidth * SCROLL_STEP, behavior: "smooth" });
  };

  return (
    <Tabs
      value={active?.uid ?? ""}
      activationMode="manual"
      onValueChange={(uid) => {
        const doc = docs.find((d) => d.uid === uid);
        if (doc && doc.index !== activeDoc)
          void session.call("doc.activate", { index: doc.index }).catch(() => undefined);
      }}
      className="flex min-w-0 items-center border-b border-panel-border bg-chrome-alt px-1"
    >
      {edges.start || edges.end ? (
        <IconButton
          icon="chevron-left"
          label={t("Previous drawings")}
          iconSize={12}
          disabled={!edges.start}
          onClick={() => scrollBy(-1)}
        />
      ) : null}
      <TabsList
        ref={listRef}
        aria-label={t("Open drawings")}
        className="min-w-0 flex-1 items-center gap-1 overflow-x-auto px-1"
      >
        {docs.map((doc) => (
          <span
            key={doc.uid}
            data-bc-context="fileTab"
            data-bc-doc={doc.index}
            className="inline-flex shrink-0 items-center"
          >
            <WithTooltip label={doc.path ?? doc.title}>
              <TabsTrigger value={doc.uid}>
                {doc.title}
                {doc.dirty ? (
                  <span
                    className="ms-1.5 inline-block size-1.5 rounded-full bg-accent align-middle"
                    role="img"
                    aria-label={t("Unsaved changes")}
                  />
                ) : null}
              </TabsTrigger>
            </WithTooltip>
            <IconButton
              icon="close"
              label={t("Close {name}", { name: doc.title })}
              iconSize={12}
              onClick={() => files.requestClose(doc.index)}
            />
          </span>
        ))}
      </TabsList>
      {edges.start || edges.end ? (
        <IconButton
          icon="chevron-right"
          label={t("Next drawings")}
          iconSize={12}
          disabled={!edges.end}
          onClick={() => scrollBy(1)}
        />
      ) : null}
      <IconButton
        icon="plus"
        label={t("New drawing")}
        iconSize={14}
        disabled={!ready}
        onClick={() => void files.newDrawing(true)}
      />
    </Tabs>
  );
}
