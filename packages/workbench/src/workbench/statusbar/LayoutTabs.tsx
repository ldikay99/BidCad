import { Tabs, TabsList, TabsTrigger } from "@bidcad/ui-kit";
import { activeDocument, useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";

/** The engine's name for model space in `layout.set` (not translated; the tab label is). */
const MODEL = "Model";

/** Model and layout tabs of the active drawing; switching runs `layout.set`. */
export function LayoutTabs() {
  const { t } = useI18n();
  const session = useEngineSession();
  const layouts = useEngineState((s) => s.layouts);
  const current = useEngineState((s) => activeDocument(s)?.layout ?? MODEL);
  const hasDoc = useEngineState((s) => activeDocument(s) !== null);
  if (!hasDoc) return null;
  const paper = layouts.filter((l) => l.name.toLowerCase() !== MODEL.toLowerCase());
  return (
    <Tabs
      value={current}
      activationMode="manual"
      onValueChange={(name) => {
        if (name !== current) void session.executeCommand("layout.set", { name });
      }}
      className="min-w-0"
    >
      <TabsList aria-label={t("Model and layouts")} className="gap-1 overflow-x-auto">
        <TabsTrigger value={MODEL} className="h-5 px-2">
          {t("Model")}
        </TabsTrigger>
        {paper.map((l) => (
          <TabsTrigger key={l.name} value={l.name} className="h-5 px-2">
            {l.name}
          </TabsTrigger>
        ))}
      </TabsList>
    </Tabs>
  );
}
