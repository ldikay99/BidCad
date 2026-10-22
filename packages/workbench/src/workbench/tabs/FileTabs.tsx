import { IconButton, Tabs, TabsList, TabsTrigger } from "@bidcad/ui-kit";
import { useEngineSession, useEngineState, useFileActions } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";

/**
 * One tab per open drawing (from the engine's document summaries), with a dot while it has unsaved
 * changes. Closing a changed drawing asks first; the plus button starts a new drawing.
 */
export function FileTabs() {
  const { t } = useI18n();
  const session = useEngineSession();
  const files = useFileActions();
  const docs = useEngineState((s) => s.docs);
  const activeDoc = useEngineState((s) => s.activeDoc);
  const ready = useEngineState((s) => s.status === "ready");
  const active = docs.find((d) => d.index === activeDoc);
  return (
    <Tabs
      value={active?.uid ?? ""}
      activationMode="manual"
      onValueChange={(uid) => {
        const doc = docs.find((d) => d.uid === uid);
        if (doc && doc.index !== activeDoc)
          void session.call("doc.activate", { index: doc.index }).catch(() => undefined);
      }}
      className="border-b border-panel-border bg-chrome-alt"
    >
      <TabsList aria-label={t("Open drawings")} className="items-center gap-1 overflow-x-auto px-2">
        {docs.map((doc) => (
          <span
            key={doc.uid}
            data-bc-context="fileTab"
            data-bc-doc={doc.index}
            className="inline-flex items-center"
          >
            <TabsTrigger value={doc.uid} title={doc.path ?? doc.title}>
              {doc.title}
              {doc.dirty ? (
                <span
                  className="ms-1.5 inline-block size-1.5 rounded-full bg-accent align-middle"
                  role="img"
                  aria-label={t("Unsaved changes")}
                />
              ) : null}
            </TabsTrigger>
            <IconButton
              icon="close"
              label={t("Close {name}", { name: doc.title })}
              iconSize={12}
              className="size-5"
              onClick={() => files.requestClose(doc.index)}
            />
          </span>
        ))}
        <IconButton
          icon="plus"
          label={t("New drawing")}
          iconSize={14}
          className="size-5"
          disabled={!ready}
          onClick={() => void files.newDrawing(true)}
        />
      </TabsList>
    </Tabs>
  );
}
