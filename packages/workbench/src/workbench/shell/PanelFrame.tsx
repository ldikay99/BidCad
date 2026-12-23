import { type ReactNode, useId } from "react";

export interface PanelFrameProps {
  /** Panel title (already translated). */
  title: string;
  children: ReactNode;
  className?: string;
  /** The content manages its own padding and scrolling (tables, trees). */
  flush?: boolean;
  /** A control before the title, such as the button that closes the panel. */
  headerStart?: ReactNode;
}

const HEADING = "text-xs font-semibold tracking-wide text-text-dim uppercase";

/** A titled dock panel: a labelled region with a header strip. */
export function PanelFrame({ title, children, className, flush = false, headerStart }: PanelFrameProps) {
  const headingId = useId();
  return (
    <section aria-labelledby={headingId} className={`flex min-h-0 flex-col bg-panel ${className ?? ""}`}>
      {headerStart === undefined ? (
        <h2 id={headingId} className={`border-b border-panel-border bg-chrome-alt px-3 py-1 ${HEADING}`}>
          {title}
        </h2>
      ) : (
        <div className="flex items-center gap-1 border-b border-panel-border bg-chrome-alt pe-3">
          {headerStart}
          <h2 id={headingId} className={`m-0 ${HEADING}`}>
            {title}
          </h2>
        </div>
      )}
      <div className={flush ? "flex min-h-0 flex-1 flex-col" : "min-h-0 flex-1 overflow-auto p-3"}>
        {children}
      </div>
    </section>
  );
}
