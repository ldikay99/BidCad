import { cx, IconButton } from "@bidcad/ui-kit";
import { type KeyboardEvent, type ReactNode, useEffect, useId, useRef, useState } from "react";
import { useStore } from "zustand";
import { useEngineSession } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { useUi } from "../../state/ui.ts";
import { PANEL_NARROW, PANEL_WIDE } from "./panelWidths.ts";

/**
 * A palette that floats beside the drawing without blocking it: on the left of the canvas, or a sheet on
 * the lower part of a narrow one. It shrinks to its title (and stays so until asked to open), and Esc or its
 * button closes it, giving the keyboard back to what had it (the drawing keeps working meanwhile).
 */
export function Panel3d({
  title,
  children,
  footer,
  wide = false,
  tall = false,
  collapsed = false,
  hidden = false,
  actions,
}: {
  title: string;
  children: ReactNode;
  footer?: ReactNode;
  wide?: boolean;
  /** A narrow sheet that needs more height: a list with the details of the chosen item under it. */
  tall?: boolean;
  /** Only as high as its content, so that the drawing beside it shows. */
  collapsed?: boolean;
  /** Out of the way while something is picked in the drawing; what was typed stays. */
  hidden?: boolean;
  /** Buttons in the header, before the one that closes. */
  actions?: ReactNode;
}) {
  const { t } = useI18n();
  const session = useEngineSession();
  const titleId = useId();
  const ref = useRef<HTMLDivElement>(null);
  const panel = useStore(session.three, (s) => s.panel);
  const shrunk = useUi((s) => panel !== null && s.shrunkPanels.includes(panel));
  const setShrunk = useUi((s) => s.setPanelShrunk);
  // What had the keyboard when the palette opened: the button that opens it again, most times.
  const [opener] = useState(() => document.activeElement);
  const close = () => {
    session.three.setState({ panel: null });
    const back = opener instanceof HTMLElement && opener.isConnected && opener !== document.body;
    (back ? opener : document.getElementById("bc-canvas"))?.focus({ preventScroll: true });
  };
  // Keyboard and screen reader users start inside; the drawing stays reachable with Shift+Tab.
  useEffect(() => {
    const node = ref.current;
    if (node !== null && !node.contains(document.activeElement)) node.focus({ preventScroll: true });
  }, []);
  const handleKey = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.key === "Escape" && !event.defaultPrevented) {
      event.preventDefault();
      event.stopPropagation();
      close();
    }
  };
  return (
    <div
      ref={ref}
      role="dialog"
      aria-modal="false"
      aria-labelledby={titleId}
      tabIndex={-1}
      onKeyDown={handleKey}
      className={[
        "absolute z-(--bc-z-overlay) min-h-0 flex-col overflow-hidden border border-panel-border bg-panel shadow-lg",
        hidden ? "hidden" : "flex",
        "inset-x-0 bottom-0 rounded-t-bc",
        collapsed || shrunk ? "sm:bottom-auto" : cx(tall ? "h-[92%]" : "h-[70%]", "sm:bottom-2 sm:h-auto"),
        "sm:top-2 sm:right-auto sm:left-2 sm:rounded-bc",
        wide ? PANEL_WIDE : PANEL_NARROW,
      ].join(" ")}
    >
      <header className="flex shrink-0 items-center justify-between gap-2 border-b border-panel-border bg-chrome-alt py-1 ps-3 pe-1">
        <h2 id={titleId} className="truncate text-xs font-semibold tracking-wide text-text-dim uppercase">
          {title}
        </h2>
        <div className="flex shrink-0 items-center">
          {shrunk ? null : actions}
          {panel === null ? null : (
            <IconButton
              icon={shrunk ? "plus" : "minus"}
              label={shrunk ? t("Open the whole palette") : t("Shrink to the title")}
              aria-expanded={!shrunk}
              onClick={() => setShrunk(panel, !shrunk)}
            />
          )}
          <IconButton icon="close" label={t("Close")} onClick={close} />
        </div>
      </header>
      {/* Kept while shrunk: what was chosen and typed in it is still there when it opens. */}
      <div className={cx("min-h-0 flex-1 flex-col overflow-auto", shrunk ? "hidden" : "flex")}>
        {children}
      </div>
      {footer === undefined || shrunk ? null : (
        <footer className="max-h-[50%] shrink-0 overflow-auto border-t border-panel-border bg-chrome-alt p-2">
          {footer}
        </footer>
      )}
    </div>
  );
}
