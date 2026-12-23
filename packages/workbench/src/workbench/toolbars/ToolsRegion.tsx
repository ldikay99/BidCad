import { IconButton, Splitter } from "@bidcad/ui-kit";
import { useI18n } from "../../i18n/index.ts";
import { LAYOUT_LIMITS, useUi } from "../../state/ui.ts";
import { ErrorBoundary } from "../ErrorBoundary.tsx";
import { ClosedStrip } from "../shell/ClosedStrip.tsx";
import { useFocusTarget, useRegion } from "../shell/regions.ts";
import { ToolRail } from "./ToolRail.tsx";
import { ToolSets } from "./ToolSets.tsx";

/**
 * The tools on the left, in their three forms: the tool sets with their names, one column of icons (the
 * person's choice, or all a narrower screen has room for) and, closed, a strip that opens them again.
 */
export function ToolsRegion({ docked, splitter }: { docked: boolean; splitter: boolean }) {
  const { t } = useI18n();
  const tools = useRegion("tools");
  const chosenNarrow = useUi((state) => state.toolsNarrow);
  const narrow = chosenNarrow || !docked;
  const width = useUi((state) => state.toolSetsWidth);
  const setLayout = useUi((state) => state.setLayout);
  if (!tools.open) {
    return (
      <ClosedStrip
        edge="left"
        tabs={[
          {
            label: t("Tools"),
            name: t("Open Tools"),
            icon: "tool-palettes",
            focusIds: ["open:tools"],
            onOpen: tools.reopen,
          },
        ]}
      />
    );
  }
  if (narrow) {
    return (
      <ErrorBoundary>
        <ToolRail header={<RailHeader widen={docked} />} />
      </ErrorBoundary>
    );
  }
  return (
    <>
      <div style={{ width }} className="flex min-h-0 shrink-0 flex-col">
        <ToolsHeader />
        <ErrorBoundary>
          <ToolSets />
        </ErrorBoundary>
      </div>
      {splitter ? (
        <Splitter
          orientation="vertical"
          label={t("Resize tool sets")}
          value={width}
          min={LAYOUT_LIMITS.toolSetsWidth.min}
          max={LAYOUT_LIMITS.toolSetsWidth.max}
          onValueChange={(value) => setLayout("toolSetsWidth", value)}
          onReset={() => setLayout("toolSetsWidth", LAYOUT_LIMITS.toolSetsWidth.initial)}
          onCollapse={tools.close}
        />
      ) : null}
    </>
  );
}

/** Narrows the tools to icons or widens them again, with the keyboard following to the opposite button. */
function useNarrow() {
  const setNarrow = useUi((state) => state.setToolsNarrow);
  const requestFocus = useUi((state) => state.requestFocus);
  return (narrow: boolean) => {
    setNarrow(narrow);
    requestFocus(narrow ? "widen:tools" : "narrow:tools");
  };
}

function ToolsHeader() {
  const { t } = useI18n();
  const tools = useRegion("tools");
  const narrow = useNarrow();
  const narrowRef = useFocusTarget("narrow:tools");
  const closeRef = useFocusTarget("close:tools");
  return (
    <div className="flex shrink-0 items-center gap-0.5 border-b border-panel-border bg-chrome-alt ps-3 pe-1">
      <h2 className="m-0 min-w-0 flex-1 truncate text-xs font-semibold tracking-wide text-text-dim uppercase">
        {t("Tools")}
      </h2>
      <IconButton
        ref={narrowRef}
        icon="chevron-left"
        label={t("Show the tools as icons only")}
        onClick={() => narrow(true)}
      />
      <IconButton ref={closeRef} icon="close" label={t("Close the tools")} onClick={tools.close} />
    </div>
  );
}

function RailHeader({ widen }: { widen: boolean }) {
  const { t } = useI18n();
  const tools = useRegion("tools");
  const narrow = useNarrow();
  const widenRef = useFocusTarget("widen:tools");
  const closeRef = useFocusTarget("close:tools");
  return (
    <div className="flex w-full flex-col items-center border-b border-panel-border pb-1">
      <IconButton ref={closeRef} icon="close" label={t("Close the tools")} onClick={tools.close} />
      {widen ? (
        <IconButton
          ref={widenRef}
          icon="chevron-right"
          label={t("Show the tool names")}
          onClick={() => narrow(false)}
        />
      ) : null}
    </div>
  );
}
