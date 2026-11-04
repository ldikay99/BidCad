import { cx, Icon, Popover } from "@bidcad/ui-kit";
import { useState } from "react";
import { useEngineSession, useEngineState, useFileActions } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";

/**
 * The open drawings as a dropdown, for screens too small for the tab strip: the button shows the active
 * drawing's name and is named "Drawings"; the list has every open drawing (the active one is checked), a
 * close button each and a new-drawing row.
 */
export function DrawingsMenu() {
  const { t } = useI18n();
  const session = useEngineSession();
  const files = useFileActions();
  const docs = useEngineState((s) => s.docs);
  const activeDoc = useEngineState((s) => s.activeDoc);
  const ready = useEngineState((s) => s.status === "ready");
  const active = docs.find((d) => d.index === activeDoc);
  const [open, setOpen] = useState(false);
  return (
    <Popover
      presentation="popover"
      side="bottom"
      align="start"
      title={t("Drawings")}
      open={open}
      onOpenChange={setOpen}
      className="w-[min(22rem,calc(100vw-1rem))] p-1"
      trigger={
        <button
          type="button"
          aria-label={t("Drawings")}
          className={cx(
            "inline-flex h-(--bc-control-height) min-w-0 max-w-full items-center gap-2 rounded-bc border border-transparent px-2",
            "bg-transparent text-text cursor-default hover:bg-control-hover active:bg-control-active",
            "aria-expanded:border-field-border aria-expanded:bg-control",
          )}
        >
          <Icon name="drawings" size={16} className="shrink-0" />
          <span className="min-w-0 truncate">{active?.title ?? t("No drawing is open.")}</span>
          <Icon name="chevron-down" size={12} className="shrink-0 text-text-dim" />
        </button>
      }
    >
      <ul className="m-0 flex list-none flex-col p-0">
        {docs.map((doc) => (
          <li key={doc.uid} className="flex items-center">
            <button
              type="button"
              aria-current={doc.index === activeDoc ? true : undefined}
              className={cx(
                "flex h-(--bc-control-height) min-w-0 flex-1 items-center gap-2 rounded-bc px-2 text-start",
                "text-text cursor-default hover:bg-control-hover active:bg-control-active",
              )}
              onClick={() => {
                setOpen(false);
                if (doc.index !== activeDoc)
                  void session.call("doc.activate", { index: doc.index }).catch(() => undefined);
              }}
            >
              <span aria-hidden="true" className="inline-flex size-4 shrink-0 items-center justify-center">
                {doc.index === activeDoc ? <Icon name="check" size={16} /> : null}
              </span>
              <span className="min-w-0 flex-1 truncate">{doc.title}</span>
              {doc.dirty ? (
                <span
                  className="inline-block size-1.5 shrink-0 rounded-full bg-accent"
                  role="img"
                  aria-label={t("Unsaved changes")}
                />
              ) : null}
            </button>
            <button
              type="button"
              aria-label={t("Close {name}", { name: doc.title })}
              className="inline-flex size-(--bc-control-height) shrink-0 items-center justify-center rounded-bc text-text-dim cursor-default hover:bg-control-hover hover:text-text"
              onClick={() => {
                setOpen(false);
                files.requestClose(doc.index);
              }}
            >
              <Icon name="close" size={12} />
            </button>
          </li>
        ))}
        <li>
          <button
            type="button"
            disabled={!ready}
            className="flex h-(--bc-control-height) w-full items-center gap-2 rounded-bc px-2 text-start text-text cursor-default hover:bg-control-hover disabled:opacity-50"
            onClick={() => {
              setOpen(false);
              void files.newDrawing(true);
            }}
          >
            <Icon name="plus" size={14} className="shrink-0" />
            <span>{t("New drawing")}</span>
          </button>
        </li>
      </ul>
    </Popover>
  );
}
